//! `cartoengram.json`: metadados de uma indexação (nome, path, commit, stats).
//! `indexed_at` é ISO-8601 UTC formatado manualmente (sem dependência nova).

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexStats {
    pub files: u64,
    pub nodes: u64,
    pub edges: u64,
    /// Linhas de `CodeEmbedding` (hotfix 5.7): `Some(0)` permite ao
    /// re-analyze pular a abertura do índice antigo (buffer pool de 224 MiB)
    /// quando não há vetor a preservar. `None` = meta pré-hotfix (campo
    /// ausente) → o chamador DEVE assumir o pior e abrir o índice, nunca
    /// descartar vetores por metadado desconhecido. Também é paridade: o
    /// registry do oráculo carrega `stats.embeddings`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embeddings: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexMeta {
    pub name: String,
    pub path: String,
    pub last_commit: Option<String>,
    pub indexed_at: String,
    pub stats: IndexStats,
}

/// `git rev-parse HEAD` em `repo`; qualquer falha (não é repo, git ausente,
/// stdout vazio) → `None`.
pub fn git_head(repo: &Path) -> Option<String> {
    let output = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(repo)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let head = String::from_utf8(output.stdout).ok()?;
    let head = head.trim();
    if head.is_empty() {
        None
    } else {
        Some(head.to_string())
    }
}

/// Grava `<dir>/cartoengram.json` (pretty, camelCase).
pub fn write_meta(dir: &Path, meta: &IndexMeta) -> anyhow::Result<()> {
    let json = serde_json::to_string_pretty(meta)?;
    std::fs::write(dir.join("cartoengram.json"), json)?;
    Ok(())
}

/// Dias desde a época civil (1970-01-01) → (ano, mês, dia).
/// Algoritmo de calendário civil de Howard Hinnant (`civil_from_days`),
/// válido para qualquer `z` (dias desde epoch, podendo ser negativo).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

/// ISO-8601 UTC `YYYY-MM-DDTHH:MM:SSZ` (exatamente 20 chars) do instante atual,
/// calculado via aritmética de calendário civil a partir de epoch — sem
/// dependência de `chrono`.
///
/// Usada por `crate::meta::tests` e por `persist()` (Task 5) para preencher
/// `IndexMeta::indexed_at` antes de `write_meta`/`upsert_repo`.
pub fn iso8601_utc_now() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let secs_of_day = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let hh = secs_of_day / 3600;
    let mm = (secs_of_day % 3600) / 60;
    let ss = secs_of_day % 60;
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}
