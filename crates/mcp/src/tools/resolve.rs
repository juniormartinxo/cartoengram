//! Resolução de símbolo compartilhada (context/impact/trace/detect_changes):
//! uid (lookup direto pela tabela do prefixo) ou name exato (+ hints de
//! file_path/kind). Ambiguidade devolve candidatos ranqueados por grau de
//! entrada — nunca escolha silenciosa (spec §5).
//!
//! `file_path` é HINT de desambiguação, não filtro duro: quando não casa
//! arquivo nenhum, a busca é refeita sem ele. Com nome único a resposta é a
//! mesma que seria dada sem hint — não há entre o que escolher, logo não há
//! escolha silenciosa. Com nome ambíguo voltam os candidatos, com nota
//! dizendo que o hint foi ignorado (mandar tentar `file_path` de novo seria
//! mandar repetir o que acabou de falhar).

use crate::repos::run_query;
use cartoengram_store::{ReadHandle, cypher_str_escape, symbol_tables};
use serde_json::json;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct SymbolRow {
    pub uid: String,
    pub name: String,
    pub kind: String,
    pub file_path: String,
    pub start_line: u64,
    pub end_line: u64,
}

impl SymbolRow {
    pub fn to_json(&self) -> serde_json::Value {
        json!({
            "uid": self.uid,
            "name": self.name,
            "kind": self.kind,
            "filePath": self.file_path,
            "startLine": self.start_line,
            "endLine": self.end_line,
        })
    }

    fn from_row(kind: &str, row: &[serde_json::Value]) -> SymbolRow {
        SymbolRow {
            uid: row[0].as_str().unwrap_or("").to_string(),
            name: row[1].as_str().unwrap_or("").to_string(),
            kind: kind.to_string(),
            file_path: row[2].as_str().unwrap_or("").to_string(),
            start_line: row[3].as_u64().unwrap_or(0),
            end_line: row[4].as_u64().unwrap_or(0),
        }
    }
}

#[derive(Debug)]
pub struct Candidate {
    pub symbol: SymbolRow,
    /// Grau de entrada (nº de arestas incoming) — proxy de relevância.
    pub score: u64,
}

#[derive(Debug)]
pub enum Resolved {
    One(SymbolRow),
    Candidates {
        cands: Vec<Candidate>,
        /// `file_path` foi passado, não casou nada, e a busca foi refeita sem
        /// ele — reapresentá-lo não vai desambiguar.
        hint_relaxed: bool,
    },
    NotFound {
        suggestions: Vec<SymbolRow>,
    },
}

/// Tabela do prefixo do uid (`Function:a.py:top@1` → `Function`), validada
/// contra as tabelas de símbolo do schema.
fn table_of_uid(uid: &str) -> anyhow::Result<&'static str> {
    let prefix = uid.split(':').next().unwrap_or("");
    symbol_tables()
        .into_iter()
        .find(|t| *t == prefix)
        .ok_or_else(|| {
            anyhow::anyhow!(
                "uid '{uid}' não tem prefixo de tabela de símbolo válido \
                 (esperado ex.: 'Function:<path>:<name>@<line>')"
            )
        })
}

const SYMBOL_COLS: &str = "n.id, n.name, n.filePath, n.startLine, n.endLine";

/// Filtra tabelas por `kind` (case-insensitive); erro lista os kinds válidos.
fn tables_for_kind(kind: Option<&str>) -> anyhow::Result<Vec<&'static str>> {
    match kind {
        None => Ok(symbol_tables()),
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
            Ok(t)
        }
    }
}

/// Símbolos de `tables` com `name` exato, restritos pelo fragmento de WHERE
/// já montado em `file_filter` (string vazia = sem restrição de arquivo).
async fn by_exact_name(
    handle: &Arc<ReadHandle>,
    tables: &[&'static str],
    name_esc: &str,
    file_filter: &str,
) -> anyhow::Result<Vec<SymbolRow>> {
    let mut found = Vec::new();
    for table in tables {
        let cy = format!(
            "MATCH (n:`{table}`) WHERE n.name = '{name_esc}'{file_filter} \
             RETURN {SYMBOL_COLS}"
        );
        let rows = run_query(Arc::clone(handle), cy).await?;
        for row in &rows.rows {
            found.push(SymbolRow::from_row(table, row));
        }
    }
    Ok(found)
}

pub async fn resolve_symbol(
    handle: &Arc<ReadHandle>,
    name: Option<&str>,
    uid: Option<&str>,
    file_path: Option<&str>,
    kind: Option<&str>,
) -> anyhow::Result<Resolved> {
    if let Some(uid) = uid {
        let table = table_of_uid(uid)?;
        let cy = format!(
            "MATCH (n:`{table}` {{id: '{}'}}) RETURN {SYMBOL_COLS}",
            cypher_str_escape(uid)
        );
        let rows = run_query(Arc::clone(handle), cy).await?;
        return Ok(match rows.rows.first() {
            Some(row) => Resolved::One(SymbolRow::from_row(table, row)),
            None => Resolved::NotFound {
                suggestions: vec![],
            },
        });
    }

    let Some(name) = name else {
        anyhow::bail!("pass `name` (symbol name) or `uid` (from prior tool results)");
    };
    let name = name.trim();
    if name.is_empty() {
        anyhow::bail!("`name` must be a non-empty string");
    }

    let tables = tables_for_kind(kind)?;
    let name_esc = cypher_str_escape(name);
    let file_filter = file_path
        .map(|f| format!(" AND n.filePath ENDS WITH '{}'", cypher_str_escape(f)))
        .unwrap_or_default();

    let mut found = by_exact_name(handle, &tables, &name_esc, &file_filter).await?;
    // Hint que não casa arquivo nenhum não pode apagar um símbolo que existe:
    // refaz sem ele e deixa o `match` abaixo decidir entre One e Candidates.
    let hint_relaxed = found.is_empty() && !file_filter.is_empty();
    if hint_relaxed {
        found = by_exact_name(handle, &tables, &name_esc, "").await?;
    }

    match found.len() {
        0 => {
            // sugestões por substring case-insensitive (top 5, determinístico)
            let q = cypher_str_escape(&name.to_lowercase());
            let mut suggestions: Vec<SymbolRow> = Vec::new();
            for table in &tables {
                let cy = format!(
                    "MATCH (n:`{table}`) WHERE toLower(n.name) CONTAINS '{q}' \
                     RETURN {SYMBOL_COLS} LIMIT 5"
                );
                let rows = run_query(Arc::clone(handle), cy).await?;
                for row in &rows.rows {
                    suggestions.push(SymbolRow::from_row(table, row));
                }
            }
            suggestions.sort_by(|a, b| {
                a.name
                    .cmp(&b.name)
                    .then_with(|| a.file_path.cmp(&b.file_path))
                    .then_with(|| a.uid.cmp(&b.uid))
            });
            suggestions.truncate(5);
            Ok(Resolved::NotFound { suggestions })
        }
        1 => Ok(Resolved::One(found.into_iter().next().unwrap())),
        _ => {
            // ranking por grau de entrada; empate por (name, filePath, uid)
            let mut cands = Vec::with_capacity(found.len());
            for symbol in found {
                let cy = format!(
                    "MATCH (n:`{}` {{id: '{}'}})<-[:CodeRelation]-() RETURN COUNT(*)",
                    symbol.kind,
                    cypher_str_escape(&symbol.uid)
                );
                let rows = run_query(Arc::clone(handle), cy).await?;
                let score = rows
                    .rows
                    .first()
                    .and_then(|r| r.first())
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                cands.push(Candidate { symbol, score });
            }
            cands.sort_by(|a, b| {
                b.score
                    .cmp(&a.score)
                    .then_with(|| a.symbol.name.cmp(&b.symbol.name))
                    .then_with(|| a.symbol.file_path.cmp(&b.symbol.file_path))
                    .then_with(|| a.symbol.uid.cmp(&b.symbol.uid))
            });
            Ok(Resolved::Candidates {
                cands,
                hint_relaxed,
            })
        }
    }
}

/// Payload padrão para `Candidates`/`NotFound` (compartilhado pelas tools).
pub fn unresolved_payload(resolved: &Resolved) -> Option<serde_json::Value> {
    match resolved {
        Resolved::One(_) => None,
        Resolved::Candidates {
            cands,
            hint_relaxed,
        } => Some(json!({
            "candidates": cands
                .iter()
                .map(|c| json!({"symbol": c.symbol.to_json(), "score": c.score}))
                .collect::<Vec<_>>(),
            "note": if *hint_relaxed {
                "ambiguous symbol — `file_path` matched no file and was ignored; \
                 pass `uid`, or a `file_path` that is a suffix of the real path"
            } else {
                "ambiguous symbol — pass `uid`, or narrow with `file_path`/`kind`"
            },
        })),
        Resolved::NotFound { suggestions } => Some(json!({
            "found": false,
            "suggestions": suggestions.iter().map(|s| s.to_json()).collect::<Vec<_>>(),
        })),
    }
}
