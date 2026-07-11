//! `query`: busca HÍBRIDA — BM25 + semântica (quando o índice tem embeddings)
//! fundidas por RRF K=60 (SP5, spec §5.4). Sem vetores no índice, degrada
//! para BM25-only com nota acionável. `task_context`/`goal` são aceitos por
//! paridade de schema com o oráculo e IGNORADOS até M5 (re-ranking por
//! contexto) — a nota informa, sem fingir ranking que não fazemos.

use crate::repos::{RepoManager, run_query};
use cartoengram_store::{cypher_str_escape, symbol_tables};
use rmcp::schemars;
use serde_json::json;
use std::sync::Arc;

pub const QUERY_DEFAULT_LIMIT: u32 = 10;
pub const QUERY_MAX_LIMIT: u32 = 100;
/// Cosine distance máxima aceita no MCP (constante do oráculo; CLI usa 0.5).
pub const MCP_VECTOR_MAX_DISTANCE: f64 = 0.6;

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct QueryArgs {
    /// Natural language or keyword search query.
    pub search_query: String,
    /// Filter by symbol kind (e.g. 'Function', 'Class', 'Method', 'File').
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
    /// What you are working on. Accepted for schema parity with GitNexus;
    /// context re-ranking arrives with M5 (currently ignored, noted in output).
    #[serde(default)]
    pub task_context: Option<String>,
    /// What you want to find. Accepted for schema parity with GitNexus;
    /// context re-ranking arrives with M5 (currently ignored, noted in output).
    #[serde(default)]
    pub goal: Option<String>,
}

fn valid_kind(kind: &str) -> bool {
    kind.eq_ignore_ascii_case("File")
        || symbol_tables()
            .iter()
            .any(|t| t.eq_ignore_ascii_case(kind))
}

pub async fn run(mgr: &RepoManager, args: QueryArgs) -> anyhow::Result<serde_json::Value> {
    let q = args.search_query.trim().to_string();
    if q.is_empty() {
        anyhow::bail!("search_query must be a non-empty string");
    }
    let limit = super::require_range(
        "limit",
        args.limit.unwrap_or(QUERY_DEFAULT_LIMIT),
        1,
        QUERY_MAX_LIMIT,
    )? as usize;
    if let Some(k) = &args.kind {
        if !valid_kind(k) {
            anyhow::bail!(
                "unknown kind '{k}' — valid kinds: File, {}",
                symbol_tables().join(", ")
            );
        }
    }
    let include_content = args.include_content.unwrap_or(false);

    let repo = mgr.resolve(args.repo.as_deref())?;
    let engine = mgr.engine(&repo).await?;

    let query_vec = if engine.has_vectors() {
        Some(mgr.embed_query(q.clone()).await?)
    } else {
        None
    };
    let hits = engine.search(
        &q,
        query_vec.as_deref(),
        limit,
        args.kind.as_deref(),
        MCP_VECTOR_MAX_DISTANCE,
    );

    let mut symbols = Vec::with_capacity(hits.len());
    for h in &hits {
        let mut s = json!({
            "uid": h.uid,
            "name": h.name,
            "kind": h.kind,
            "filePath": h.file_path,
            "startLine": h.start_line,
            "endLine": h.end_line,
            "sources": h.sources,
            "score": h.score,
        });
        if let Some(d) = h.semantic_distance {
            s["semanticDistance"] = json!(d);
        }
        if include_content {
            let table = h.uid.split(':').next().unwrap_or("");
            let cy = format!(
                "MATCH (n:`{table}` {{id: '{}'}}) RETURN n.content",
                cypher_str_escape(&h.uid)
            );
            let rows = run_query(Arc::clone(&repo.handle), cy).await?;
            if let Some(content) = rows.rows.first().and_then(|r| r.first()) {
                s["content"] = content.clone();
            }
        }
        symbols.push(s);
    }

    let mut note = if engine.has_vectors() {
        "hybrid BM25+semantic via RRF".to_string()
    } else {
        "BM25-only — run `cartoengram analyze --embeddings` for semantic search".to_string()
    };
    if args.task_context.is_some() || args.goal.is_some() {
        note.push_str("; task_context/goal are accepted for schema parity and ignored until M5");
    }

    Ok(json!({ "symbols": symbols, "note": note }))
}
