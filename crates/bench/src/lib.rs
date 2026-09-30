//! `cartoengram-bench`: CLI, pré-checagem fail-fast e orquestração do
//! corpus. Amarra `corpus` (repos-alvo) + `runner` (spawn medido) +
//! `extract` (contagens best-effort) + `report` (formatação) num binário
//! que trata `cartoengram` e `gitnexus` como caixa-preta (nenhum outro
//! crate do workspace é tocado).

pub mod corpus;
pub mod extract;
pub mod measure;
pub mod qualify;
pub mod report;
pub mod runner;

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};

use corpus::Repo;
use report::{BenchReport, RepoReport, RunResultLite, ToolRow};
use runner::RunResult;

/// Ferramenta a ser medida (seleção via `--only`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Tool {
    Cartoengram,
    Gitnexus,
}

impl Tool {
    fn name(self) -> &'static str {
        match self {
            Tool::Cartoengram => "cartoengram",
            Tool::Gitnexus => "gitnexus",
        }
    }
}

/// `cartoengram-bench`: compara `cartoengram analyze` e `gitnexus analyze`
/// (tempo, RSS-pico, tamanho de índice) nos repos do corpus.
#[derive(Debug, Parser)]
#[command(
    name = "cartoengram-bench",
    about = "Benchmark comparativo cartoengram vs GitNexus (tempo, RSS, tamanho de índice)",
    args_conflicts_with_subcommands = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<BenchCommand>,

    /// Subconjunto do corpus por nome, separado por vírgula (ex.: d3,zellij).
    /// Default: os 5 repos do corpus padrão.
    #[arg(long, value_delimiter = ',')]
    pub repos: Option<Vec<String>>,

    /// Restringe a corrida a uma única ferramenta (cartoengram ou gitnexus).
    #[arg(long, value_enum)]
    pub only: Option<Tool>,

    /// Número de execuções por repo×ferramenta; descarta a 1ª (warm-up)
    /// quando > 1 e mantém a de menor wall-time.
    #[arg(long, default_value_t = 1)]
    pub runs: u32,

    /// Emite o relatório em JSON no stdout em vez de texto.
    #[arg(long)]
    pub json: bool,

    /// Também grava o relatório em markdown neste arquivo.
    #[arg(long)]
    pub out: Option<PathBuf>,

    /// Caminho/nome do binário cartoengram (default: resolvido do PATH).
    #[arg(long, default_value = "cartoengram")]
    pub cartoengram_bin: String,

    /// Caminho/nome do binário gitnexus (default: resolvido do PATH).
    #[arg(long, default_value = "gitnexus")]
    pub gitnexus_bin: String,
}

/// Subcomandos. Sem subcomando, o binário mede tempo/RSS como sempre.
#[derive(Debug, Subcommand)]
pub enum BenchCommand {
    /// Corpus de qualificação: relações esperadas verificadas no código,
    /// busca e linha de base (ver corpus/README.md).
    Corpus(qualify::CorpusArgs),
}

/// Extensões tratadas como "arquivo-fonte" para o contador contextual
/// exibido no relatório (`source_files`). Best-effort e aproximado — não é
/// uma métrica dura (essas vêm de `time -v`/`du`); serve só para calibrar o
/// leitor sobre o tamanho do repo.
const SOURCE_EXTENSIONS: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "go", "java", "c", "h", "cc", "cpp", "hpp",
    "hh", "rb", "php", "cs", "swift", "kt", "kts", "scala", "m", "mm", "sh", "vue",
];

/// Diretórios que nunca contam como fonte (dependências vendorizadas,
/// artefatos de build, controle de versão, índices das próprias
/// ferramentas medidas).
const SKIP_DIR_NAMES: &[&str] = &[
    "node_modules",
    "target",
    "dist",
    "build",
    "vendor",
    ".git",
    ".cartoengram",
    ".gitnexus",
];

/// Conta recursivamente arquivos com extensão de código-fonte reconhecida
/// sob `root`, pulando diretórios ocultos e os listados em
/// `SKIP_DIR_NAMES`. Melhor esforço: erros de leitura de um subdiretório
/// resultam em 0 para aquela subárvore, sem propagar falha.
fn count_source_files(root: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(root) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if file_type.is_dir() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') || SKIP_DIR_NAMES.contains(&name.as_ref()) {
                continue;
            }
            total += count_source_files(&path);
        } else if file_type.is_file() {
            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                if SOURCE_EXTENSIONS.contains(&ext) {
                    total += 1;
                }
            }
        }
    }
    total
}

/// Verifica que `bin` é resolvível/executável via `<bin> --version`. Só o
/// `Err` de spawn (bin não encontrado / sem permissão de execução) importa
/// aqui — um exit code não-zero de `--version` (ex.: flag não suportada)
/// ainda prova que o binário existe e roda.
fn check_bin_resolvable(bin: &str) -> Result<()> {
    Command::new(bin)
        .arg("--version")
        .output()
        .with_context(|| {
            format!("binário '{bin}' não encontrado ou não executável (verifique instalação/PATH)")
        })?;
    Ok(())
}

/// Ferramentas a medir dado `--only` (ou ambas, por default), com seus
/// binários resolvidos.
fn selected_tools(cli: &Cli) -> Vec<(Tool, &str)> {
    match cli.only {
        Some(Tool::Cartoengram) => vec![(Tool::Cartoengram, cli.cartoengram_bin.as_str())],
        Some(Tool::Gitnexus) => vec![(Tool::Gitnexus, cli.gitnexus_bin.as_str())],
        None => vec![
            (Tool::Cartoengram, cli.cartoengram_bin.as_str()),
            (Tool::Gitnexus, cli.gitnexus_bin.as_str()),
        ],
    }
}

/// Args fixos (spec Global Constraints) para cada ferramenta.
fn tool_args(tool: Tool, repo_path_str: &str) -> Vec<&str> {
    match tool {
        Tool::Cartoengram => vec!["analyze", repo_path_str, "--json"],
        Tool::Gitnexus => vec!["analyze", repo_path_str, "--force"],
    }
}

/// Diretório de índice de cada ferramenta, relativo ao repo.
fn index_dir(tool: Tool, repo_path: &Path) -> PathBuf {
    match tool {
        Tool::Cartoengram => repo_path.join(".cartoengram"),
        Tool::Gitnexus => repo_path.join(".gitnexus"),
    }
}

/// Roda `bin` sobre `repo_path` `runs` vezes (mínimo 1), descartando a 1ª
/// corrida como warm-up quando `runs > 1`, e mantém a de menor wall-time.
fn run_tool_measured(tool: Tool, bin: &str, repo_path: &Path, runs: u32) -> Result<RunResult> {
    let repo_path_str = repo_path.to_string_lossy().into_owned();
    let args = tool_args(tool, &repo_path_str);
    let total_runs = runs.max(1);

    let mut results = Vec::with_capacity(total_runs as usize);
    for _ in 0..total_runs {
        let r = runner::run_measured(bin, &args)
            .with_context(|| format!("falha ao medir '{bin}' sobre {}", repo_path.display()))?;
        results.push(r);
    }

    let kept = if total_runs > 1 {
        &results[1..]
    } else {
        &results[..]
    };

    Ok(kept
        .iter()
        .min_by(|a, b| a.wall_secs.total_cmp(&b.wall_secs))
        .cloned()
        .expect("kept sempre tem ao menos 1 elemento (total_runs >= 1)"))
}

/// Monta a `ToolRow` de um repo×ferramenta: roda, extrai contagens
/// best-effort do stdout e mede o tamanho do índice em disco.
fn build_row(tool: Tool, bin: &str, repo: &Repo, runs: u32) -> Result<ToolRow> {
    let run_result = run_tool_measured(tool, bin, &repo.path, runs)?;
    let counts = match tool {
        Tool::Cartoengram => extract::from_cartoengram_json(&run_result.stdout),
        Tool::Gitnexus => extract::from_gitnexus_stdout(&run_result.stdout),
    };
    let index_bytes = measure::dir_size_bytes(&index_dir(tool, &repo.path));

    Ok(ToolRow {
        tool: tool.name().to_string(),
        run: RunResultLite {
            wall_secs: run_result.wall_secs,
            max_rss_bytes: run_result.max_rss_bytes,
            status: run_result.status,
        },
        counts,
        index_bytes,
    })
}

/// Host curto para o cabeçalho do relatório: tenta `hostname`, cai para
/// `$HOSTNAME`, cai para um valor fixo. Nunca falha o bench por isso.
fn host_string() -> String {
    if let Ok(out) = Command::new("hostname").output() {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() {
                return s;
            }
        }
    }
    std::env::var("HOSTNAME").unwrap_or_else(|_| "host-desconhecido".to_string())
}

/// Data curta (`AAAA-MM-DD`) via `date +%F`, para não reimplementar
/// calendário. Nunca falha o bench por isso.
fn date_string() -> String {
    if let Ok(out) = Command::new("date").arg("+%F").output() {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() {
                return s;
            }
        }
    }
    "data-desconhecida".to_string()
}

/// Ponto de entrada real, chamado por `main.rs`. Faz a pré-checagem
/// fail-fast (spec Global Constraints), roda o corpus selecionado e emite
/// o relatório.
pub fn run() -> Result<()> {
    let cli = Cli::parse();
    run_with(&cli)
}

fn run_with(cli: &Cli) -> Result<()> {
    if let Some(BenchCommand::Corpus(args)) = &cli.command {
        return qualify::run(args);
    }

    // --- 1. pré-checagem fail-fast (ANTES de qualquer corrida) ---
    if !runner::have_gnu_time() {
        bail!(
            "GNU time não encontrado ou não é a variante GNU: instale GNU time (apt install time)"
        );
    }

    let tools = selected_tools(cli);
    for (tool, bin) in &tools {
        check_bin_resolvable(bin)
            .with_context(|| format!("binário da ferramenta '{}' inválido", tool.name()))?;
    }

    let requested_repos = match &cli.repos {
        Some(names) => corpus::resolve(names),
        None => corpus::default_corpus(),
    };
    if requested_repos.is_empty() {
        bail!("nenhum repo do corpus corresponde ao filtro --repos fornecido");
    }

    let mut existing_repos = Vec::new();
    for repo in &requested_repos {
        if repo.path.is_dir() {
            existing_repos.push(repo.clone());
        } else {
            eprintln!(
                "aviso: repo '{}' não encontrado em {} — pulando",
                repo.name,
                repo.path.display()
            );
        }
    }
    if existing_repos.is_empty() {
        bail!("nenhum dos repos selecionados existe em disco (verifique ~/apps/community/)");
    }

    // --- 2. orquestração: para cada repo x ferramenta selecionada ---
    let mut repo_reports = Vec::with_capacity(existing_repos.len());
    for repo in &existing_repos {
        eprintln!("medindo repo '{}'...", repo.name);
        let source_files = count_source_files(&repo.path);
        let mut rows = Vec::with_capacity(tools.len());
        for (tool, bin) in &tools {
            eprintln!("  {} ...", tool.name());
            rows.push(build_row(*tool, bin, repo, cli.runs)?);
        }
        repo_reports.push(RepoReport {
            repo: repo.name.to_string(),
            source_files,
            rows,
        });
    }

    // --- 3. montar o relatório ---
    let bench_report = BenchReport {
        host: host_string(),
        date: date_string(),
        caveat: report::CAVEAT.into(),
        repos: repo_reports,
    };

    // --- 4. emitir ---
    if cli.json {
        println!("{}", report::render_json(&bench_report)?);
    } else {
        println!("{}", report::render_text(&bench_report));
    }
    if let Some(out_path) = &cli.out {
        std::fs::write(out_path, report::render_markdown(&bench_report))
            .with_context(|| format!("falha ao gravar relatório em {}", out_path.display()))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // `tool_args` é a função mais consequente da task: é ela que garante os
    // flags fixos do design (§Global Constraints). Incluir --embeddings/
    // --skills por acidente mudaria o que está sendo medido (download/
    // inferência de modelo em vez de indexação) — regressão silenciosa que
    // nenhum outro teste detectaria, já que é uma função pura sem I/O.
    #[test]
    fn cartoengram_args_are_analyze_path_json_without_embeddings_or_skills() {
        let args = tool_args(Tool::Cartoengram, "algum/path");
        assert_eq!(args, vec!["analyze", "algum/path", "--json"]);
        assert!(!args.contains(&"--embeddings"));
        assert!(!args.contains(&"--skills"));
    }

    #[test]
    fn gitnexus_args_are_analyze_path_force_without_embeddings_or_skills() {
        let args = tool_args(Tool::Gitnexus, "algum/path");
        assert_eq!(args, vec!["analyze", "algum/path", "--force"]);
        assert!(!args.contains(&"--embeddings"));
        assert!(!args.contains(&"--skills"));
    }
}
