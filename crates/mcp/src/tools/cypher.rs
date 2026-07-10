//! `cypher`: query Cypher crua contra o índice, saída `{markdown, row_count}`
//! (paridade de formato com o oráculo). A conexão é read-only — escrita é
//! rejeitada pelo próprio engine.

use crate::repos::{RepoManager, run_query};
use cartoengram_store::QueryRows;
use rmcp::schemars;
use serde_json::json;

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct CypherArgs {
    /// Cypher statement to execute (read-only connection: writes are rejected
    /// by the engine).
    pub statement: String,
    /// Indexed repository name or path. Omit if only one repo is indexed.
    #[serde(default)]
    pub repo: Option<String>,
}

fn cell(v: &serde_json::Value) -> String {
    let s = match v {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    s.replace('|', "\\|").replace('\n', "\\n")
}

fn to_markdown(rows: &QueryRows) -> String {
    if rows.columns.is_empty() {
        return "(empty result)".into();
    }
    let mut md = String::new();
    md.push_str("| ");
    md.push_str(&rows.columns.join(" | "));
    md.push_str(" |\n|");
    md.push_str(&"---|".repeat(rows.columns.len()));
    for row in &rows.rows {
        md.push_str("\n| ");
        md.push_str(&row.iter().map(cell).collect::<Vec<_>>().join(" | "));
        md.push_str(" |");
    }
    md
}

pub async fn run(mgr: &RepoManager, args: CypherArgs) -> anyhow::Result<serde_json::Value> {
    let repo = mgr.resolve(args.repo.as_deref())?;
    let rows = run_query(repo.handle.clone(), args.statement).await?;
    Ok(json!({
        "markdown": to_markdown(&rows),
        "row_count": rows.rows.len(),
    }))
}
