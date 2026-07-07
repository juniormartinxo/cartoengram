//! Backend lbug: cria a DB temporária, aplica o DDL baseline (`schema::all_ddl`),
//! faz `COPY` bulk a partir dos CSVs (Task 3), fecha a conexão explicitamente
//! e só então troca `lbug/` pelo índice novo — atomic swap de 3 passos (spec
//! §6). Qualquer falha antes do swap deixa o índice anterior intacto e
//! consultável; o `tmp-*` órfão é varrido no próximo `persist` (spec §7).

use crate::csv::write_all_csvs;
use crate::meta::{IndexMeta, IndexStats, iso8601_utc_now, write_meta};
use crate::registry::upsert_repo;
use crate::schema::all_ddl;
use anyhow::{Context, Result, bail};
use cartoengram_graph::KnowledgeGraph;
use lbug::{Connection, Database, SystemConfig};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Insumos de uma chamada a `persist`: raiz do repo (para a re-leitura de
/// `content`), diretório destino (`.cartoengram`), metadados para
/// `cartoengram.json`/registry, e o diretório do registry EXPLÍCITO — a lib
/// nunca lê variáveis de ambiente; quem resolve `$CARTOENGRAM_HOME` é a CLI
/// (Task 6) ou o teste, via `registry::registry_dir()`/tempdir.
pub struct PersistContext {
    pub repo_root: PathBuf,
    pub dest_dir: PathBuf,
    pub repo_name: String,
    pub last_commit: Option<String>,
    pub registry_dir: PathBuf,
    /// Gancho de teste: força a falha logo após o close explícito do DB e
    /// ANTES do swap, para provar que um erro tardio nunca corrompe o índice
    /// anterior (spec §7). Não é destinado a uso em produção.
    #[doc(hidden)]
    pub fail_before_swap: bool,
}

/// Contadores da persistência (viram o bloco `db:` no report do CLI — Task 6).
#[derive(Debug, Serialize)]
pub struct PersistStats {
    pub nodes_copied: u64,
    pub edges_copied: u64,
    pub db_bytes: u64,
    pub csv_bytes: u64,
}

/// Remove uma entrada (arquivo OU diretório) — o engine lbug guarda a DB como
/// um arquivo único (não um diretório); a área de staging dos CSVs, ao
/// contrário, é um diretório de verdade. `remove_dir_all` falha em arquivos,
/// então despacha pelo tipo real da entrada.
fn remove_path_any(path: &Path) -> std::io::Result<()> {
    if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// Remove entradas `tmp-*` órfãs (arquivo de DB ou diretório de staging de
/// CSVs) deixadas por um `persist` anterior que falhou antes do swap.
/// `dest_dir` ainda não existir é normal (primeiro `persist` do repo) e não é
/// erro.
fn clean_orphan_tmp_entries(dest_dir: &Path) -> Result<()> {
    let entries = match std::fs::read_dir(dest_dir) {
        Ok(e) => e,
        Err(_) => return Ok(()),
    };
    for entry in entries {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with("tmp-") {
            remove_path_any(&entry.path())
                .with_context(|| format!("removendo tmp-* órfão '{}'", entry.path().display()))?;
        }
    }
    Ok(())
}

/// Tamanho em bytes de `path`: arquivo único (formato de armazenamento atual
/// do engine lbug) usa o tamanho direto; um diretório (formato alternativo,
/// caso o engine mude) soma recursivamente.
fn path_size(path: &Path) -> Result<u64> {
    let meta = std::fs::metadata(path)?;
    if !meta.is_dir() {
        return Ok(meta.len());
    }
    let mut total = 0u64;
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        total += path_size(&entry.path())?;
    }
    Ok(total)
}

/// Persiste `graph` num índice LadybugDB consultável via Cypher em
/// `ctx.dest_dir/lbug`, com atomic swap: DB temporária isolada → DDL → COPY
/// bulk (CSVs streaming da Task 3) → close explícito da conexão → swap de 3
/// passos → `cartoengram.json` → upsert no registry global.
pub fn persist(graph: &KnowledgeGraph, ctx: &PersistContext) -> Result<PersistStats> {
    std::fs::create_dir_all(&ctx.dest_dir)
        .with_context(|| format!("criando '{}'", ctx.dest_dir.display()))?;
    clean_orphan_tmp_entries(&ctx.dest_dir)?;

    let pid = std::process::id();
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let nonce = format!("tmp-{pid}-{millis}");
    // A DB do engine lbug é um ARQUIVO único (confirmado empiricamente: path
    // pré-existente como diretório é rejeitado com "Database path cannot be a
    // directory"; path inexistente vira arquivo simples após create/DDL/COPY).
    // A área de staging dos CSVs precisa ser um diretório de verdade, então
    // vive num path irmão (mesmo prefixo `tmp-`, então cai na limpeza de
    // órfãos acima e no swap abaixo).
    let tmp_db = ctx.dest_dir.join(&nonce);
    let csv_dir = ctx.dest_dir.join(format!("{nonce}.csv"));

    // `buffer_pool_size` explícito: o default (0 = auto-detect) do engine lbug
    // dimensiona o buffer pool como fração da RAM do HOST, não do grafo/DB real
    // (achado do Task 7 — RSS ≈700MB numa máquina com 98GiB de RAM para uma DB
    // de ~51MB / grafo de ~3.6MB). Valores testados empiricamente contra o
    // corpus real (GitNexus, ~450k LOC, Task 7 fix): 64MiB e 128MiB falham com
    // "Buffer manager exception: Unable to allocate memory" durante o COPY
    // (o pool não é só espelho do tamanho final da DB — o COPY bulk precisa de
    // headroom extra em cima do arquivo final de ~51MB). 160MiB é o menor
    // valor que completou o COPY com sucesso nesta carga; combinado com
    // `max_num_threads(2)` (o default auto-detecta todos os cores do host,
    // inflando RSS proporcionalmente ao paralelismo) o processo fica com RSS
    // de pico ≈412-413MB — bem dentro do orçamento de <500MB da spec.
    const BUFFER_POOL_SIZE_BYTES: u64 = 160 * 1024 * 1024;
    const MAX_NUM_THREADS: u64 = 2;
    let db = Database::new(
        &tmp_db,
        SystemConfig::default()
            .buffer_pool_size(BUFFER_POOL_SIZE_BYTES)
            .max_num_threads(MAX_NUM_THREADS),
    )
    .with_context(|| format!("criando DB lbug em '{}'", tmp_db.display()))?;
    let conn = Connection::new(&db).context("abrindo conexão lbug")?;
    for ddl in all_ddl() {
        conn.query(ddl)
            .with_context(|| format!("DDL rejeitado pelo engine lbug: {ddl}"))?;
    }

    std::fs::create_dir_all(&csv_dir)
        .with_context(|| format!("criando '{}'", csv_dir.display()))?;
    let csv_out = write_all_csvs(graph, &ctx.repo_root, &csv_dir)?;

    // COPY tabela a tabela; CsvOutput só lista tabelas/pares que de fato
    // receberam linhas — nenhum COPY é emitido para tabela vazia.
    // `PARALLEL=FALSE`: as colunas `content` guardam o arquivo/span inteiro
    // (spec §5), então podem conter newlines dentro de campos entre aspas —
    // o leitor CSV paralelo do engine não suporta isso (confirmado em
    // execução: "Quoted newlines are not supported in parallel CSV reader").
    let mut nodes_copied = 0u64;
    for (table, path, rows) in &csv_out.node_csvs {
        conn.query(&format!(
            "COPY `{table}` FROM '{}' (PARALLEL=FALSE)",
            path.display()
        ))
        .with_context(|| format!("COPY `{table}` FROM '{}'", path.display()))?;
        nodes_copied += rows;
    }
    // `CodeRelation` tem múltiplos pares FROM/TO no schema (spec §5): o
    // engine exige que o par seja desambiguado nas opções do COPY quando há
    // mais de um par possível (confirmado em execução: "Binder exception:
    // ... A specific pair of FROM and TO options is expected").
    let mut edges_copied = 0u64;
    for (from, to, path, rows) in &csv_out.rel_csvs {
        conn.query(&format!(
            "COPY `CodeRelation` FROM '{}' (FROM='{from}', TO='{to}', PARALLEL=FALSE)",
            path.display()
        ))
        .with_context(|| {
            format!(
                "COPY `CodeRelation` (par {from}->{to}) FROM '{}'",
                path.display()
            )
        })?;
        edges_copied += rows;
    }

    std::fs::remove_dir_all(&csv_dir)
        .with_context(|| format!("removendo '{}'", csv_dir.display()))?;

    // Close explícito da conexão ANTES do swap: single-writer, sem locks
    // presos no diretório que está prestes a ser renomeado (spec §9).
    drop(conn);
    drop(db);

    if ctx.fail_before_swap {
        bail!("fail_before_swap: gancho de teste — falha injetada antes do swap");
    }

    // Swap atômico de 3 passos (spec §6): lbug -> lbug.old (se existir);
    // tmp_db -> lbug; remove lbug.old. Mesmo filesystem por construção
    // (tmp_db e lbug_final vivem sob o mesmo dest_dir); `rename` preserva o
    // tipo (arquivo continua arquivo), então funciona tanto para o formato
    // single-file atual quanto para um eventual formato em diretório.
    let lbug_final = ctx.dest_dir.join("lbug");
    let lbug_old = ctx.dest_dir.join("lbug.old");
    if lbug_final.exists() {
        std::fs::rename(&lbug_final, &lbug_old).with_context(|| {
            format!(
                "swap passo 1: '{}' -> '{}'",
                lbug_final.display(),
                lbug_old.display()
            )
        })?;
    }
    std::fs::rename(&tmp_db, &lbug_final).with_context(|| {
        format!(
            "swap passo 2: '{}' -> '{}'",
            tmp_db.display(),
            lbug_final.display()
        )
    })?;
    if lbug_old.exists() {
        remove_path_any(&lbug_old)
            .with_context(|| format!("swap passo 3: remove '{}'", lbug_old.display()))?;
    }

    let db_bytes = path_size(&lbug_final)?;

    let files = csv_out
        .node_csvs
        .iter()
        .find(|(table, ..)| table == "File")
        .map(|(_, _, rows)| *rows)
        .unwrap_or(0);
    let meta = IndexMeta {
        name: ctx.repo_name.clone(),
        path: ctx.repo_root.display().to_string(),
        last_commit: ctx.last_commit.clone(),
        indexed_at: iso8601_utc_now(),
        stats: IndexStats {
            files,
            nodes: nodes_copied,
            edges: edges_copied,
        },
    };
    write_meta(&ctx.dest_dir, &meta).with_context(|| {
        format!(
            "escrevendo cartoengram.json em '{}'",
            ctx.dest_dir.display()
        )
    })?;
    upsert_repo(&ctx.registry_dir, meta).context("upsert no registry global")?;

    Ok(PersistStats {
        nodes_copied,
        edges_copied,
        db_bytes,
        csv_bytes: csv_out.csv_bytes,
    })
}
