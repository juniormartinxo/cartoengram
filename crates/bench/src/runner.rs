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

    let time_v_output = std::fs::read_to_string(&tmpfile_path)
        .with_context(|| format!("falha ao ler saída de /usr/bin/time em {tmpfile_path:?}"))?;
    let metrics = parse_time_v(&time_v_output);

    // O GNU `time` sempre propaga morte-por-sinal do PROCESSO MEDIDO como o
    // seu PRÓPRIO exit code (128+N, WIFEXITED=true no wrapper `time`), exceto
    // para SIGKILL onde por coincidência dá 137 (que já cai no branch Oom).
    // Ou seja, `output.status.signal()` só dispararia se o `time` em si
    // fosse morto por sinal — irrelevante aqui. A única fonte confiável do
    // sinal do processo medido é a linha "Command terminated by signal N"
    // que o `time` escreve no arquivo de `-o`, então ela tem prioridade.
    let status = if let Some(sig) = parse_signal_from_time_v(&time_v_output) {
        RunStatus::Signal(sig)
    } else if let Some(sig) = output.status.signal() {
        // Defensivo: se o próprio wrapper `time` morrer por sinal (não o
        // processo medido), reportamos esse sinal também.
        RunStatus::Signal(sig)
    } else {
        match output.status.code() {
            Some(0) => RunStatus::Ok,
            // Heurística best-effort: 137 (128+9) é o código que o `time`
            // reporta tanto para SIGKILL explícito quanto para o OOM killer
            // do Linux (que mata via SIGKILL). Não há como distinguir os
            // dois casos apenas pela saída do `time -v`.
            Some(OOM_EXIT_CODE) => RunStatus::Oom,
            Some(code) => RunStatus::Crash(code),
            // Inatingível na prática em Unix: um ExitStatus sempre expõe
            // `code()` ou `signal()` (já checado acima) — mantido como rede
            // de segurança para não entrar em pânico caso isso mude.
            None => RunStatus::Crash(-1),
        }
    };

    Ok(RunResult {
        wall_secs: metrics.wall_secs,
        max_rss_bytes: metrics.max_rss_bytes,
        status,
        stdout,
    })
}

/// Extrai o número do sinal da linha `"Command terminated by signal N"` que
/// o GNU `time -v` escreve na saída de `-o` quando o processo medido morre
/// por sinal. Retorna `None` se a linha não estiver presente (execução
/// normal ou terminação por exit code comum).
fn parse_signal_from_time_v(time_v_output: &str) -> Option<i32> {
    for line in time_v_output.lines() {
        if let Some(rest) = line.trim().strip_prefix("Command terminated by signal ") {
            if let Ok(sig) = rest.trim().parse::<i32>() {
                return Some(sig);
            }
        }
    }
    None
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
        assert!(
            matches!(r.status, RunStatus::Crash(3)),
            "status={:?}",
            r.status
        );
    }

    #[test]
    fn have_gnu_time_true_here() {
        assert!(have_gnu_time());
    }

    #[test]
    fn signal_from_measured_process_is_signal_not_crash() {
        // GNU `time` propaga morte-por-sinal do filho como seu PRÓPRIO exit
        // code (128+N, WIFEXITED=true no wrapper) — não como WIFSIGNALED do
        // próprio `time`. A única fonte confiável do sinal real é a linha
        // "Command terminated by signal N" escrita no arquivo de -o.
        let r = run_measured("/bin/sh", &["-c", "kill -SEGV $$"]).unwrap();
        assert!(
            matches!(r.status, RunStatus::Signal(11)),
            "status={:?}",
            r.status
        );
    }
}
