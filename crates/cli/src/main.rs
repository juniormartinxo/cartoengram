use anyhow::Context;
use cartoengram_graph::write_jsonl;
use cartoengram_ingest::{AnalyzeOptions, AnalyzeReport, analyze};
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
    },
    /// Lista os repositórios já indexados (registro global).
    List,
    /// Servidor MCP (stdio) sobre os índices .cartoengram.
    Mcp,
}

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
        "imports: resolved={} unresolved={}",
        report.imports_resolved, report.imports_unresolved
    );
    println!(
        "calls: suprimidos_ambiguos={} refs_unresolved={} sem_enclosing={}",
        report.calls_suppressed_ambiguous, report.refs_unresolved, report.calls_without_enclosing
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

fn run() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Analyze {
            path,
            out,
            json,
            threads,
            max_file_size,
        } => {
            let opts = AnalyzeOptions {
                max_file_size,
                threads,
            };
            let (graph, report) = analyze(&path, &opts)?;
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
            let ctx = PersistContext {
                dest_dir: repo_root.join(".cartoengram"),
                last_commit: git_head(&repo_root),
                repo_name,
                registry_dir: registry_dir(),
                fail_before_swap: false,
                repo_root,
            };
            let t = Instant::now();
            let stats = persist(&graph, &ctx).context("persistindo índice")?;
            let persist_ms = t.elapsed().as_millis() as u64;
            append_gitignore_courtesy(&ctx.repo_root);

            let rss = peak_rss_bytes();
            if json {
                let payload = serde_json::json!({
                    "report": report,
                    "peak_rss_bytes": rss,
                    "persist_ms": persist_ms,
                    "db": stats,
                });
                println!("{payload}");
            } else {
                print_text_report(&report, rss, persist_ms, &stats);
            }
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
