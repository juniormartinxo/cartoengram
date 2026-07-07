use anyhow::Context;
use cartoengram_graph::write_jsonl;
use cartoengram_ingest::{AnalyzeOptions, AnalyzeReport, analyze};
use clap::{Parser, Subcommand};
use std::io::Write;
use std::path::PathBuf;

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

fn print_text_report(report: &AnalyzeReport, rss: Option<u64>) {
    println!("== cartoengram analyze ==");
    println!("arquivos por linguagem:");
    for (lang, n) in &report.files_by_lang {
        println!("  {lang:<12} {n}");
    }
    println!("loc total: {}", report.loc_total);
    println!(
        "skips: too_large={} non_utf8={} failed={} syntax_errors={}",
        report.skipped_too_large,
        report.skipped_non_utf8,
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
        "calls: unresolved={} sem_enclosing={}",
        report.unresolved_calls, report.calls_without_enclosing
    );
    let p = &report.phase_ms;
    println!(
        "tempo (ms): scan={} structure={} parse={} build={}",
        p.scan, p.structure, p.parse, p.build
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
    if let Some(rss) = rss {
        println!("pico RSS: {} MB", rss / (1024 * 1024));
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
            let rss = peak_rss_bytes();
            if json {
                let payload = serde_json::json!({ "report": report, "peak_rss_bytes": rss });
                println!("{payload}");
            } else {
                print_text_report(&report, rss);
            }
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("erro: {e:#}");
        std::process::exit(1);
    }
}
