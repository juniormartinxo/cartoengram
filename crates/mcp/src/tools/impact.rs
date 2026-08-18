//! `impact`: blast radius de um símbolo — BFS por níveis sobre CodeRelation
//! (spec §5), modo callgraph apenas (sem PDG). SP6: `affected_processes`
//! (processos com algum step no byDepth, com o menor `atDepth`); só
//! `affected_modules` permanece fora de escopo e omitido.

use super::resolve::{Resolved, SymbolRow, resolve_symbol, unresolved_payload};
use crate::repos::{RepoManager, run_query};
use cartoengram_store::{ReadHandle, cypher_str_escape};
use rmcp::schemars;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub const IMPACT_DEFAULT_MAX_DEPTH: u32 = 3;
pub const IMPACT_MAX_DEPTH: u32 = 32;
pub const IMPACT_DEFAULT_LIMIT: u32 = 100;
pub const IMPACT_MAX_LIMIT: u32 = 10_000;
const CHUNK: usize = 100;

/// Tipos aceitos em `relationTypes` (spec §5).
pub const VALID_RELATION_TYPES: &[&str] = &[
    "CALLS",
    "IMPORTS",
    "EXTENDS",
    "IMPLEMENTS",
    "HAS_METHOD",
    "HAS_PROPERTY",
    "ACCESSES",
    "METHOD_OVERRIDES",
    "METHOD_IMPLEMENTS",
];
const DEFAULT_RELATION_TYPES: &[&str] = &["CALLS", "IMPORTS", "EXTENDS", "IMPLEMENTS"];

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct ImpactArgs {
    /// Name of the function, class or symbol to analyze.
    #[serde(default)]
    pub target: Option<String>,
    /// Direct symbol UID from prior tool results (zero-ambiguity lookup).
    #[serde(default)]
    pub target_uid: Option<String>,
    /// 'upstream' (what depends on this) or 'downstream' (what this depends on).
    pub direction: String,
    /// File path suffix to disambiguate common names. Ignored when it
    /// matches no file, so a wrong hint never hides an existing symbol.
    #[serde(default)]
    pub file_path: Option<String>,
    /// Kind filter to disambiguate (e.g. 'Function', 'Class', 'Method').
    #[serde(default)]
    pub kind: Option<String>,
    /// Max traversal depth (default 3, 1..=32).
    #[serde(default, rename = "maxDepth")]
    pub max_depth: Option<u32>,
    /// Edge-type filter: CALLS, IMPORTS, EXTENDS, IMPLEMENTS, HAS_METHOD,
    /// HAS_PROPERTY, ACCESSES, METHOD_OVERRIDES, METHOD_IMPLEMENTS
    /// (default: CALLS, IMPORTS, EXTENDS, IMPLEMENTS).
    #[serde(default, rename = "relationTypes")]
    pub relation_types: Option<Vec<String>>,
    /// Minimum edge confidence 0–1 (default 0; clamped server-side).
    #[serde(default, rename = "minConfidence")]
    pub min_confidence: Option<f64>,
    /// Max symbols returned in byDepth PER depth level (default 100).
    #[serde(default)]
    pub limit: Option<u32>,
    /// Symbols to skip per depth level before applying limit (default 0).
    #[serde(default)]
    pub offset: Option<u32>,
    /// When true, omit byDepth — use byDepthCounts for totals per depth.
    #[serde(default, rename = "summaryOnly")]
    pub summary_only: Option<bool>,
    /// Indexed repository name or path. Omit if only one repo is indexed.
    #[serde(default)]
    pub repo: Option<String>,
}

fn risk(direct_count: usize) -> &'static str {
    match direct_count {
        0..=3 => "LOW",
        4..=9 => "MEDIUM",
        _ => "HIGH",
    }
}

fn id_list(chunk: &[String]) -> String {
    chunk
        .iter()
        .map(|u| format!("'{}'", cypher_str_escape(u)))
        .collect::<Vec<_>>()
        .join(", ")
}

// NOTA (hotfix 2026-07-11): NUNCA usar `r.type IN [...]` em WHERE sobre o
// scan multi-pair de CodeRelation — bug do engine lbug 0.18 corrompe os
// bindings do nó não-ancorado quando o predicado IN é sobre propriedade da
// rel (comprovado no índice real do GitNexus: todos os callers de
// checkStaleness voltavam com o MESMO a.id; não reproduz em fixtures
// pequenas — dependente de dados/escala). A forma segura, validada no
// índice real, é o pattern INLINE `{type: '<t>'}` — uma query por tipo.

struct Reached {
    symbol: SymbolRow,
    via_type: String,
    via_confidence: f64,
}

/// Um nível de BFS: expande `frontier` na direção pedida, devolvendo os nós
/// recém-alcançados (dedup global via `visited` — menor profundidade vence).
async fn expand_level(
    handle: &Arc<ReadHandle>,
    frontier: &[String],
    upstream: bool,
    types: &[String],
    min_confidence: f64,
    visited: &mut HashSet<String>,
) -> anyhow::Result<Vec<Reached>> {
    let conf_filter = if min_confidence > 0.0 {
        format!(" AND r.confidence >= {min_confidence}")
    } else {
        String::new()
    };
    let mut level: Vec<Reached> = Vec::new();
    for chunk in frontier.chunks(CHUNK) {
        let ids = id_list(chunk);
        // upstream: quem aponta para a fronteira; downstream: para onde ela aponta
        let (anchor, other) = if upstream { ("b", "a") } else { ("a", "b") };
        // uma query POR TIPO com pattern inline (ver NOTA acima — workaround
        // do bug de `r.type IN` do engine); rows unidos antes do dedup
        let mut rows_all: Vec<Vec<serde_json::Value>> = Vec::new();
        for t in types {
            let cy = format!(
                "MATCH (a)-[r:CodeRelation {{type: '{}'}}]->(b) \
                 WHERE {anchor}.id IN [{ids}]{conf_filter} \
                 RETURN {other}.id, {other}.name, {other}.filePath, {other}.startLine, \
                 {other}.endLine, r.type, r.confidence",
                cypher_str_escape(t)
            );
            let rows = run_query(Arc::clone(handle), cy).await?;
            rows_all.extend(rows.rows);
        }
        // determinismo: a ordem de descoberta não pode depender da ordem dos
        // tipos — ordena o lote unido por uid antes do dedup
        rows_all.sort_by(|a, b| a[0].as_str().unwrap_or("").cmp(b[0].as_str().unwrap_or("")));
        for row in &rows_all {
            let uid = row[0].as_str().unwrap_or("").to_string();
            if !visited.insert(uid.clone()) {
                continue;
            }
            level.push(Reached {
                symbol: SymbolRow {
                    uid: uid.clone(),
                    name: row[1].as_str().unwrap_or("").to_string(),
                    kind: uid.split(':').next().unwrap_or("").to_string(),
                    file_path: row[2].as_str().unwrap_or("").to_string(),
                    start_line: row[3].as_u64().unwrap_or(0),
                    end_line: row[4].as_u64().unwrap_or(0),
                },
                via_type: row[5].as_str().unwrap_or("").to_string(),
                via_confidence: row[6].as_f64().unwrap_or(0.0),
            });
        }
    }
    level.sort_by(|a, b| {
        a.symbol
            .name
            .cmp(&b.symbol.name)
            .then_with(|| a.symbol.file_path.cmp(&b.symbol.file_path))
            .then_with(|| a.symbol.uid.cmp(&b.symbol.uid))
    });
    Ok(level)
}

pub async fn run(mgr: &RepoManager, args: ImpactArgs) -> anyhow::Result<serde_json::Value> {
    let upstream = match args.direction.as_str() {
        "upstream" => true,
        "downstream" => false,
        other => anyhow::bail!("direction must be 'upstream' or 'downstream', got '{other}'"),
    };
    let max_depth = super::require_range(
        "maxDepth",
        args.max_depth.unwrap_or(IMPACT_DEFAULT_MAX_DEPTH),
        1,
        IMPACT_MAX_DEPTH,
    )?;
    let limit = super::require_range(
        "limit",
        args.limit.unwrap_or(IMPACT_DEFAULT_LIMIT),
        1,
        IMPACT_MAX_LIMIT,
    )? as usize;
    let offset = args.offset.unwrap_or(0) as usize;
    let min_confidence = args.min_confidence.unwrap_or(0.0).clamp(0.0, 1.0);
    let summary_only = args.summary_only.unwrap_or(false);

    let types: Vec<String> = match &args.relation_types {
        None => DEFAULT_RELATION_TYPES
            .iter()
            .map(|s| s.to_string())
            .collect(),
        Some(list) if list.is_empty() => {
            anyhow::bail!("relationTypes must not be empty — valid: {VALID_RELATION_TYPES:?}")
        }
        Some(list) => {
            for t in list {
                if !VALID_RELATION_TYPES.contains(&t.as_str()) {
                    anyhow::bail!(
                        "unknown relation type '{t}' — valid: {}",
                        VALID_RELATION_TYPES.join(", ")
                    );
                }
            }
            list.clone()
        }
    };
    let repo = mgr.resolve(args.repo.as_deref())?;
    let resolved = resolve_symbol(
        &repo.handle,
        args.target.as_deref(),
        args.target_uid.as_deref(),
        args.file_path.as_deref(),
        args.kind.as_deref(),
    )
    .await?;
    if let Some(payload) = unresolved_payload(&resolved) {
        return Ok(payload);
    }
    let Resolved::One(target) = resolved else {
        unreachable!()
    };

    let mut visited: HashSet<String> = HashSet::from([target.uid.clone()]);
    let mut frontier: Vec<String> = vec![target.uid.clone()];
    let mut by_depth: Vec<Vec<Reached>> = Vec::new(); // índice 0 = depth 1

    for _depth in 1..=max_depth {
        if frontier.is_empty() {
            break;
        }
        frontier.sort();
        let level = expand_level(
            &repo.handle,
            &frontier,
            upstream,
            &types,
            min_confidence,
            &mut visited,
        )
        .await?;
        if level.is_empty() {
            break;
        }
        frontier = level.iter().map(|r| r.symbol.uid.clone()).collect();
        by_depth.push(level);
    }

    let direct_count = by_depth.first().map(|l| l.len()).unwrap_or(0);
    let total_count: usize = by_depth.iter().map(|l| l.len()).sum();
    let max_depth_reached = by_depth.len();

    let by_depth_counts: serde_json::Value = by_depth
        .iter()
        .enumerate()
        .map(|(i, l)| ((i + 1).to_string(), json!(l.len())))
        .collect::<serde_json::Map<_, _>>()
        .into();

    // SP6: processos com algum step entre os símbolos alcançados — atDepth é
    // a MENOR profundidade em que o processo foi tocado
    let pmap = mgr.process_map(&repo).await?;
    let mut at_depth: HashMap<usize, usize> = HashMap::new();
    for (i, level) in by_depth.iter().enumerate() {
        for r in level {
            for (proc_idx, _step) in pmap.steps_of(&r.symbol.uid) {
                at_depth.entry(*proc_idx).or_insert(i + 1);
            }
        }
    }
    let mut affected: Vec<(usize, usize)> = at_depth.into_iter().collect();
    affected.sort_by(|a, b| {
        a.1.cmp(&b.1)
            .then_with(|| pmap.processes[a.0].id.cmp(&pmap.processes[b.0].id))
    });
    let affected_processes: Vec<serde_json::Value> = affected
        .into_iter()
        .map(|(idx, depth)| {
            let p = &pmap.processes[idx];
            json!({
                "id": p.id,
                "label": p.label,
                "processType": p.process_type,
                "atDepth": depth,
            })
        })
        .collect();

    let mut out = json!({
        "target": target.to_json(),
        "risk": risk(direct_count),
        "summary": {
            "directCount": direct_count,
            "totalCount": total_count,
            "maxDepthReached": max_depth_reached,
        },
        "byDepthCounts": by_depth_counts,
        "affected_processes": affected_processes,
    });

    if !summary_only {
        let paged: serde_json::Value = by_depth
            .iter()
            .enumerate()
            .map(|(i, level)| {
                let page: Vec<serde_json::Value> = level
                    .iter()
                    .skip(offset)
                    .take(limit)
                    .map(|r| {
                        let mut s = r.symbol.to_json();
                        s["line"] = json!(r.symbol.start_line);
                        s["via"] = json!({"type": r.via_type, "confidence": r.via_confidence});
                        s
                    })
                    .collect();
                ((i + 1).to_string(), json!(page))
            })
            .collect::<serde_json::Map<_, _>>()
            .into();
        out["byDepth"] = paged;
    }

    Ok(out)
}

/// Callers diretos (d1 upstream, só CALLS) de um LOTE de símbolos — consumido
/// pelo `detect_changes`. Chave = uid do símbolo alvo.
pub(crate) async fn direct_callers(
    handle: &Arc<ReadHandle>,
    uids: &[String],
) -> anyhow::Result<HashMap<String, Vec<(SymbolRow, f64)>>> {
    let mut out: HashMap<String, Vec<(SymbolRow, f64)>> = HashMap::new();
    for chunk in uids.chunks(CHUNK) {
        let ids = id_list(chunk);
        let cy = format!(
            "MATCH (a)-[r:CodeRelation]->(b) \
             WHERE b.id IN [{ids}] AND r.type = 'CALLS' \
             RETURN b.id, a.id, a.name, a.filePath, a.startLine, a.endLine, r.confidence"
        );
        let rows = run_query(Arc::clone(handle), cy).await?;
        for row in &rows.rows {
            let target_uid = row[0].as_str().unwrap_or("").to_string();
            let caller_uid = row[1].as_str().unwrap_or("").to_string();
            out.entry(target_uid).or_default().push((
                SymbolRow {
                    uid: caller_uid.clone(),
                    name: row[2].as_str().unwrap_or("").to_string(),
                    kind: caller_uid.split(':').next().unwrap_or("").to_string(),
                    file_path: row[3].as_str().unwrap_or("").to_string(),
                    start_line: row[4].as_u64().unwrap_or(0),
                    end_line: row[5].as_u64().unwrap_or(0),
                },
                row[6].as_f64().unwrap_or(0.0),
            ));
        }
    }
    for callers in out.values_mut() {
        callers.sort_by(|a, b| {
            a.0.name
                .cmp(&b.0.name)
                .then_with(|| a.0.file_path.cmp(&b.0.file_path))
                .then_with(|| a.0.uid.cmp(&b.0.uid))
        });
    }
    Ok(out)
}
