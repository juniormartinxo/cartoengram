//! `query`: busca LEXICAL degradada por nome de símbolo (decisão de
//! brainstorming SP4) — exact > prefix > substring, case-insensitive,
//! desempate determinístico. A busca híbrida BM25+vector chega no M4 sem
//! mudar o nome nem a superfície da tool; a nota de degradação acompanha
//! toda resposta.

use crate::repos::{RepoManager, run_query};
use cartoengram_store::{cypher_str_escape, symbol_tables};
use rmcp::schemars;
use serde_json::json;

pub const QUERY_DEFAULT_LIMIT: u32 = 10;
pub const QUERY_MAX_LIMIT: u32 = 100;

pub const DEGRADED_NOTE: &str =
    "lexical name match (degraded) — hybrid search lands in M4";

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct QueryArgs {
    /// Symbol name to search for (lexical match: exact > prefix > substring,
    /// case-insensitive).
    pub search_query: String,
    /// Filter by symbol kind (e.g. 'Function', 'Class', 'Method', 'Struct').
    #[serde(default)]
    pub kind: Option<String>,
    /// Max symbols returned (default 10, 1..=100).
    #[serde(default)]
    pub limit: Option<u32>,
    /// Include full symbol source code (default false).
    #[serde(default)]
    pub include_content: Option<bool>,
    /// Indexed repository name or path. Omit if only one repo is indexed.
    #[serde(default)]
    pub repo: Option<String>,
}

struct Hit {
    uid: String,
    name: String,
    kind: &'static str,
    file_path: String,
    start_line: u64,
    end_line: u64,
    content: Option<String>,
    score: u8,
}

fn match_type(score: u8) -> &'static str {
    match score {
        3 => "exact",
        2 => "prefix",
        _ => "substring",
    }
}

pub async fn run(mgr: &RepoManager, args: QueryArgs) -> anyhow::Result<serde_json::Value> {
    let q = args.search_query.trim();
    if q.is_empty() {
        anyhow::bail!("search_query must be a non-empty string");
    }
    let limit = super::require_range(
        "limit",
        args.limit.unwrap_or(QUERY_DEFAULT_LIMIT),
        1,
        QUERY_MAX_LIMIT,
    )? as usize;
    let include_content = args.include_content.unwrap_or(false);

    let tables: Vec<&'static str> = match &args.kind {
        Some(k) => {
            let kl = k.to_lowercase();
            let t: Vec<_> = symbol_tables()
                .into_iter()
                .filter(|t| t.to_lowercase() == kl)
                .collect();
            if t.is_empty() {
                anyhow::bail!(
                    "unknown kind '{k}' — valid kinds: {}",
                    symbol_tables().join(", ")
                );
            }
            t
        }
        None => symbol_tables(),
    };

    let repo = mgr.resolve(args.repo.as_deref())?;
    let q_lower = q.to_lowercase();
    let q_esc = cypher_str_escape(&q_lower);
    let content_col = if include_content { ", n.content" } else { "" };

    let mut hits: Vec<Hit> = Vec::new();
    for table in tables {
        let cy = format!(
            "MATCH (n:`{table}`) WHERE toLower(n.name) CONTAINS '{q_esc}' \
             RETURN n.id, n.name, n.filePath, n.startLine, n.endLine{content_col} \
             LIMIT {limit}"
        );
        let rows = run_query(repo.handle.clone(), cy).await?;
        for row in rows.rows {
            let name = row[1].as_str().unwrap_or("").to_string();
            let name_lower = name.to_lowercase();
            let score = if name_lower == q_lower {
                3
            } else if name_lower.starts_with(&q_lower) {
                2
            } else {
                1
            };
            hits.push(Hit {
                uid: row[0].as_str().unwrap_or("").to_string(),
                name,
                kind: table,
                file_path: row[2].as_str().unwrap_or("").to_string(),
                start_line: row[3].as_u64().unwrap_or(0),
                end_line: row[4].as_u64().unwrap_or(0),
                content: row
                    .get(5)
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                score,
            });
        }
    }

    hits.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.file_path.cmp(&b.file_path))
            .then_with(|| a.uid.cmp(&b.uid))
    });
    hits.truncate(limit);

    let symbols: Vec<serde_json::Value> = hits
        .into_iter()
        .map(|h| {
            let mut s = json!({
                "uid": h.uid,
                "name": h.name,
                "kind": h.kind,
                "filePath": h.file_path,
                "startLine": h.start_line,
                "endLine": h.end_line,
                "matchType": match_type(h.score),
            });
            if let Some(content) = h.content {
                s["content"] = json!(content);
            }
            s
        })
        .collect();

    Ok(json!({ "symbols": symbols, "note": DEGRADED_NOTE }))
}
