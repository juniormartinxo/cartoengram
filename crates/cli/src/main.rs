use anyhow::Context;
use cartoengram_graph::write_jsonl;
use cartoengram_ingest::{AnalyzeOptions, AnalyzeReport, analyze_full};
use cartoengram_store::{
    PersistContext, PersistStats, RegistryEntry, git_head, list_repos, persist, registry_dir,
};
use clap::{Parser, Subcommand};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Parser)]
#[command(
    name = "cartoengram",
    version,
    about = "Indexador de código com grafo compacto"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Indexa um repositório e reporta estatísticas.
    Analyze {
        /// Diretório raiz do repositório (default: diretório corrente).
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Grava nodes.jsonl + edges.jsonl neste diretório.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Emite o relatório em JSON (para CI).
        #[arg(long)]
        json: bool,
        /// Número de threads do parse (default: nº de CPUs).
        #[arg(long)]
        threads: Option<usize>,
        /// Tamanho máximo de arquivo em bytes.
        #[arg(long, default_value_t = 1_500_000)]
        max_file_size: u64,
        /// Gera embeddings semânticos (arctic-embed-xs 384D; o 1º uso baixa
        /// ~87 MB para o cache de modelos). Sem esta flag, vetores existentes
        /// são PRESERVADOS incrementalmente (por contentHash).
        #[arg(long)]
        embeddings: bool,
        /// Descarta os embeddings existentes (índice novo sem vetores).
        #[arg(long, conflicts_with = "embeddings")]
        drop_embeddings: bool,
        /// Cap de nós do grafo para a GERAÇÃO de embeddings (0 = sem cap).
        #[arg(long, default_value_t = 50_000)]
        embeddings_node_limit: u64,
    },
    /// Busca híbrida (BM25 + semântica quando o índice tem embeddings).
    Query {
        /// Texto da busca.
        text: String,
        /// Repositório indexado (nome ou path). Omita se houver só um.
        #[arg(long)]
        repo: Option<String>,
        /// Máximo de símbolos retornados.
        #[arg(long, default_value_t = 10)]
        limit: usize,
        /// Filtra por kind (ex.: Function, Class, Method).
        #[arg(long)]
        kind: Option<String>,
        /// Emite o payload em JSON (idêntico ao da tool MCP).
        #[arg(long)]
        json: bool,
    },
    /// Visão 360° de um símbolo (mesmo payload da tool MCP `context`).
    #[command(long_about = "Visão 360° de um símbolo (mesmo payload da tool \
        MCP `context`).\n\nSímbolo não encontrado ou ambíguo é payload de \
        domínio, com exit 0 (`found: false` / `candidates` no JSON) — não é \
        erro. Só falhas reais (args inválidos, repo não resolvido, falha de \
        query) vão para stderr com exit 1.")]
    Context {
        /// Nome do símbolo (ex.: "validateUser"). Omita se usar --uid.
        name: Option<String>,
        /// UID do símbolo vindo de outra saída (lookup sem ambiguidade).
        #[arg(long)]
        uid: Option<String>,
        /// Sufixo de path para desambiguar nomes comuns. Ignorado quando não
        /// casa arquivo nenhum, para que um hint errado não esconda o símbolo.
        #[arg(long)]
        file_path: Option<String>,
        /// Filtra por kind (ex.: Function, Class, Method).
        #[arg(long)]
        kind: Option<String>,
        /// Inclui o código-fonte completo do símbolo.
        #[arg(long)]
        content: bool,
        /// Repositório indexado (nome ou path). Omita se houver só um.
        #[arg(long)]
        repo: Option<String>,
    },
    /// Executa uma query Cypher crua contra o índice (conexão read-only).
    Cypher {
        /// Statement Cypher.
        statement: String,
        /// Repositório indexado (nome ou path). Omita se houver só um.
        #[arg(long)]
        repo: Option<String>,
    },
    /// Raio de impacto de um símbolo (BFS por níveis sobre o grafo).
    #[command(long_about = "Raio de impacto de um símbolo (BFS por níveis \
        sobre o grafo).\n\nSímbolo não encontrado ou ambíguo é payload de \
        domínio, com exit 0 (`found: false` / `candidates` no JSON) — não é \
        erro. Só falhas reais (args inválidos, repo não resolvido, falha de \
        query) vão para stderr com exit 1.")]
    Impact {
        /// Nome do símbolo alvo. Omita se usar --target-uid.
        target: Option<String>,
        /// upstream (quem depende disto) ou downstream (do que isto depende).
        #[arg(long, default_value = "upstream")]
        direction: String,
        /// UID do símbolo alvo (lookup sem ambiguidade).
        #[arg(long)]
        target_uid: Option<String>,
        /// Sufixo de path para desambiguar nomes comuns. Ignorado quando não
        /// casa arquivo nenhum, para que um hint errado não esconda o símbolo.
        #[arg(long)]
        file_path: Option<String>,
        /// Filtra por kind (ex.: Function, Class, Method).
        #[arg(long)]
        kind: Option<String>,
        /// Profundidade máxima da travessia (default 3, 1..=32).
        #[arg(long)]
        max_depth: Option<u32>,
        /// Tipos de aresta separados por vírgula
        /// (default: CALLS,IMPORTS,EXTENDS,IMPLEMENTS).
        #[arg(long)]
        relation_types: Option<String>,
        /// Confiança mínima da aresta, 0–1 (default 0).
        #[arg(long)]
        min_confidence: Option<f64>,
        /// Máximo de símbolos por nível em byDepth (default 100).
        #[arg(long)]
        limit: Option<u32>,
        /// Símbolos a pular por nível antes do limite (default 0).
        #[arg(long)]
        offset: Option<u32>,
        /// Omite byDepth; use byDepthCounts para os totais por nível.
        #[arg(long)]
        summary_only: bool,
        /// Repositório indexado (nome ou path). Omita se houver só um.
        #[arg(long)]
        repo: Option<String>,
    },
    /// Menor caminho direcionado entre dois símbolos (CALLS + HAS_METHOD).
    #[command(long_about = "Menor caminho direcionado entre dois símbolos \
        (CALLS + HAS_METHOD).\n\nUse OS DOIS posicionais (`trace ORIGEM \
        DESTINO`) ou OS DOIS uids (`--from-uid ... --to-uid ...`): os \
        posicionais são preenchidos por ordem, então misturar as duas formas \
        atribuiria o posicional à origem.\n\nOrigem/destino não encontrado \
        ou ambíguo, e também \"nenhum caminho encontrado\" entre símbolos \
        válidos, são payload de domínio, com exit 0 (`found: false` / \
        `candidates` no JSON) — não é erro. Só falhas reais (args \
        inválidos, repo não resolvido, falha de query) vão para stderr com \
        exit 1.")]
    Trace {
        /// Nome do símbolo de origem.
        from: Option<String>,
        /// Nome do símbolo de destino.
        to: Option<String>,
        /// UID da origem (lookup sem ambiguidade).
        #[arg(long)]
        from_uid: Option<String>,
        /// Sufixo de path para desambiguar a origem.
        #[arg(long)]
        from_file: Option<String>,
        /// UID do destino (lookup sem ambiguidade).
        #[arg(long)]
        to_uid: Option<String>,
        /// Sufixo de path para desambiguar o destino.
        #[arg(long)]
        to_file: Option<String>,
        /// Comprimento máximo do caminho em hops (default 10, 1..=30).
        #[arg(long)]
        max_depth: Option<u32>,
        /// Repositório indexado (nome ou path). Omita se houver só um.
        #[arg(long)]
        repo: Option<String>,
    },
    /// Mudanças git não commitadas → símbolos afetados + callers diretos.
    DetectChanges {
        /// O que analisar: unstaged (default), staged, all ou compare.
        #[arg(long, default_value = "unstaged")]
        scope: String,
        /// Branch/commit base do escopo `compare` (ex.: main).
        #[arg(long, required_if_eq("scope", "compare"))]
        base_ref: Option<String>,
        /// Repositório indexado (nome ou path). Omita se houver só um.
        #[arg(long)]
        repo: Option<String>,
    },
    /// Lista os repositórios já indexados (registro global).
    List,
    /// Servidor MCP (stdio) sobre os índices .cartoengram.
    Mcp,
}

/// Cosine distance máxima aceita na CLI (constante do oráculo; o MCP usa 0.6).
const CLI_VECTOR_MAX_DISTANCE: f64 = 0.5;

/// Pico de RSS via /proc/self/status (Linux); None em outras plataformas.
fn peak_rss_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb * 1024);
        }
    }
    None
}

fn print_text_report(report: &AnalyzeReport, rss: Option<u64>, persist_ms: u64, db: &PersistStats) {
    println!("== cartoengram analyze ==");
    println!("arquivos por linguagem:");
    for (lang, n) in &report.files_by_lang {
        println!("  {lang:<12} {n}");
    }
    println!("loc total: {}", report.loc_total);
    println!(
        "skips: too_large={} non_utf8={} minified={} failed={} syntax_errors={}",
        report.skipped_too_large,
        report.skipped_non_utf8,
        report.skipped_minified,
        report.files_failed,
        report.files_with_syntax_errors
    );
    println!("nós por label:");
    for (label, n) in &report.nodes_by_label {
        println!("  {label:<14} {n}");
    }
    println!("arestas por tipo:");
    for (ty, n) in &report.edges_by_type {
        println!("  {ty:<14} {n}");
    }
    println!(
        "imports: resolved={} unresolved={} via_alias={}",
        report.imports_resolved, report.imports_unresolved, report.imports_via_alias
    );
    println!(
        "calls: suprimidos_ambiguos={} refs_unresolved={} sem_enclosing={} jsx={}",
        report.calls_suppressed_ambiguous,
        report.refs_unresolved,
        report.calls_without_enclosing,
        report.jsx_call_sites
    );
    println!(
        "tsconfig: loaded={} failed={} extends_unresolved={}",
        report.tsconfig_loaded, report.tsconfig_failed, report.tsconfig_extends_unresolved
    );
    let p = &report.phase_ms;
    println!(
        "tempo (ms): scan={} structure={} parse={} build={} persist={}",
        p.scan, p.structure, p.parse, p.build, persist_ms
    );
    let m = &report.mem;
    println!(
        "grafo (bytes): nodes={} edges={} interner={} índices={} total={}",
        m.nodes_bytes,
        m.edges_bytes,
        m.interner_bytes,
        m.uid_index_bytes + m.type_index_bytes,
        m.total_bytes
    );
    println!(
        "db: nodes_copied={} edges_copied={} db_bytes={} csv_bytes={}",
        db.nodes_copied, db.edges_copied, db.db_bytes, db.csv_bytes
    );
    if let Some(rss) = rss {
        println!("pico RSS: {} MB", rss / (1024 * 1024));
    }
}

/// Números do bloco `insight` do report (SP6 — texto e JSON).
struct InsightSummary {
    communities: usize,
    processes: usize,
    entry_points: usize,
    modularity: f64,
}

/// Fase de insight (SP6, default ON): communities (Leiden) + processes sobre
/// o grafo em memória, com conversão NodeId→uid para as rows do persist —
/// que as grava no mesmo atomic swap.
/// Converte o SurfaceResult do ingest nas entradas neutras do insight
/// (rota → key da identidade; tool → nome) p/ o two-tier do ENTRY_POINT_OF.
fn surface_inputs(
    surface: &cartoengram_ingest::surface::SurfaceResult,
) -> cartoengram_insight::SurfaceInputs {
    cartoengram_insight::SurfaceInputs {
        routes: surface
            .routes
            .iter()
            .map(|r| cartoengram_insight::SurfaceEntry {
                key: r.key(),
                handler_uid: r.handler_symbol_id.clone(),
                file_path: r.file_path.clone(),
            })
            .collect(),
        tools: surface
            .tools
            .iter()
            .map(|t| cartoengram_insight::SurfaceEntry {
                key: t.name.clone(),
                handler_uid: t.handler_uid.clone(),
                file_path: t.file_path.clone(),
            })
            .collect(),
    }
}

/// Converte SurfaceResult + ENTRY_POINT_OF do insight nas rows do persist
/// (reasons prontos: source da rota, tool-definition,
/// fetch-url-match[|fetches:N], *-handler-entry-point).
fn surface_rows(
    surface: &cartoengram_ingest::surface::SurfaceResult,
    entry_points: &[cartoengram_insight::EntryPointRow],
) -> cartoengram_store::SurfaceRows {
    let edge = |from: &str, to: &str, reason: &str| cartoengram_store::SurfaceEdgeRow {
        from_uid: from.to_string(),
        to_id: to.to_string(),
        reason: reason.to_string(),
    };
    let mut rows = cartoengram_store::SurfaceRows {
        routes: surface
            .routes
            .iter()
            .map(|r| cartoengram_store::RouteNodeRow {
                id: r.key(),
                url: r.url.clone(),
                file_path: r.file_path.clone(),
                method: r.method.clone(),
                handler_symbol_id: r.handler_symbol_id.clone(),
            })
            .collect(),
        tools: surface
            .tools
            .iter()
            .map(|t| cartoengram_store::ToolNodeRow {
                name: t.name.clone(),
                file_path: t.file_path.clone(),
                description: t.description.clone(),
            })
            .collect(),
        handles_route: surface
            .handles_route
            .iter()
            .map(|e| edge(&e.from_uid, &e.to_key, &e.reason))
            .collect(),
        handles_tool: surface
            .handles_tool
            .iter()
            .map(|e| edge(&e.from_uid, &e.to_key, &e.reason))
            .collect(),
        fetches: surface
            .fetches
            .iter()
            .map(|f| {
                let reason = if f.fetch_count > 1 {
                    format!("fetch-url-match|fetches:{}", f.fetch_count)
                } else {
                    "fetch-url-match".to_string()
                };
                edge(&format!("File:{}", f.file_path), &f.route_key, &reason)
            })
            .collect(),
        entry_points_route: Vec::new(),
        entry_points_tool: Vec::new(),
    };
    for ep in entry_points {
        match ep.kind {
            cartoengram_insight::EntryKind::Route => rows.entry_points_route.push(edge(
                &ep.source_key,
                &ep.process_id,
                cartoengram_insight::REASON_ROUTE_ENTRY,
            )),
            cartoengram_insight::EntryKind::Tool => rows.entry_points_tool.push(edge(
                &ep.source_key,
                &ep.process_id,
                cartoengram_insight::REASON_TOOL_ENTRY,
            )),
        }
    }
    rows
}

fn insight_phase(
    graph: &cartoengram_graph::KnowledgeGraph,
    surface: &cartoengram_ingest::surface::SurfaceResult,
) -> (
    cartoengram_store::InsightRows,
    cartoengram_store::SurfaceRows,
    InsightSummary,
) {
    let result = cartoengram_insight::detect(graph, &surface_inputs(surface));
    let strings = graph.strings();
    let uid_of = |id: cartoengram_graph::NodeId| strings.get(graph.node(id).uid).to_string();
    let summary = InsightSummary {
        communities: result.communities.communities.len(),
        processes: result.processes.processes.len(),
        entry_points: result.processes.entry_points_found,
        modularity: result.communities.modularity,
    };
    let rows = cartoengram_store::InsightRows {
        communities: result
            .communities
            .communities
            .iter()
            .map(|c| cartoengram_store::CommunityNodeRow {
                id: c.id.clone(),
                heuristic_label: c.heuristic_label.clone(),
                cohesion: c.cohesion,
                symbol_count: c.symbol_count,
            })
            .collect(),
        processes: result
            .processes
            .processes
            .iter()
            .map(|p| cartoengram_store::ProcessNodeRow {
                id: p.id.clone(),
                heuristic_label: p.heuristic_label.clone(),
                process_type: p.process_type.to_string(),
                step_count: p.step_count,
                communities: p.communities.clone(),
                entry_point_id: p.entry_point_uid.clone(),
                terminal_id: p.terminal_uid.clone(),
            })
            .collect(),
        member_of: result
            .communities
            .memberships
            .iter()
            .map(|(id, comm)| (uid_of(*id), comm.clone()))
            .collect(),
        steps: result
            .processes
            .steps
            .iter()
            .map(|s| (uid_of(s.node), s.process_id.clone(), s.step))
            .collect(),
    };
    let srows = surface_rows(surface, &result.entry_points);
    (rows, srows, summary)
}

/// Resultado da fase de embeddings do analyze (spec SP5 §5.2).
#[derive(Default)]
struct EmbedOutcome {
    rows: Vec<cartoengram_store::EmbeddingRow>,
    stats: cartoengram_search::EmbedStats,
    embed_ms: u64,
    skipped_by_cap: bool,
    model_used: bool,
}

/// Fase de embeddings: preserva vetores do índice antigo (reuso por
/// contentHash) e, com `--embeddings`, gera os pendentes — tudo ANTES do
/// persist, que grava as rows no mesmo atomic swap.
fn embeddings_phase(
    graph: &cartoengram_graph::KnowledgeGraph,
    repo_root: &Path,
    dest_dir: &Path,
    generate: bool,
    drop: bool,
    node_limit: u64,
) -> anyhow::Result<EmbedOutcome> {
    if drop {
        return Ok(EmbedOutcome::default());
    }
    // 1. vetores do índice antigo (se existir) — reuso por hash.
    // Hotfix 5.7: `stats.embeddings == Some(0)` no cartoengram.json prova que
    // não há nada a preservar SEM abrir o índice (ReadHandle = buffer pool de
    // 224 MiB, que inflava o RSS do re-analyze em ~100 MiB). Meta ausente ou
    // pré-hotfix (campo faltando → None) assume o pior e abre — nunca
    // descartar vetores por metadado desconhecido.
    let known_empty = std::fs::read_to_string(dest_dir.join("cartoengram.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<cartoengram_store::IndexMeta>(&raw).ok())
        .is_some_and(|meta| meta.stats.embeddings == Some(0));
    if known_empty && !generate {
        return Ok(EmbedOutcome::default()); // nada a preservar nem gerar
    }
    let old = if known_empty {
        vec![] // com --embeddings: nada a reusar, gera tudo sem abrir o índice
    } else {
        match cartoengram_store::ReadHandle::open(dest_dir) {
            Ok(h) => cartoengram_store::read_embeddings(&h).unwrap_or_default(),
            Err(_) => vec![],
        }
    };
    if old.is_empty() && !generate {
        return Ok(EmbedOutcome::default()); // nada a preservar nem gerar
    }

    // 2. chunks atuais: nós elegíveis (símbolos + File) agrupados por arquivo,
    // uma leitura por arquivo, spans via slice_lines (mesmo caminho do CSV)
    let strings = graph.strings();
    let symbol_tables = cartoengram_store::symbol_tables();
    let mut by_file: std::collections::BTreeMap<&str, Vec<&cartoengram_graph::Node>> =
        std::collections::BTreeMap::new();
    for node in graph.nodes() {
        let Some(table) = cartoengram_store::table_for_label(node.label) else {
            continue;
        };
        if table != "File" && !symbol_tables.contains(&table) {
            continue;
        }
        by_file
            .entry(strings.get(node.file))
            .or_default()
            .push(node);
    }
    let mut chunks = Vec::new();
    for (file_path, nodes) in by_file {
        let Ok(source) = std::fs::read_to_string(repo_root.join(file_path)) else {
            continue; // arquivo sumiu entre parse e embed: sem chunks, sem erro
        };
        for node in nodes {
            let table = cartoengram_store::table_for_label(node.label).unwrap();
            let (start_line, content) = if table == "File" {
                (1u64, source.as_str())
            } else {
                (
                    u64::from(node.start_line),
                    cartoengram_store::slice_lines(&source, node.start_line, node.end_line),
                )
            };
            chunks.extend(cartoengram_search::chunks_for(
                strings.get(node.uid),
                table,
                strings.get(node.name),
                file_path,
                start_line,
                content,
            ));
        }
    }

    // 3. plano incremental + geração opcional
    let plan = cartoengram_search::plan(chunks, &cartoengram_search::old_vectors_by_hash(old));
    let reused = plan.reused_rows.len();
    let mut rows = plan.reused_rows;
    let mut generated = 0usize;
    let mut pending = plan.pending.len();
    let mut embed_ms = 0u64;
    let mut skipped_by_cap = false;
    let mut model_used = false;

    if generate && pending > 0 {
        if node_limit > 0 && graph.node_count() as u64 > node_limit {
            skipped_by_cap = true;
            eprintln!(
                "cartoengram: geração de embeddings PULADA — {} nós excedem o cap de {} \
                 (--embeddings-node-limit 0 desativa o cap)",
                graph.node_count(),
                node_limit
            );
        } else {
            eprintln!("cartoengram: gerando embeddings de {pending} chunks…");
            let t = Instant::now();
            let mut embedder =
                cartoengram_search::Embedder::new(&cartoengram_search::model_cache_dir())?;
            model_used = true;
            let new_rows = cartoengram_search::generate(plan.pending, &mut |texts| {
                embedder.embed_batch(texts)
            })?;
            embed_ms = t.elapsed().as_millis() as u64;
            generated = new_rows.len();
            pending = 0;
            rows.extend(new_rows);
        }
    }

    Ok(EmbedOutcome {
        rows,
        stats: cartoengram_search::EmbedStats {
            generated,
            reused,
            pending,
        },
        embed_ms,
        skipped_by_cap,
        model_used,
    })
}

/// Cortesia: acrescenta `.cartoengram/` ao `.gitignore` de `root`, só se o
/// arquivo já existir e ainda não contiver a linha. Nunca cria o arquivo
/// (não é obrigatório ter um `.gitignore`) e nunca falha o `analyze` por
/// causa disso — é só uma cortesia best-effort.
fn append_gitignore_courtesy(root: &Path) {
    let gi_path = root.join(".gitignore");
    let Ok(contents) = std::fs::read_to_string(&gi_path) else {
        return;
    };
    if contents.lines().any(|l| l.trim() == ".cartoengram/") {
        return;
    }
    let mut updated = contents;
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str(".cartoengram/\n");
    let _ = std::fs::write(&gi_path, updated);
}

/// Imprime o registro global (`list`) em colunas alinhadas; vazio → mensagem
/// amigável em vez de uma tabela em branco.
// #[allow] não pode ficar no statement do println! abaixo: atributos em
// invocação de macro em posição de statement são ignorados pelo rustc
// (unused_attributes). Por isso o allow está na função inteira.
#[allow(clippy::print_literal)]
fn print_list(entries: &[RegistryEntry]) {
    if entries.is_empty() {
        println!("nenhum repositório indexado ainda — rode `cartoengram analyze <path>`.");
        return;
    }
    let name_w = entries
        .iter()
        .map(|e| e.name.len())
        .max()
        .unwrap_or(4)
        .max(4);
    let path_w = entries
        .iter()
        .map(|e| e.path.len())
        .max()
        .unwrap_or(4)
        .max(4);
    // Só "INDEXED AT" é inlinável — os outros quatro headers usam width
    // dinâmica (`{:name_w$}`), que exige argumento. Corrigir deixaria 4
    // headers como args e 1 dentro do format string.
    println!(
        "{:name_w$}  {:path_w$}  {:7}  {:>18}  {}",
        "NAME",
        "PATH",
        "COMMIT",
        "FILES/NODES/EDGES",
        "INDEXED AT",
        name_w = name_w,
        path_w = path_w
    );
    for e in entries {
        let commit7 = e
            .last_commit
            .as_deref()
            .map(|c| &c[..c.len().min(7)])
            .unwrap_or("-");
        let fne = format!("{}/{}/{}", e.stats.files, e.stats.nodes, e.stats.edges);
        println!(
            "{:name_w$}  {:path_w$}  {:7}  {:>18}  {}",
            e.name,
            e.path,
            commit7,
            fne,
            e.indexed_at,
            name_w = name_w,
            path_w = path_w
        );
    }
}

/// Diretório corrente (participa da resolução de repo); fallback ".".
fn cwd() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Saída canônica dos wrappers de tool: o MESMO `Value` do MCP, pretty.
///
/// Usa `write!` direto em vez de `println!`: os subcomandos que embrulham
/// esta função existem para serem canalizados (`| jq`, `| head`), e o
/// payload de um símbolo quente passa de 500 KB — `| head` é uso normal, não
/// abuso. `println!` faz panic em `BrokenPipe` (SIGPIPE); aqui o erro é
/// silenciado, porque um leitor que fechou a outra ponta do pipe não é uma
/// falha desta função.
fn print_json(v: &serde_json::Value) -> anyhow::Result<()> {
    let mut out = std::io::stdout().lock();
    match writeln!(out, "{}", serde_json::to_string_pretty(v)?) {
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        r => Ok(r?),
    }
}

fn run() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Analyze {
            path,
            out,
            json,
            threads,
            max_file_size,
            embeddings,
            drop_embeddings,
            embeddings_node_limit,
        } => {
            let opts = AnalyzeOptions {
                max_file_size,
                threads,
            };
            let (graph, report, artifacts) = analyze_full(&path, &opts)?;
            if let Some(dir) = &out {
                std::fs::create_dir_all(dir)
                    .with_context(|| format!("criando --out {}", dir.display()))?;
                let mut nodes = std::io::BufWriter::new(
                    std::fs::File::create(dir.join("nodes.jsonl"))
                        .context("criando nodes.jsonl")?,
                );
                let mut edges = std::io::BufWriter::new(
                    std::fs::File::create(dir.join("edges.jsonl"))
                        .context("criando edges.jsonl")?,
                );
                write_jsonl(&graph, &mut nodes, &mut edges).context("escrevendo JSONL")?;
                nodes.flush()?;
                edges.flush()?;
            }

            let repo_root = std::fs::canonicalize(&path)
                .with_context(|| format!("canonicalizando '{}'", path.display()))?;
            let repo_name = repo_root
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "repo".to_string());
            let dest_dir = repo_root.join(".cartoengram");
            let embed = embeddings_phase(
                &graph,
                &repo_root,
                &dest_dir,
                embeddings,
                drop_embeddings,
                embeddings_node_limit,
            )
            .context("fase de embeddings")?;

            // Fase surface (SP7, default ON): routes/tools/consumers a
            // partir dos artefatos do parse + leitura sob demanda (Django/
            // FastAPI/heurística TS).
            let t = Instant::now();
            let read = |p: &str| std::fs::read_to_string(repo_root.join(p)).ok();
            let surface = cartoengram_ingest::surface::detect_surface(&artifacts, &graph, &read);
            let surface_ms = t.elapsed().as_millis() as u64;

            let t = Instant::now();
            let (insight_rows, surface_rows, insight) = insight_phase(&graph, &surface);
            let insight_ms = t.elapsed().as_millis() as u64;

            let ctx = PersistContext {
                dest_dir,
                last_commit: git_head(&repo_root),
                repo_name,
                registry_dir: registry_dir(),
                embeddings: embed.rows,
                insight: Some(insight_rows),
                surface: Some(surface_rows),
                fail_before_swap: false,
                repo_root,
            };
            let t = Instant::now();
            let stats = persist(&graph, &ctx).context("persistindo índice")?;
            let persist_ms = t.elapsed().as_millis() as u64;
            append_gitignore_courtesy(&ctx.repo_root);

            let rss = peak_rss_bytes();
            if json {
                let mut payload = serde_json::json!({
                    "report": report,
                    "peak_rss_bytes": rss,
                    "persist_ms": persist_ms,
                    "db": stats,
                    "embeddings": {
                        "generated": embed.stats.generated,
                        "reused": embed.stats.reused,
                        "pending": embed.stats.pending,
                        "skipped_by_cap": embed.skipped_by_cap,
                    },
                    "embed_ms": embed.embed_ms,
                    "insight": {
                        "communities": insight.communities,
                        "processes": insight.processes,
                        "entry_points": insight.entry_points,
                        "modularity": insight.modularity,
                    },
                    "insight_ms": insight_ms,
                    "surface": {
                        "routes": surface.routes.len(),
                        "tools": surface.tools.len(),
                        "fetch_edges": surface.fetches.len(),
                    },
                    "surface_ms": surface_ms,
                });
                if embed.model_used {
                    payload["model"] = serde_json::json!("snowflake-arctic-embed-xs");
                }
                println!("{payload}");
            } else {
                print_text_report(&report, rss, persist_ms, &stats);
                println!(
                    "embeddings: generated={} reused={} pending={} skipped_by_cap={} embed_ms={}",
                    embed.stats.generated,
                    embed.stats.reused,
                    embed.stats.pending,
                    embed.skipped_by_cap,
                    embed.embed_ms
                );
                println!(
                    "insight: communities={} processes={} entry_points={} \
                     modularity={:.4} insight_ms={}",
                    insight.communities,
                    insight.processes,
                    insight.entry_points,
                    insight.modularity,
                    insight_ms
                );
                println!(
                    "surface: routes={} tools={} fetch_edges={} surface_ms={}",
                    surface.routes.len(),
                    surface.tools.len(),
                    surface.fetches.len(),
                    surface_ms
                );
            }
        }
        Cmd::Query {
            text,
            repo,
            limit,
            kind,
            json,
        } => {
            let cwd = cwd();
            let mgr = cartoengram_mcp::repos::RepoManager::new(registry_dir(), cwd);
            let r = mgr.resolve(repo.as_deref())?;
            let engine =
                cartoengram_search::HybridEngine::load(&r.handle).context("carregando índice")?;
            let query_vec = if engine.has_vectors() {
                let mut embedder =
                    cartoengram_search::Embedder::new(&cartoengram_search::model_cache_dir())?;
                Some(embedder.embed_query(&text)?)
            } else {
                None
            };
            let hits = engine.search(
                &text,
                query_vec.as_deref(),
                limit,
                kind.as_deref(),
                CLI_VECTOR_MAX_DISTANCE,
            );
            let note = if engine.has_vectors() {
                "hybrid BM25+semantic via RRF"
            } else {
                "BM25-only — run `cartoengram analyze --embeddings` for semantic search"
            };
            if json {
                let symbols: Vec<serde_json::Value> = hits
                    .iter()
                    .map(|h| {
                        let mut s = serde_json::json!({
                            "uid": h.uid, "name": h.name, "kind": h.kind,
                            "filePath": h.file_path, "startLine": h.start_line,
                            "endLine": h.end_line, "sources": h.sources, "score": h.score,
                        });
                        if let Some(d) = h.semantic_distance {
                            s["semanticDistance"] = serde_json::json!(d);
                        }
                        s
                    })
                    .collect();
                println!(
                    "{}",
                    serde_json::json!({ "symbols": symbols, "note": note })
                );
            } else {
                if hits.is_empty() {
                    println!("nenhum resultado para \"{text}\" em {}", r.name);
                }
                for (i, h) in hits.iter().enumerate() {
                    println!(
                        "{:2}. {} ({}) — {}:{} [{}] {:.4}",
                        i + 1,
                        h.name,
                        h.kind,
                        h.file_path,
                        h.start_line,
                        h.sources.join(" + "),
                        h.score
                    );
                }
                println!("# {note}");
            }
        }
        Cmd::Context {
            name,
            uid,
            file_path,
            kind,
            content,
            repo,
        } => {
            let v = cartoengram_mcp::cli_bridge::context(
                registry_dir(),
                cwd(),
                cartoengram_mcp::cli_bridge::ContextArgs {
                    name,
                    uid,
                    file_path,
                    kind,
                    include_content: Some(content),
                    repo,
                },
            )?;
            print_json(&v)?;
        }
        Cmd::Cypher { statement, repo } => {
            let v = cartoengram_mcp::cli_bridge::cypher(
                registry_dir(),
                cwd(),
                cartoengram_mcp::cli_bridge::CypherArgs { statement, repo },
            )?;
            print_json(&v)?;
        }
        Cmd::Impact {
            target,
            direction,
            target_uid,
            file_path,
            kind,
            max_depth,
            relation_types,
            min_confidence,
            limit,
            offset,
            summary_only,
            repo,
        } => {
            // lista por vírgula com trim por item; vazios caem fora para que
            // `--relation-types ""` chegue como lista vazia e receba a
            // mensagem certa do tool ("relationTypes must not be empty").
            let relation_types = relation_types.map(|s| {
                s.split(',')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            });
            let v = cartoengram_mcp::cli_bridge::impact(
                registry_dir(),
                cwd(),
                cartoengram_mcp::cli_bridge::ImpactArgs {
                    target,
                    target_uid,
                    direction,
                    file_path,
                    kind,
                    max_depth,
                    relation_types,
                    min_confidence,
                    limit,
                    offset,
                    summary_only: Some(summary_only),
                    repo,
                },
            )?;
            print_json(&v)?;
        }
        Cmd::Trace {
            from,
            to,
            from_uid,
            from_file,
            to_uid,
            to_file,
            max_depth,
            repo,
        } => {
            let v = cartoengram_mcp::cli_bridge::trace(
                registry_dir(),
                cwd(),
                cartoengram_mcp::cli_bridge::TraceArgs {
                    from,
                    from_uid,
                    from_file,
                    to,
                    to_uid,
                    to_file,
                    max_depth,
                    repo,
                },
            )?;
            print_json(&v)?;
        }
        Cmd::DetectChanges {
            scope,
            base_ref,
            repo,
        } => {
            let v = cartoengram_mcp::cli_bridge::detect_changes(
                registry_dir(),
                cwd(),
                cartoengram_mcp::cli_bridge::DetectChangesArgs {
                    scope: Some(scope),
                    base_ref,
                    repo,
                },
            )?;
            print_json(&v)?;
        }
        Cmd::List => {
            let entries = list_repos(&registry_dir()).context("lendo registro global")?;
            print_list(&entries);
        }
        // stdout é o canal JSON-RPC do MCP: nada pode ser impresso aqui.
        Cmd::Mcp => cartoengram_mcp::run_stdio_server().context("servidor MCP")?,
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("erro: {e:#}");
        std::process::exit(1);
    }
}
