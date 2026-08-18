//! `context`: visão 360° de um símbolo — referências incoming/outgoing
//! categorizadas por tipo de aresta, com counts (spec §5) + participação em
//! processes (SP6: `processes[]` com o step do símbolo em cada um).

use super::resolve::{Resolved, resolve_symbol, unresolved_payload};
use crate::repos::{RepoManager, run_query};
use cartoengram_store::cypher_str_escape;
use rmcp::schemars;
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct ContextArgs {
    /// Symbol name (e.g. "validateUser", "AuthService").
    #[serde(default)]
    pub name: Option<String>,
    /// Direct symbol UID from prior tool results (zero-ambiguity lookup).
    #[serde(default)]
    pub uid: Option<String>,
    /// File path suffix to disambiguate common names. Ignored when it
    /// matches no file, so a wrong hint never hides an existing symbol.
    #[serde(default)]
    pub file_path: Option<String>,
    /// Kind filter to disambiguate (e.g. 'Function', 'Class', 'Method').
    #[serde(default)]
    pub kind: Option<String>,
    /// Include full symbol source code (default false).
    #[serde(default)]
    pub include_content: Option<bool>,
    /// Indexed repository name or path. Omit if only one repo is indexed.
    #[serde(default)]
    pub repo: Option<String>,
}

/// Categoria de uma aresta no payload (`other` é catch-all explícito — nenhuma
/// aresta fica invisível).
fn category(edge_type: &str) -> &'static str {
    match edge_type {
        "CALLS" => "calls",
        "IMPORTS" => "imports",
        "EXTENDS" => "extends",
        "IMPLEMENTS" => "implements",
        "HAS_METHOD" => "has_method",
        "HAS_PROPERTY" => "has_property",
        "ACCESSES" => "accesses",
        "METHOD_OVERRIDES" => "method_overrides",
        "METHOD_IMPLEMENTS" => "method_implements",
        _ => "other",
    }
}

/// Agrupa as linhas (r.type, r.confidence, r.reason, m.id, m.name, m.filePath,
/// m.startLine) em categorias JSON.
fn categorize(rows: &[Vec<serde_json::Value>]) -> BTreeMap<&'static str, Vec<serde_json::Value>> {
    let mut by_cat: BTreeMap<&'static str, Vec<serde_json::Value>> = BTreeMap::new();
    for row in rows {
        let edge_type = row[0].as_str().unwrap_or("");
        let cat = category(edge_type);
        let uid = row[3].as_str().unwrap_or("");
        let kind = uid.split(':').next().unwrap_or("");
        let mut r = json!({
            "uid": uid,
            "name": row[4],
            "kind": kind,
            "filePath": row[5],
            "line": row[6],
            "confidence": row[1],
        });
        if let Some(reason) = row[2].as_str() {
            if !reason.is_empty() {
                r["reason"] = json!(reason);
            }
        }
        if cat == "other" {
            r["type"] = json!(edge_type);
        }
        by_cat.entry(cat).or_default().push(r);
    }
    by_cat
}

fn to_json_with_counts(
    by_cat: BTreeMap<&'static str, Vec<serde_json::Value>>,
) -> (serde_json::Value, serde_json::Value) {
    let counts: serde_json::Value = by_cat
        .iter()
        .map(|(k, v)| (k.to_string(), json!(v.len())))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let refs: serde_json::Value = by_cat
        .into_iter()
        .map(|(k, v)| (k.to_string(), json!(v)))
        .collect::<serde_json::Map<_, _>>()
        .into();
    (refs, counts)
}

pub async fn run(mgr: &RepoManager, args: ContextArgs) -> anyhow::Result<serde_json::Value> {
    let repo = mgr.resolve(args.repo.as_deref())?;
    let resolved = resolve_symbol(
        &repo.handle,
        args.name.as_deref(),
        args.uid.as_deref(),
        args.file_path.as_deref(),
        args.kind.as_deref(),
    )
    .await?;
    if let Some(payload) = unresolved_payload(&resolved) {
        return Ok(payload);
    }
    let Resolved::One(symbol) = resolved else {
        unreachable!("unresolved_payload cobre os outros casos");
    };

    let uid_esc = cypher_str_escape(&symbol.uid);
    let table = &symbol.kind;
    const REF_COLS: &str = "r.type, r.confidence, r.reason, m.id, m.name, m.filePath, m.startLine";

    // ORDER BY m.id, r.type, r.confidence, r.reason (hotfix SP8: bug de
    // não-determinismo do SP4 — sem ORDER BY nenhum, a ordem de chegada do
    // engine vazava pro payload). Esta chave NÃO é garantida "total" no
    // sentido de nunca empatar — cartoengram não faz dedup de CALLS por par
    // (caller, target) (ver `crates/ingest/tests/fixtures-sp3/goldens/
    // wildcard-reexport.json`, nota 2: duas call-sites distintas pro MESMO
    // alvo geram duas arestas `CodeRelation` com `m.id`/`r.type` idênticos).
    // A garantia real é outra: se duas rows empatam em TODAS as colunas
    // desta chave (m.id, r.type, r.confidence, r.reason), elas também
    // empatam nas demais colunas projetadas (m.name/m.filePath/m.startLine
    // são funções de m.id — mesmo nó, mesmos valores) e portanto produzem
    // JSON IDÊNTICO no payload — a ordem relativa entre elas deixa de
    // importar para o determinismo da saída observável, mesmo que o engine
    // não garanta uma ordem estável entre elas. `r.reason` pode ser NULL
    // (STRING sem NOT NULL no schema); confirmado empiricamente (probe
    // direto contra o lbug 0.18: `ORDER BY` sobre coluna STRING com valor
    // NULL real não erra — NULL ordena de forma consistente por último,
    // inclusive em chave composta) que isso não quebra nem produz
    // comportamento inesperado.
    //
    // Validação empírica em escala (revisão final SP8, índice real do
    // GitNexus: 13.593 nós / 61.621 arestas): num nó quente com 1.904 refs
    // incoming e 58 alvos distintos, o multiset de linhas devolvidas foi
    // IDÊNTICO com e sem este ORDER BY, com payload byte-idêntico em 3
    // execuções — ou seja, ORDER BY sobre propriedade de relação nesta forma
    // de query NÃO dispara a classe de bug do lbug 0.18 já documentada
    // (`r.type IN [...]` no WHERE corrompendo bindings e fazendo todos os
    // callers voltarem com o mesmo id).
    let outgoing = run_query(
        Arc::clone(&repo.handle),
        format!(
            "MATCH (n:`{table}` {{id: '{uid_esc}'}})-[r:CodeRelation]->(m) \
             RETURN {REF_COLS} ORDER BY m.id, r.type, r.confidence, r.reason"
        ),
    )
    .await?;
    let incoming = run_query(
        Arc::clone(&repo.handle),
        format!(
            "MATCH (n:`{table}` {{id: '{uid_esc}'}})<-[r:CodeRelation]-(m) \
             RETURN {REF_COLS} ORDER BY m.id, r.type, r.confidence, r.reason"
        ),
    )
    .await?;

    let (out_refs, out_counts) = to_json_with_counts(categorize(&outgoing.rows));
    let (in_refs, in_counts) = to_json_with_counts(categorize(&incoming.rows));

    let mut symbol_json = symbol.to_json();
    if args.include_content.unwrap_or(false) {
        let rows = run_query(
            Arc::clone(&repo.handle),
            format!("MATCH (n:`{table}` {{id: '{uid_esc}'}}) RETURN n.content"),
        )
        .await?;
        if let Some(content) = rows.rows.first().and_then(|r| r.first()) {
            symbol_json["content"] = content.clone();
        }
    }

    // SP6: participação em processes — [{id, label, processType, step}]
    let pmap = mgr.process_map(&repo).await?;
    let processes: Vec<serde_json::Value> = pmap
        .steps_of(&symbol.uid)
        .iter()
        .map(|(idx, step)| {
            let p = &pmap.processes[*idx];
            json!({
                "id": p.id,
                "label": p.label,
                "processType": p.process_type,
                "step": step,
            })
        })
        .collect();

    Ok(json!({
        "symbol": symbol_json,
        "incoming": in_refs,
        "outgoing": out_refs,
        "counts": { "incoming": in_counts, "outgoing": out_counts },
        "processes": processes,
    }))
}
