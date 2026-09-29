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
    /// SP5: linhas da tabela `CodeEmbedding` (vazio = tabela criada porém
    /// vazia). Montadas pela fase de embeddings do CLI (pipeline incremental);
    /// entram nos CSVs/COPY dentro do MESMO tmp/atomic swap.
    pub embeddings: Vec<crate::read::EmbeddingRow>,
    /// SP6: Community/Process + MEMBER_OF/STEP_IN_PROCESS (canal paralelo,
    /// mesmo padrão dos embeddings). `None` = tabelas ficam vazias.
    pub insight: Option<crate::insight::InsightRows>,
    /// SP7: Route/Tool + HANDLES_ROUTE/HANDLES_TOOL/FETCHES/ENTRY_POINT_OF
    /// (canal paralelo, mesmo padrão do insight). `None` = tabelas vazias.
    pub surface: Option<crate::surface::SurfaceRows>,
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
    /// SP5: linhas de `CodeEmbedding` copiadas (separado de `nodes_copied` —
    /// vetores não são nós do grafo de código no report).
    pub embeddings_copied: u64,
    /// SP6: nós Community+Process e arestas MEMBER_OF+STEP_IN_PROCESS.
    pub insight_nodes_copied: u64,
    pub insight_edges_copied: u64,
    /// SP7: nós Route+Tool e arestas HANDLES_ROUTE/HANDLES_TOOL/FETCHES/
    /// ENTRY_POINT_OF.
    pub surface_nodes_copied: u64,
    pub surface_edges_copied: u64,
    pub db_bytes: u64,
    pub csv_bytes: u64,
}

/// Max size do buffer pool do engine lbug, em bytes.
///
/// O default do `SystemConfig` (`buffer_pool_size: 0`) é "auto-detect", que
/// dimensiona o pool como fração da RAM do HOST, não do grafo/DB real — achado
/// do Task 7 (RSS ≈700MB numa máquina com 98GiB de RAM para uma DB de ~51MB /
/// grafo de ~3.6MB). Valores testados empiricamente contra o corpus real
/// (GitNexus, ~450k LOC, Task 7 fix): 64MiB e 128MiB falham com "Buffer
/// manager exception: Unable to allocate memory" durante o `COPY` (o pool não
/// é só espelho do tamanho final da DB — o `COPY` bulk precisa de headroom
/// extra em cima do arquivo final de ~51MB). 160MiB é o menor valor que
/// completou o `COPY` com sucesso nesta carga, deixando o processo com RSS de
/// pico ≈385–431MB — dentro do orçamento de <500MB da spec, mas com margem
/// modesta (~15-25%).
///
/// IMPORTANTE — este valor é calibrado para o corpus testado (GitNexus), não
/// universal: um repositório muito maior pode reproduzir o mesmo "Buffer
/// manager exception" observado aqui a 64/128MiB, exigindo revisão desta
/// constante (e possivelmente de `MAX_NUM_THREADS`) quando SP3+ indexar
/// corpora maiores. Ver `docs/archive/specs/2026-07-07-sp2-aceitacao.md`
/// para os resultados da calibração.
///
/// HOTFIX (2026-07-08): subido de 160MiB para 224MiB (+40% de margem) após o
/// crash de persist observado no repo `zellij` — um bundle JS minificado de
/// ~290KB gerou 604 nós `Method` com ~292KB de `content` cada, estourando o
/// buffer pool durante o `COPY`. A CAUSA RAIZ desse crash é conteúdo
/// patológico (linhas de arquivo minificado/vendorizado com dezenas de
/// milhares de caracteres), corrigida na origem por um guard no
/// `crates/ingest` que pula extração de símbolos para arquivos com linhas
/// patologicamente longas — esse guard sozinho já deveria bastar para evitar
/// a recorrência. Este bump aqui é defesa em profundidade, não a correção
/// primária: cobre casos não previstos (ex.: um arquivo que passe pelo guard
/// de minificados mas ainda gere um volume de conteúdo maior que o
/// calibrado para o corpus GitNexus) sem custar RSS além do orçamento de
/// <500MB da spec SP2 — reverificado empiricamente contra zellij (com o
/// guard do Task 1 ativo) e contra GitNexus (não-regressão) neste mesmo
/// hotfix; ver `docs/archive/specs/2026-07-08-hotfix-buffer-pool-minified-resultados.md`.
pub const BUFFER_POOL_SIZE_BYTES: u64 = 224 * 1024 * 1024;

/// Fator do buffer pool do `persist` sobre o maior CSV a copiar.
///
/// FIX (2026-09-29, corpus de qualificação #2): o valor fixo acima venceu —
/// o GitNexus em 06ce60be gera um `File.csv` de 36MB e o `COPY` falhava com
/// "Buffer manager exception: Unable to allocate memory" a 224MiB e 256MiB,
/// passando a partir de 320MiB (RSS de pico ≈600MB). O `COPY` de uma tabela
/// precisa de 7–9× o tamanho do CSV no pool, então qualquer constante volta
/// a quebrar quando o repositório cresce. O pool do `persist` passa a ser
/// `max(BUFFER_POOL_SIZE_BYTES, FATOR × maior CSV)`: 12× dá ~35% de margem
/// sobre o ponto de falha medido. O pool é um teto, não uma alocação: o RSS
/// segue o que o `COPY` de fato usa. Leituras (`read.rs`) continuam com
/// `BUFFER_POOL_SIZE_BYTES`.
pub const PERSIST_BUFFER_POOL_CSV_FACTOR: u64 = 12;

/// Buffer pool do `persist` para um lote cujo maior CSV tem
/// `largest_csv_bytes` bytes.
pub fn persist_buffer_pool_bytes(largest_csv_bytes: u64) -> u64 {
    BUFFER_POOL_SIZE_BYTES.max(largest_csv_bytes.saturating_mul(PERSIST_BUFFER_POOL_CSV_FACTOR))
}

/// Máximo de threads usados pelo engine lbug para executar queries/COPY.
///
/// O default (`max_num_threads: 0`) auto-detecta todos os cores do host (8
/// nesta máquina), o que infla o RSS de pico proporcionalmente ao
/// paralelismo. Limitar a 2 foi necessário (junto com `BUFFER_POOL_SIZE_BYTES`
/// acima) para manter margem confortável sob o orçamento de RSS de <500MB —
/// ver `docs/archive/specs/2026-07-07-sp2-aceitacao.md` (não degradou o
/// `persist_ms`, medido antes/depois).
pub const MAX_NUM_THREADS: u64 = 2;

/// Escapa aspas simples para uso dentro de um literal string Cypher (`'...'`)
/// nas queries `COPY ... FROM '<path>'` abaixo. `dest_dir` (e portanto os
/// paths de CSV/DB temporária que compõem esses literais) deriva de
/// `ctx.repo_root`, que é CONTROLADO PELO USUÁRIO (o path do repo passado à
/// CLI) — um repo clonado sob um diretório com aspas simples no nome (ex.:
/// `~/dev/john's-projects/repo`) produziria um literal Cypher inválido/quebrado
/// sem este escaping. A convenção usual de SQL/Cypher (dobrar a aspa: `'` →
/// `''`) NÃO funciona aqui — testado empiricamente contra o parser real do
/// engine lbug, que trata o literal do path do `COPY ... FROM` de forma mais
/// simples que uma string Cypher comum: ele fecha o literal na primeira aspa
/// simples encontrada (não reconhece `''` como uma aspa escapada), rejeitando
/// a query com "extraneous input" no restante do path. Escaping com backslash
/// (`'` → `\'`) é o que o parser de fato aceita; confirmado empiricamente em
/// `persist_dest_dir_with_single_quote_in_path` (crates/store/tests/persist.rs).
fn escape_cypher_path(path: &Path) -> String {
    path.display().to_string().replace('\'', "\\'")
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

/// Backend de persistência para um `KnowledgeGraph` (spec §4: hedge para troca
/// de engine — hoje só existe `LbugStore`, mas o CLI e outros consumidores
/// devem depender do trait, não da função livre, quando possível).
pub trait GraphStore {
    fn persist(&self, graph: &KnowledgeGraph, ctx: &PersistContext) -> Result<PersistStats>;
}

/// Backend lbug (único hoje). Zero-sized: delega para a função livre
/// `persist` abaixo, que continua pública e é o que a CLI usa diretamente.
pub struct LbugStore;

impl GraphStore for LbugStore {
    fn persist(&self, graph: &KnowledgeGraph, ctx: &PersistContext) -> Result<PersistStats> {
        persist(graph, ctx)
    }
}

/// Tamanho do maior arquivo sob `dir` (recursivo).
fn largest_file_bytes(dir: &Path) -> Result<u64> {
    let mut largest = 0u64;
    for entry in std::fs::read_dir(dir).with_context(|| format!("lendo '{}'", dir.display()))? {
        let entry = entry?;
        let meta = entry.metadata()?;
        largest = largest.max(if meta.is_dir() {
            largest_file_bytes(&entry.path())?
        } else {
            meta.len()
        });
    }
    Ok(largest)
}

/// Persiste `graph` num índice LadybugDB consultável via Cypher em
/// `ctx.dest_dir/lbug`, com atomic swap: todos os CSVs (streaming da Task 3)
/// escritos antes da DB, para dimensionar o buffer pool pelo maior deles →
/// DB temporária isolada → DDL → COPY bulk → close explícito da conexão →
/// swap de 3 passos → `cartoengram.json` → upsert no registry global.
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

    // Todos os CSVs são escritos ANTES de abrir a DB: o buffer pool é
    // dimensionado pelo maior deles (ver `persist_buffer_pool_bytes`).
    std::fs::create_dir_all(&csv_dir)
        .with_context(|| format!("criando '{}'", csv_dir.display()))?;
    let csv_out = write_all_csvs(graph, &ctx.repo_root, &csv_dir)?;
    let insight_csvs = match ctx.insight.as_ref().filter(|r| !r.is_empty()) {
        Some(rows) => Some(crate::csv::write_insight_csvs(rows, &csv_dir)?),
        None => None,
    };
    let surface_csvs = match ctx.surface.as_ref().filter(|r| !r.is_empty()) {
        Some(rows) => Some(crate::csv::write_surface_csvs(rows, &csv_dir)?),
        None => None,
    };
    let embeddings_csv = if ctx.embeddings.is_empty() {
        None
    } else {
        Some(crate::csv::write_embeddings_csv(&ctx.embeddings, &csv_dir)?)
    };
    let largest_csv = largest_file_bytes(&csv_dir)?;

    // `buffer_pool_size`/`max_num_threads` explícitos (ver constantes acima
    // para o racional e a calibração empírica).
    let db = Database::new(
        &tmp_db,
        SystemConfig::default()
            .buffer_pool_size(persist_buffer_pool_bytes(largest_csv))
            .max_num_threads(MAX_NUM_THREADS),
    )
    .with_context(|| format!("criando DB lbug em '{}'", tmp_db.display()))?;
    let conn = Connection::new(&db).context("abrindo conexão lbug")?;
    for ddl in all_ddl() {
        conn.query(ddl)
            .with_context(|| format!("DDL rejeitado pelo engine lbug: {ddl}"))?;
    }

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
            escape_cypher_path(path)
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
            escape_cypher_path(path)
        ))
        .with_context(|| {
            format!(
                "COPY `CodeRelation` (par {from}->{to}) FROM '{}'",
                path.display()
            )
        })?;
        edges_copied += rows;
    }

    // SP6: Community/Process + arestas de insight no mesmo fluxo.
    let mut insight_nodes_copied = 0u64;
    let mut insight_edges_copied = 0u64;
    if let Some((node_csvs, rel_csvs)) = insight_csvs {
        for (table, path, n) in &node_csvs {
            conn.query(&format!(
                "COPY `{table}` FROM '{}' (PARALLEL=FALSE)",
                escape_cypher_path(path)
            ))
            .with_context(|| format!("COPY `{table}` (insight) FROM '{}'", path.display()))?;
            insight_nodes_copied += n;
        }
        for (from, to, path, n) in &rel_csvs {
            conn.query(&format!(
                "COPY `CodeRelation` FROM '{}' (FROM='{from}', TO='{to}', PARALLEL=FALSE)",
                escape_cypher_path(path)
            ))
            .with_context(|| {
                format!(
                    "COPY CodeRelation insight ({from}->{to}) FROM '{}'",
                    path.display()
                )
            })?;
            insight_edges_copied += n;
        }
    }

    // SP7: Route/Tool + arestas de superfície no mesmo fluxo.
    let mut surface_nodes_copied = 0u64;
    let mut surface_edges_copied = 0u64;
    if let Some((node_csvs, rel_csvs)) = surface_csvs {
        for (table, path, n) in &node_csvs {
            conn.query(&format!(
                "COPY `{table}` FROM '{}' (PARALLEL=FALSE)",
                escape_cypher_path(path)
            ))
            .with_context(|| format!("COPY `{table}` (surface) FROM '{}'", path.display()))?;
            surface_nodes_copied += n;
        }
        for (from, to, path, n) in &rel_csvs {
            conn.query(&format!(
                "COPY `CodeRelation` FROM '{}' (FROM='{from}', TO='{to}', PARALLEL=FALSE)",
                escape_cypher_path(path)
            ))
            .with_context(|| {
                format!(
                    "COPY CodeRelation surface ({from}->{to}) FROM '{}'",
                    path.display()
                )
            })?;
            surface_edges_copied += n;
        }
    }

    // SP5: vetores da busca semântica no mesmo fluxo (CSV → COPY → swap).
    let mut embeddings_copied = 0u64;
    if let Some((emb_csv, rows)) = embeddings_csv {
        conn.query(&format!(
            "COPY `CodeEmbedding` FROM '{}' (PARALLEL=FALSE)",
            escape_cypher_path(&emb_csv)
        ))
        .with_context(|| format!("COPY `CodeEmbedding` FROM '{}'", emb_csv.display()))?;
        embeddings_copied = rows;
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
            // o persist recria o DB inteiro: o contador É o total da tabela
            embeddings: Some(embeddings_copied),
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
        embeddings_copied,
        insight_nodes_copied,
        insight_edges_copied,
        surface_nodes_copied,
        surface_edges_copied,
        edges_copied,
        db_bytes,
        csv_bytes: csv_out.csv_bytes,
    })
}

#[cfg(test)]
mod buffer_pool_regression_tests {
    use super::*;
    use cartoengram_ingest::{AnalyzeOptions, analyze};

    /// Tripwire: trava os valores de `BUFFER_POOL_SIZE_BYTES`/`MAX_NUM_THREADS`
    /// para que uma edição acidental (ex.: um typo que reduza o pool de volta
    /// para uma faixa que já provou falhar — 64/128MiB — ou reverta para
    /// `SystemConfig::default()`) quebre o build de testes imediatamente, em
    /// vez de só se manifestar como um "Buffer manager exception" ou um RSS
    /// estourado numa rodada de aceitação contra um corpus grande (GitNexus)
    /// que não roda em CI. Isto NÃO substitui a recalibração empírica: se
    /// alguém precisar mudar esses valores de propósito (ex.: para um corpus
    /// maior no SP3+), deve atualizar este teste E re-medir RSS/persist_ms
    /// contra um corpus real — ver `docs/archive/specs/2026-07-07-sp2-aceitacao.md`.
    #[test]
    fn buffer_pool_constants_tripwire() {
        assert_eq!(
            BUFFER_POOL_SIZE_BYTES,
            224 * 1024 * 1024,
            "buffer_pool_size mudou — 64MiB e 128MiB já provaram falhar contra o \
             corpus GitNexus (Task 7 fix) com 'Buffer manager exception: Unable \
             to allocate memory'; 160MiB foi o valor calibrado do Task 7, subido \
             para 224MiB no hotfix de 2026-07-08 (margem de defesa em \
             profundidade pós-guard de minificados — ver doc-comment da \
             constante); recalibre e re-meça RSS contra um corpus real antes de \
             ajustar este valor (ver task-7-fix-report.md e task-2-report.md)"
        );
        assert_eq!(
            MAX_NUM_THREADS, 2,
            "max_num_threads mudou — valor calibrado para manter RSS de pico \
             sob o orçamento de <500MB (Task 7 fix); re-meça RSS/persist_ms \
             contra um corpus real antes de ajustar"
        );
    }

    /// O pool do `persist` acompanha o maior CSV, com piso no valor fixo:
    /// o `File.csv` de 36MB do GitNexus (06ce60be) falhava a 224/256MiB e
    /// passava a partir de 320MiB.
    #[test]
    fn persist_buffer_pool_scales_with_largest_csv() {
        assert_eq!(persist_buffer_pool_bytes(0), BUFFER_POOL_SIZE_BYTES);
        assert_eq!(
            persist_buffer_pool_bytes(1024 * 1024),
            BUFFER_POOL_SIZE_BYTES
        );
        let gitnexus_file_csv = 36 * 1024 * 1024;
        assert!(persist_buffer_pool_bytes(gitnexus_file_csv) > 320 * 1024 * 1024);
        assert_eq!(persist_buffer_pool_bytes(u64::MAX), u64::MAX);
    }

    /// Prova end-to-end (não apenas os valores das constantes): `persist()`
    /// com o `SystemConfig` atual (buffer pool limitado + threads limitados)
    /// completa com sucesso para um grafo pequeno (fixture de ingest, 5
    /// arquivos). Isto não reproduz o "Buffer manager exception" observado
    /// contra GitNexus a 64/128MiB — a fixture é pequena demais para estourar
    /// o pool mesmo num valor baixo — mas garante que a config atual não
    /// quebra o caminho feliz, e junto com o tripwire acima dá alguma
    /// cobertura de regressão sem exigir GitNexus no CI.
    #[test]
    fn persist_succeeds_with_bounded_buffer_pool() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture");
        let tmp = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let dest = tmp.path().join(".cartoengram");

        let (graph, _report) = analyze(&fixture, &AnalyzeOptions::default()).unwrap();
        let ctx = PersistContext {
            repo_root: fixture,
            dest_dir: dest,
            repo_name: "buffer-pool-regression-fixture".into(),
            last_commit: None,
            registry_dir: home.path().to_path_buf(),
            embeddings: vec![],
            insight: None,
            surface: None,
            fail_before_swap: false,
        };
        let stats = persist(&graph, &ctx).expect(
            "persist() com buffer_pool_size/max_num_threads atuais deveria \
             completar sem erro para a fixture de ingest",
        );
        assert_eq!(stats.nodes_copied as usize, graph.node_count());
        assert_eq!(stats.edges_copied as usize, graph.edge_count());
        assert!(stats.db_bytes > 0);
    }
}
