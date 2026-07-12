//! `route_map`: mapa de rotas de API — Route nodes com handler, consumers
//! (FETCHES, com fetchCount do reason) e processes (ENTRY_POINT_OF). Porte
//! do routeMap do oráculo (local-backend.ts) com o shape da spec SP7 §6:
//! SEM responseKeys/errorKeys/middleware (shapes/middleware fora do escopo,
//! degradação documentada na description); 1 match → objeto único, 2+ →
//! `{routes, total}`, 0 → mensagem acionável.

use crate::repos::{RepoManager, run_query};
use cartoengram_store::cypher_str_escape;
use rmcp::schemars;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct RouteMapArgs {
    /// Filter by route URL substring (e.g. "/api/users"). Omit for all routes.
    #[serde(default)]
    pub route: Option<String>,
    /// Indexed repository name or path. Omit if only one repo is indexed.
    #[serde(default)]
    pub repo: Option<String>,
}

/// `|fetches:N` do reason da aresta FETCHES (oráculo: incluído só quando >1).
pub(crate) fn fetch_count_of(reason: &str) -> Option<u32> {
    let n: u32 = reason.split("|fetches:").nth(1)?.parse().ok()?;
    (n > 1).then_some(n)
}

fn as_str(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

/// Processes ligados por ENTRY_POINT_OF a nodes da tabela `table`
/// (Route/Tool), como `{source_id → [{id, label}]}`.
pub(crate) async fn linked_processes(
    handle: std::sync::Arc<cartoengram_store::ReadHandle>,
    table: &str,
) -> anyhow::Result<HashMap<String, Vec<Value>>> {
    let rows = run_query(
        handle,
        format!(
            "MATCH (src:`{table}`)-[r:CodeRelation {{type: 'ENTRY_POINT_OF'}}]->(p:Process) \
             RETURN src.id, p.id, p.label ORDER BY src.id, p.id"
        ),
    )
    .await?;
    let mut map: HashMap<String, Vec<Value>> = HashMap::new();
    for row in &rows.rows {
        let (Some(src), Some(pid)) = (as_str(&row[0]), as_str(&row[1])) else {
            continue;
        };
        map.entry(src)
            .or_default()
            .push(json!({"id": pid, "label": row[2]}));
    }
    Ok(map)
}

pub async fn run(mgr: &RepoManager, args: RouteMapArgs) -> anyhow::Result<Value> {
    let repo = mgr.resolve(args.repo.as_deref())?;
    let filter = match &args.route {
        Some(r) => format!(" WHERE n.name CONTAINS '{}'", cypher_str_escape(r)),
        None => String::new(),
    };

    let routes = run_query(
        repo.handle.clone(),
        format!("MATCH (n:Route){filter} RETURN n.id, n.name, n.method, n.filePath ORDER BY n.id"),
    )
    .await?;

    if routes.rows.is_empty() {
        let message = match &args.route {
            Some(r) => format!("No routes matching \"{r}\""),
            None => "No routes found in this project. Routes are detected from Next.js/Expo \
                     filesystem conventions, NestJS/FastAPI/Flask decorators and Django urls.py \
                     — re-run `cartoengram analyze` after adding them."
                .to_string(),
        };
        return Ok(json!({"routes": [], "total": 0, "message": message}));
    }

    // Consumers (FETCHES) num query separado, join em memória — evita
    // OPTIONAL MATCH e mantém o padrão inline {type} (regra lbug).
    let fetches = run_query(
        repo.handle.clone(),
        "MATCH (f:File)-[r:CodeRelation {type: 'FETCHES'}]->(n:Route) \
         RETURN n.id, f.name, f.filePath, r.reason ORDER BY n.id, f.filePath"
            .to_string(),
    )
    .await?;
    let mut consumers_of: HashMap<String, Vec<Value>> = HashMap::new();
    for row in &fetches.rows {
        let Some(route_id) = as_str(&row[0]) else {
            continue;
        };
        let reason = row[3].as_str().unwrap_or("");
        let mut consumer = json!({"name": row[1], "filePath": row[2]});
        if let Some(n) = fetch_count_of(reason) {
            consumer["fetchCount"] = json!(n);
        }
        consumers_of.entry(route_id).or_default().push(consumer);
    }

    let mut processes_of = linked_processes(repo.handle.clone(), "Route").await?;

    let entries: Vec<Value> = routes
        .rows
        .iter()
        .map(|row| {
            let id = as_str(&row[0]).unwrap_or_default();
            json!({
                "id": id,
                "url": row[1],
                "method": row[2],
                "filePath": row[3],
                "consumers": consumers_of.remove(&id).unwrap_or_default(),
                "processes": processes_of.remove(&id).unwrap_or_default(),
            })
        })
        .collect();

    // Spec §6: um único match colapsa para o objeto (sem wrapper).
    if entries.len() == 1 {
        return Ok(entries.into_iter().next().expect("len == 1"));
    }
    Ok(json!({"total": entries.len(), "routes": entries}))
}
