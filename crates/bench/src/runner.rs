use std::fmt;
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Stdio};

use anyhow::{Context, Result};
use serde::Serialize;

use crate::measure::parse_time_v;

/// Código de saída usado pelo OOM killer do Linux (SIGKILL, 128 + 9).
const OOM_EXIT_CODE: i32 = 137;

/// Resultado categórico de uma execução medida.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum RunStatus {
    Ok,
    Crash(i32),
    Oom,
    Signal(i32),
}

impl fmt::Display for RunStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunStatus::Ok => write!(f, "ok"),
            RunStatus::Crash(_) => write!(f, "crash"),
            RunStatus::Oom => write!(f, "oom"),
            RunStatus::Signal(_) => write!(f, "signal"),
        }
    }
}

/// Resultado completo de uma execução medida via `/usr/bin/time -v`.
#[derive(Debug, Clone)]
pub struct RunResult {
    pub wall_secs: f64,
    pub max_rss_bytes: u64,
    pub status: RunStatus,
    pub stdout: String,
}

/// Executa `program` com `args` sob `/usr/bin/time -v`, capturando tempo de
/// parede e pico de RSS via um arquivo temporário (`-o`), e o stdout do
/// processo filho (para uso futuro de extração de contagens).
///
/// Erros de exit code, sinal ou OOM da ferramenta medida são resultado
/// (`RunStatus`), não erro do bench: a função só retorna `Err` por falha do
/// próprio bench (spawn do `time` falhou, tmpfile ilegível).
pub fn run_measured(program: &str, args: &[&str]) -> Result<RunResult> {
    let tmpfile = tempfile::Builder::new()
        .prefix("cartoengram-bench-time-")
        .tempfile()
        .context("falha ao criar arquivo temporário para saída de /usr/bin/time")?;
    let tmpfile_path = tmpfile.path().to_path_buf();

    let mut cmd = Command::new("/usr/bin/time");
    cmd.arg("-v")
        .arg("-o")
        .arg(&tmpfile_path)
        .arg(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());

    let output = cmd
        .output()
        .with_context(|| format!("falha ao executar /usr/bin/time para medir '{program}'"))?;

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();

    let status = if let Some(sig) = output.status.signal() {
        RunStatus::Signal(sig)
    } else {
        match output.status.code() {
            Some(0) => RunStatus::Ok,
            Some(OOM_EXIT_CODE) => RunStatus::Oom,
            Some(code) => RunStatus::Crash(code),
            None => RunStatus::Crash(-1),
        }
    };

    let time_v_output = std::fs::read_to_string(&tmpfile_path)
        .with_context(|| format!("falha ao ler saída de /usr/bin/time em {tmpfile_path:?}"))?;
    let metrics = parse_time_v(&time_v_output);

    Ok(RunResult {
        wall_secs: metrics.wall_secs,
        max_rss_bytes: metrics.max_rss_bytes,
        status,
        stdout,
    })
}

/// Verifica se `/usr/bin/time -v` (variante GNU, com estatísticas de
/// recursos) está disponível no sistema.
pub fn have_gnu_time() -> bool {
    let Ok(output) = Command::new("/usr/bin/time").arg("--version").output() else {
        return false;
    };
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let combined_lower = combined.to_lowercase();
    combined_lower.contains("gnu") || combined_lower.contains("resource")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_echo_ok() {
        let r = run_measured("/bin/echo", &["hello-bench"]).unwrap();
        assert!(matches!(r.status, RunStatus::Ok));
        assert!(r.stdout.contains("hello-bench"));
        assert!(r.max_rss_bytes > 0, "rss deveria ser medido");
    }

    #[test]
    fn nonzero_exit_is_crash_not_bench_error() {
        // `false` sai com 1: é resultado da ferramenta, não erro do bench
        let r = run_measured("/bin/sh", &["-c", "exit 3"]).unwrap();
        assert!(matches!(r.status, RunStatus::Crash(3)), "status={:?}", r.status);
    }

    #[test]
    fn have_gnu_time_true_here() {
        assert!(have_gnu_time());
    }
}
