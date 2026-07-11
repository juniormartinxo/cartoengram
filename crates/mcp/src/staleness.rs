//! Staleness do índice: `lastCommit` gravado no `cartoengram.json` vs o HEAD
//! atual do repositório (spec §6). Qualquer falha de git é silenciosa — um
//! repo sem git (ou git ausente) nunca vira erro nem falso-stale.

use std::path::Path;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Staleness {
    pub is_stale: bool,
    /// `git rev-list --count <lastCommit>..HEAD`; `None` quando o git não
    /// consegue responder (histórico raso, commit reescrito, sem git).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commits_behind: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl Staleness {
    fn fresh() -> Self {
        Staleness {
            is_stale: false,
            commits_behind: None,
            hint: None,
        }
    }
}

fn git_stdout(repo: &Path, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(repo)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?;
    let s = s.trim();
    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

/// Compara `last_commit` (do índice) com o HEAD atual de `repo_root`.
pub fn check(repo_root: &Path, last_commit: Option<&str>) -> Staleness {
    let Some(last) = last_commit else {
        return Staleness::fresh();
    };
    let Some(head) = git_stdout(repo_root, &["rev-parse", "HEAD"]) else {
        return Staleness::fresh();
    };
    if head == last {
        return Staleness::fresh();
    }
    let commits_behind = git_stdout(
        repo_root,
        &["rev-list", "--count", &format!("{last}..HEAD")],
    )
    .and_then(|s| s.parse::<u64>().ok());
    let short = |s: &str| s.chars().take(7).collect::<String>();
    let behind = commits_behind
        .map(|n| format!(" ({n} commits behind)"))
        .unwrap_or_default();
    Staleness {
        is_stale: true,
        commits_behind,
        hint: Some(format!(
            "index at {} but HEAD is {}{behind} — run `cartoengram analyze`",
            short(last),
            short(&head)
        )),
    }
}
