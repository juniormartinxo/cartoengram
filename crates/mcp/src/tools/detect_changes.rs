//! `detect_changes`: git diff → símbolos indexados afetados + callers diretos
//! via CALLS (spec §5) + `affected_processes` (SP6: processos com algum step
//! entre os changed_symbols, com os uids que casaram).
//!
//! O mapeamento hunk→símbolo é por sobreposição de span NO ÍNDICE ATUAL —
//! por isso `staleness` acompanha TODO payload: com índice velho o mapeamento
//! é aproximado (ranges old E new são testados para tolerar deslocamentos).

use super::impact::direct_callers;
use super::resolve::SymbolRow;
use crate::repos::{RepoManager, run_query};
use crate::staleness;
use cartoengram_store::{cypher_str_escape, symbol_tables};
use rmcp::schemars;
use serde_json::json;
use std::sync::Arc;

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct DetectChangesArgs {
    /// What to analyze: 'unstaged' (default), 'staged', 'all', or 'compare'.
    #[serde(default)]
    pub scope: Option<String>,
    /// Branch/commit for 'compare' scope (e.g. 'main'). Required for compare.
    #[serde(default)]
    pub base_ref: Option<String>,
    /// Indexed repository name or path. Omit if only one repo is indexed.
    #[serde(default)]
    pub repo: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum FileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
}

impl FileStatus {
    fn as_str(self) -> &'static str {
        match self {
            FileStatus::Added => "added",
            FileStatus::Modified => "modified",
            FileStatus::Deleted => "deleted",
            FileStatus::Renamed => "renamed",
        }
    }
}

/// Diff de um arquivo em `--unified=0`: ranges 1-based `(start, count)` dos
/// dois lados (`count` omitido no hunk = 1; `count` 0 = inserção/deleção pura
/// ancorada em `start`).
#[derive(Debug)]
pub(crate) struct FileDiff {
    pub path: String,
    pub status: FileStatus,
    pub old_ranges: Vec<(u32, u32)>,
    pub new_ranges: Vec<(u32, u32)>,
}

fn parse_range(s: &str) -> Option<(u32, u32)> {
    // "-12,3" / "+7" (sem o sinal aqui)
    match s.split_once(',') {
        Some((a, b)) => Some((a.parse().ok()?, b.parse().ok()?)),
        None => Some((s.parse().ok()?, 1)),
    }
}

fn strip_prefix_path(s: &str) -> Option<&str> {
    let s = s.trim();
    if s == "/dev/null" {
        return None;
    }
    Some(
        s.strip_prefix("a/")
            .or_else(|| s.strip_prefix("b/"))
            .unwrap_or(s),
    )
}

/// Parser de `git diff --unified=0`. Renames puros (sem hunks) aparecem com
/// status `renamed` e ranges vazios.
pub(crate) fn parse_unified0(diff: &str) -> Vec<FileDiff> {
    let mut out: Vec<FileDiff> = Vec::new();
    let mut current: Option<FileDiff> = None;
    let mut old_path: Option<String> = None;
    let mut renamed = false;

    let flush = |current: &mut Option<FileDiff>, out: &mut Vec<FileDiff>| {
        if let Some(fd) = current.take() {
            out.push(fd);
        }
    };

    for line in diff.lines() {
        if line.starts_with("diff --git ") {
            flush(&mut current, &mut out);
            old_path = None;
            renamed = false;
        } else if let Some(rest) = line.strip_prefix("rename to ") {
            // rename puro: sem ---/+++; materializa o FileDiff aqui
            flush(&mut current, &mut out);
            renamed = true;
            current = Some(FileDiff {
                path: rest.trim().to_string(),
                status: FileStatus::Renamed,
                old_ranges: vec![],
                new_ranges: vec![],
            });
        } else if let Some(rest) = line.strip_prefix("--- ") {
            old_path = strip_prefix_path(rest).map(|s| s.to_string());
        } else if let Some(rest) = line.strip_prefix("+++ ") {
            let new_path = strip_prefix_path(rest).map(|s| s.to_string());
            let (path, status) = match (&old_path, &new_path) {
                (None, Some(n)) => (n.clone(), FileStatus::Added),
                (Some(o), None) => (o.clone(), FileStatus::Deleted),
                (_, Some(n)) if renamed => (n.clone(), FileStatus::Renamed),
                (_, Some(n)) => (n.clone(), FileStatus::Modified),
                (None, None) => continue,
            };
            // substitui um rename-puro pendente pelo diff com hunks
            current = Some(FileDiff {
                path,
                status,
                old_ranges: vec![],
                new_ranges: vec![],
            });
        } else if let Some(rest) = line.strip_prefix("@@ ") {
            let Some(fd) = current.as_mut() else { continue };
            let mut parts = rest.split_whitespace();
            let old = parts.next().and_then(|s| s.strip_prefix('-'));
            let new = parts.next().and_then(|s| s.strip_prefix('+'));
            if let Some(r) = old.and_then(parse_range) {
                fd.old_ranges.push(r);
            }
            if let Some(r) = new.and_then(parse_range) {
                fd.new_ranges.push(r);
            }
        }
    }
    flush(&mut current, &mut out);
    out
}

/// Sobreposição span do símbolo × range do hunk. `count == 0` é um ponto de
/// ancoragem (inserção/deleção adjacente à linha `start`).
fn overlaps(start_line: u64, end_line: u64, (s, c): (u32, u32)) -> bool {
    let s = u64::from(s);
    if s == 0 {
        return false; // "@@ -0,0" = arquivo novo, não ancora em linha real
    }
    let range_end = s + u64::from(c.max(1)) - 1;
    s <= end_line && range_end >= start_line
}

fn git_diff(
    repo_root: &std::path::Path,
    scope: &str,
    base_ref: Option<&str>,
) -> anyhow::Result<String> {
    let mut args: Vec<String> = vec!["diff".into(), "--unified=0".into()];
    match scope {
        "unstaged" => {}
        "staged" => args.push("--cached".into()),
        "all" => args.push("HEAD".into()),
        "compare" => {
            let base = base_ref.ok_or_else(|| {
                anyhow::anyhow!("scope 'compare' requires `base_ref` (e.g. 'main')")
            })?;
            args.push(base.to_string());
        }
        other => {
            anyhow::bail!("scope must be 'unstaged', 'staged', 'all' or 'compare', got '{other}'")
        }
    }
    let out = std::process::Command::new("git")
        .args(&args)
        .current_dir(repo_root)
        .output()
        .map_err(|e| anyhow::anyhow!("running git: {e}"))?;
    if !out.status.success() {
        anyhow::bail!(
            "git diff failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn risk(unique_callers: usize) -> &'static str {
    match unique_callers {
        0..=3 => "LOW",
        4..=9 => "MEDIUM",
        _ => "HIGH",
    }
}

pub async fn run(mgr: &RepoManager, args: DetectChangesArgs) -> anyhow::Result<serde_json::Value> {
    let scope = args.scope.as_deref().unwrap_or("unstaged");
    let repo = mgr.resolve(args.repo.as_deref())?;
    let diff = git_diff(&repo.repo_root, scope, args.base_ref.as_deref())?;
    let files = parse_unified0(&diff);

    let stale = staleness::check(&repo.repo_root, repo.meta.last_commit.as_deref());

    // símbolos do índice cujo span sobrepõe qualquer range (old OU new)
    let mut changed: Vec<(SymbolRow, usize)> = Vec::new(); // (símbolo, nº de hunks)
    for fd in &files {
        if fd.old_ranges.is_empty() && fd.new_ranges.is_empty() {
            continue; // rename puro
        }
        let path_esc = cypher_str_escape(&fd.path);
        for table in symbol_tables() {
            let cy = format!(
                "MATCH (n:`{table}`) WHERE n.filePath = '{path_esc}' \
                 RETURN n.id, n.name, n.filePath, n.startLine, n.endLine"
            );
            let rows = run_query(Arc::clone(&repo.handle), cy).await?;
            for row in &rows.rows {
                let start = row[3].as_u64().unwrap_or(0);
                let end = row[4].as_u64().unwrap_or(0);
                let hunks = fd
                    .old_ranges
                    .iter()
                    .chain(&fd.new_ranges)
                    .filter(|r| overlaps(start, end, **r))
                    .count();
                if hunks > 0 {
                    let uid = row[0].as_str().unwrap_or("").to_string();
                    changed.push((
                        SymbolRow {
                            uid: uid.clone(),
                            name: row[1].as_str().unwrap_or("").to_string(),
                            kind: table.to_string(),
                            file_path: row[2].as_str().unwrap_or("").to_string(),
                            start_line: start,
                            end_line: end,
                        },
                        hunks,
                    ));
                }
            }
        }
    }
    changed.sort_by(|a, b| {
        a.0.file_path
            .cmp(&b.0.file_path)
            .then_with(|| a.0.start_line.cmp(&b.0.start_line))
            .then_with(|| a.0.uid.cmp(&b.0.uid))
    });

    let uids: Vec<String> = changed.iter().map(|(s, _)| s.uid.clone()).collect();
    let callers_by_uid = direct_callers(&repo.handle, &uids).await?;

    let mut unique_callers: std::collections::HashSet<String> = std::collections::HashSet::new();
    let changed_symbols: Vec<serde_json::Value> = changed
        .iter()
        .map(|(symbol, hunks)| {
            let callers: Vec<serde_json::Value> = callers_by_uid
                .get(&symbol.uid)
                .map(|list| {
                    list.iter()
                        .map(|(c, conf)| {
                            unique_callers.insert(c.uid.clone());
                            let mut j = c.to_json();
                            j["line"] = json!(c.start_line);
                            j["confidence"] = json!(conf);
                            j
                        })
                        .collect()
                })
                .unwrap_or_default();
            let mut j = symbol.to_json();
            j["hunks"] = json!(hunks);
            j["direct_callers"] = json!(callers);
            j
        })
        .collect();

    // SP6: processos tocados pelos changed_symbols (menor conjunto útil para
    // "o que meu diff afeta em termos de fluxos de execução")
    let pmap = mgr.process_map(&repo).await?;
    let mut by_proc: std::collections::BTreeMap<usize, Vec<String>> =
        std::collections::BTreeMap::new();
    for (symbol, _) in &changed {
        for (proc_idx, _step) in pmap.steps_of(&symbol.uid) {
            by_proc
                .entry(*proc_idx)
                .or_default()
                .push(symbol.uid.clone());
        }
    }
    let affected_processes: Vec<serde_json::Value> = by_proc
        .into_iter()
        .map(|(idx, matched)| {
            let p = &pmap.processes[idx];
            json!({
                "id": p.id,
                "label": p.label,
                "processType": p.process_type,
                "matchedSymbols": matched,
            })
        })
        .collect();

    Ok(json!({
        "staleness": stale,
        "changed_files": files
            .iter()
            .map(|f| json!({"path": f.path, "status": f.status.as_str()}))
            .collect::<Vec<_>>(),
        "changed_symbols": changed_symbols,
        "affected_processes": affected_processes,
        "summary": {
            "files": files.len(),
            "symbols": changed.len(),
            "callers": unique_callers.len(),
            "risk": risk(unique_callers.len()),
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_unified0_basic_hunks() {
        let diff = "\
diff --git a/a.py b/a.py
index 111..222 100644
--- a/a.py
+++ b/a.py
@@ -2 +2 @@ def top(x):
-    return helper(x)
+    return helper(x + 0)
@@ -5,2 +5,3 @@ def helper(y):
-x
-y
+a
+b
+c
";
        let files = parse_unified0(diff);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, "a.py");
        assert_eq!(files[0].status, FileStatus::Modified);
        assert_eq!(files[0].old_ranges, vec![(2, 1), (5, 2)]);
        assert_eq!(files[0].new_ranges, vec![(2, 1), (5, 3)]);
    }

    #[test]
    fn parse_unified0_added_deleted_and_zero_counts() {
        let diff = "\
diff --git a/new.py b/new.py
--- /dev/null
+++ b/new.py
@@ -0,0 +1,4 @@
diff --git a/gone.py b/gone.py
--- a/gone.py
+++ /dev/null
@@ -1,7 +0,0 @@
";
        let files = parse_unified0(diff);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].status, FileStatus::Added);
        assert_eq!(files[0].old_ranges, vec![(0, 0)]);
        assert_eq!(files[0].new_ranges, vec![(1, 4)]);
        assert_eq!(files[1].status, FileStatus::Deleted);
        assert_eq!(files[1].path, "gone.py");
        assert_eq!(files[1].old_ranges, vec![(1, 7)]);
    }

    #[test]
    fn parse_unified0_pure_rename() {
        let diff = "\
diff --git a/old.py b/new.py
similarity index 100%
rename from old.py
rename to new.py
";
        let files = parse_unified0(diff);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].status, FileStatus::Renamed);
        assert_eq!(files[0].path, "new.py");
        assert!(files[0].old_ranges.is_empty() && files[0].new_ranges.is_empty());
    }

    #[test]
    fn overlap_semantics_including_anchor_points() {
        // span 4..=8
        assert!(overlaps(4, 8, (2, 3))); // toca o início
        assert!(overlaps(4, 8, (8, 1))); // última linha
        assert!(!overlaps(4, 8, (9, 2))); // depois
        assert!(!overlaps(4, 8, (1, 3))); // antes
        assert!(overlaps(4, 8, (5, 0))); // inserção ancorada dentro
        assert!(!overlaps(4, 8, (0, 0))); // arquivo novo: nunca ancora
    }
}
