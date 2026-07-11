//! `trace`: menor caminho direcionado entre dois símbolos sobre arestas
//! CALLS + HAS_METHOD (spec §5) — BFS por níveis com fronteira ordenada
//! (determinismo), chunks de uids e cap de visitados. Sem caminho, reporta o
//! nó mais distante alcançado; sem modo cross-repo/@group na v1.

use super::resolve::{Resolved, SymbolRow, resolve_symbol, unresolved_payload};
use crate::repos::{RepoManager, run_query};
use cartoengram_store::cypher_str_escape;
use rmcp::schemars;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

pub const TRACE_DEFAULT_MAX_DEPTH: u32 = 10;
pub const TRACE_MAX_MAX_DEPTH: u32 = 30;
/// Cap de nós visitados — BFS nunca cresce sem limite (grafo real: ~10⁵ nós).
pub const TRACE_VISIT_CAP: usize = 50_000;
const CHUNK: usize = 100;
/// Uma query POR TIPO com pattern inline — NUNCA `r.type IN [...]` em WHERE
/// (bug do engine lbug 0.18 no scan multi-pair corrompe bindings do nó de
/// origem; ver NOTA em `impact.rs` e o doc de resultados do hotfix).
const TRAVERSAL_TYPES: [&str; 2] = ["CALLS", "HAS_METHOD"];

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct TraceArgs {
    /// Source symbol name.
    #[serde(default)]
    pub from: Option<String>,
    /// Source symbol UID (zero-ambiguity).
    #[serde(default)]
    pub from_uid: Option<String>,
    /// Source file path suffix for disambiguation.
    #[serde(default)]
    pub from_file: Option<String>,
    /// Target symbol name.
    #[serde(default)]
    pub to: Option<String>,
    /// Target symbol UID (zero-ambiguity).
    #[serde(default)]
    pub to_uid: Option<String>,
    /// Target file path suffix for disambiguation.
    #[serde(default)]
    pub to_file: Option<String>,
    /// Maximum path length in hops (default 10, 1..=30).
    #[serde(default, rename = "maxDepth")]
    pub max_depth: Option<u32>,
    /// Indexed repository name or path. Omit if only one repo is indexed.
    #[serde(default)]
    pub repo: Option<String>,
}

struct NodeInfo {
    symbol: SymbolRow,
    depth: u32,
    /// (uid do pai, tipo da aresta, confidence) — None na raiz.
    via: Option<(String, String, f64)>,
    /// Ordem de descoberta no BFS (para `furthest` determinístico).
    order: usize,
}

async fn resolve_endpoint(
    handle: &Arc<cartoengram_store::ReadHandle>,
    which: &str,
    name: Option<&str>,
    uid: Option<&str>,
    file: Option<&str>,
) -> anyhow::Result<Result<SymbolRow, serde_json::Value>> {
    if name.is_none() && uid.is_none() {
        anyhow::bail!(
            "pass `{which}` (symbol name) or `{which}_uid` — destination-less traces are \
             cross-repo only and out of scope in v1"
        );
    }
    let resolved = resolve_symbol(handle, name, uid, file, None).await?;
    if let Some(mut payload) = unresolved_payload(&resolved) {
        payload["which"] = json!(which);
        return Ok(Err(payload));
    }
    let Resolved::One(s) = resolved else {
        unreachable!()
    };
    Ok(Ok(s))
}

pub async fn run(mgr: &RepoManager, args: TraceArgs) -> anyhow::Result<serde_json::Value> {
    let max_depth = super::require_range(
        "maxDepth",
        args.max_depth.unwrap_or(TRACE_DEFAULT_MAX_DEPTH),
        1,
        TRACE_MAX_MAX_DEPTH,
    )?;
    // valida o contrato de chamada ANTES de resolver qualquer endpoint —
    // um `from` ambíguo não pode mascarar a ausência de `to`
    for (which, name, uid) in [
        ("from", &args.from, &args.from_uid),
        ("to", &args.to, &args.to_uid),
    ] {
        if name.is_none() && uid.is_none() {
            anyhow::bail!(
                "pass `{which}` (symbol name) or `{which}_uid` — destination-less traces \
                 are cross-repo only and out of scope in v1"
            );
        }
    }

    let repo = mgr.resolve(args.repo.as_deref())?;
    let from = match resolve_endpoint(
        &repo.handle,
        "from",
        args.from.as_deref(),
        args.from_uid.as_deref(),
        args.from_file.as_deref(),
    )
    .await?
    {
        Ok(s) => s,
        Err(payload) => return Ok(payload),
    };
    let to = match resolve_endpoint(
        &repo.handle,
        "to",
        args.to.as_deref(),
        args.to_uid.as_deref(),
        args.to_file.as_deref(),
    )
    .await?
    {
        Ok(s) => s,
        Err(payload) => return Ok(payload),
    };

    // BFS por níveis
    let mut nodes: HashMap<String, NodeInfo> = HashMap::new();
    nodes.insert(
        from.uid.clone(),
        NodeInfo {
            symbol: from.clone(),
            depth: 0,
            via: None,
            order: 0,
        },
    );
    let mut frontier = vec![from.uid.clone()];
    let mut truncated = false;
    let mut order = 1usize;

    'bfs: for depth in 1..=max_depth {
        if frontier.is_empty() {
            break;
        }
        frontier.sort();
        let mut next: Vec<String> = Vec::new();
        for chunk in frontier.chunks(CHUNK) {
            let id_list = chunk
                .iter()
                .map(|u| format!("'{}'", cypher_str_escape(u)))
                .collect::<Vec<_>>()
                .join(", ");
            // uma query POR TIPO com pattern inline (workaround do bug de
            // `r.type IN` do engine — ver a nota na constante acima)
            let mut rows_all: Vec<Vec<serde_json::Value>> = Vec::new();
            for t in TRAVERSAL_TYPES {
                let cy = format!(
                    "MATCH (a)-[r:CodeRelation {{type: '{t}'}}]->(b) \
                     WHERE a.id IN [{id_list}] \
                     RETURN a.id, r.type, r.confidence, b.id, b.name, b.filePath, \
                     b.startLine, b.endLine"
                );
                let rows = run_query(Arc::clone(&repo.handle), cy).await?;
                rows_all.extend(rows.rows);
            }
            // ordem determinística de descoberta: (b.id) asc no lote UNIDO
            // (a ordem não pode depender da ordem dos tipos)
            let mut batch: Vec<&Vec<serde_json::Value>> = rows_all.iter().collect();
            batch.sort_by_key(|row| row[3].as_str().unwrap_or("").to_string());
            for row in batch {
                let b_uid = row[3].as_str().unwrap_or("").to_string();
                if nodes.contains_key(&b_uid) {
                    continue; // menor profundidade já venceu
                }
                if nodes.len() >= TRACE_VISIT_CAP {
                    truncated = true;
                    break 'bfs;
                }
                let symbol = SymbolRow {
                    uid: b_uid.clone(),
                    name: row[4].as_str().unwrap_or("").to_string(),
                    kind: b_uid.split(':').next().unwrap_or("").to_string(),
                    file_path: row[5].as_str().unwrap_or("").to_string(),
                    start_line: row[6].as_u64().unwrap_or(0),
                    end_line: row[7].as_u64().unwrap_or(0),
                };
                nodes.insert(
                    b_uid.clone(),
                    NodeInfo {
                        symbol,
                        depth,
                        via: Some((
                            row[0].as_str().unwrap_or("").to_string(),
                            row[1].as_str().unwrap_or("").to_string(),
                            row[2].as_f64().unwrap_or(0.0),
                        )),
                        order,
                    },
                );
                order += 1;
                if b_uid == to.uid {
                    break 'bfs; // BFS: primeiro alcance = caminho mínimo
                }
                next.push(b_uid);
            }
        }
        frontier = next;
    }

    if let Some(_hit) = nodes.get(&to.uid) {
        // reconstrói o caminho do destino até a raiz
        let mut path: Vec<&NodeInfo> = Vec::new();
        let mut cursor = &to.uid;
        loop {
            let info = &nodes[cursor];
            path.push(info);
            match &info.via {
                Some((parent, _, _)) => cursor = parent,
                None => break,
            }
        }
        path.reverse();
        let hops: Vec<serde_json::Value> = path
            .iter()
            .map(|n| {
                let mut h = n.symbol.to_json();
                h["line"] = json!(n.symbol.start_line);
                h
            })
            .collect();
        let edges: Vec<serde_json::Value> = path
            .iter()
            .filter_map(|n| n.via.as_ref())
            .map(|(_, ty, conf)| json!({"type": ty, "confidence": conf}))
            .collect();
        Ok(json!({ "found": true, "hops": hops, "edges": edges }))
    } else {
        // nó mais profundo alcançado; empate → primeiro descoberto (ordem BFS)
        let furthest = nodes
            .values()
            .max_by(|a, b| a.depth.cmp(&b.depth).then(b.order.cmp(&a.order)))
            .expect("raiz sempre presente");
        let mut f = furthest.symbol.to_json();
        f["depth"] = json!(furthest.depth);
        Ok(json!({ "found": false, "furthest": f, "truncated": truncated }))
    }
}
