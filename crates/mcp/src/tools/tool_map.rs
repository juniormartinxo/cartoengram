//! `tool_map`: definições de tools MCP/RPC — Tool nodes com description,
//! arquivo, handler (símbolo da aresta HANDLES_TOOL quando não é o File) e
//! processes (ENTRY_POINT_OF). Porte do toolMap do oráculo com o shape da
//! spec SP7 §6: `{tools, total}` (+message acionável quando vazio).

use super::route_map::linked_processes;
use crate::repos::{RepoManager, run_query};
use cartoengram_store::cypher_str_escape;
use rmcp::schemars;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct ToolMapArgs {
    /// Filter by tool name substring. Omit for all tools.
    #[serde(default)]
    pub tool: Option<String>,
    /// Indexed repository name or path. Omit if only one repo is indexed.
    #[serde(default)]
    pub repo: Option<String>,
}

pub async fn run(mgr: &RepoManager, args: ToolMapArgs) -> anyhow::Result<Value> {
    let repo = mgr.resolve(args.repo.as_deref())?;
    let filter = match &args.tool {
        Some(t) => format!(" WHERE n.name CONTAINS '{}'", cypher_str_escape(t)),
        None => String::new(),
    };

    let tools = run_query(
        repo.handle.clone(),
        format!(
            "MATCH (n:Tool){filter} RETURN n.id, n.name, n.filePath, n.description ORDER BY n.id"
        ),
    )
    .await?;

    if tools.rows.is_empty() {
        let message = match &args.tool {
            Some(t) => format!("No tools matching \"{t}\""),
            None => "No tool definitions found. Tools are detected from @mcp.tool/@app.tool/\
                     @server.tool decorators (Python), #[tool(description = ...)] attributes \
                     (Rust/rmcp) and *tool* TS files with inputSchema — re-run `cartoengram \
                     analyze` after adding them."
                .to_string(),
        };
        return Ok(json!({"tools": [], "total": 0, "message": message}));
    }

    // Handler-símbolo (HANDLES_TOOL cujo source não é o File do fallback).
    let handles = run_query(
        repo.handle.clone(),
        "MATCH (h)-[r:CodeRelation {type: 'HANDLES_TOOL'}]->(n:Tool) \
         RETURN n.id, h.id, h.name ORDER BY n.id"
            .to_string(),
    )
    .await?;
    let mut handler_of: HashMap<String, Value> = HashMap::new();
    for row in &handles.rows {
        let (Some(tool_id), Some(h_uid)) = (row[0].as_str(), row[1].as_str()) else {
            continue;
        };
        if h_uid.starts_with("File:") {
            continue;
        }
        handler_of.insert(tool_id.to_string(), row[2].clone());
    }

    let mut processes_of = linked_processes(repo.handle.clone(), "Tool").await?;

    let entries: Vec<Value> = tools
        .rows
        .iter()
        .map(|row| {
            let id = row[0].as_str().unwrap_or_default().to_string();
            let mut entry = json!({
                "name": row[1],
                "description": row[3],
                "filePath": row[2],
                "processes": processes_of.remove(&id).unwrap_or_default(),
            });
            if let Some(handler) = handler_of.remove(&id) {
                entry["handler"] = handler;
            }
            entry
        })
        .collect();

    Ok(json!({"total": entries.len(), "tools": entries}))
}
