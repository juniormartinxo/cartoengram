//! HybridEngine (spec §5.3/§6): carrega do índice os documentos BM25
//! (símbolos + File) e a matriz semântica, e executa a busca híbrida com RRF.
//! É a peça cacheada por repo pelos consumidores (MCP: invalidação via
//! reopen-on-swap; CLI: vida de um comando).

use crate::bm25::Bm25Index;
use crate::rrf::rrf_merge;
use crate::semantic::{SemanticMatrix, SemanticRow};
use anyhow::Result;
use cartoengram_store::{ReadHandle, read_embeddings, symbol_tables};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct SymbolMeta {
    pub name: String,
    pub kind: String,
    pub file_path: String,
    pub start_line: u64,
    pub end_line: u64,
}

#[derive(Debug, Clone)]
pub struct HybridResult {
    pub uid: String,
    pub name: String,
    pub kind: String,
    pub file_path: String,
    pub start_line: u64,
    pub end_line: u64,
    pub sources: Vec<&'static str>,
    pub score: f64,
    pub semantic_distance: Option<f64>,
}

pub struct HybridEngine {
    bm25: Bm25Index,
    matrix: SemanticMatrix,
    meta: HashMap<String, SymbolMeta>,
}

/// Fator de sobre-busca por lado antes do filtro de `kind` + RRF: garante que
/// o filtro não esvazie o top-`limit`.
const OVERSAMPLE: usize = 5;

impl HybridEngine {
    /// Carrega docs BM25 (`name + "\n" + content` de símbolos + File) e a
    /// matriz semântica (vazia se o índice nunca foi embedado).
    pub fn load(handle: &ReadHandle) -> Result<HybridEngine> {
        let mut docs: Vec<(String, String)> = Vec::new();
        let mut meta: HashMap<String, SymbolMeta> = HashMap::new();

        for table in symbol_tables() {
            let rows = handle.query(&format!(
                "MATCH (n:`{table}`) RETURN n.id, n.name, n.filePath, \
                 n.startLine, n.endLine, n.content"
            ))?;
            for row in &rows.rows {
                let uid = row[0].as_str().unwrap_or("").to_string();
                let name = row[1].as_str().unwrap_or("").to_string();
                let content = row[5].as_str().unwrap_or("");
                docs.push((uid.clone(), format!("{name}\n{content}")));
                meta.insert(
                    uid,
                    SymbolMeta {
                        name,
                        kind: table.to_string(),
                        file_path: row[2].as_str().unwrap_or("").to_string(),
                        start_line: row[3].as_u64().unwrap_or(0),
                        end_line: row[4].as_u64().unwrap_or(0),
                    },
                );
            }
        }
        // File não tem startLine/endLine no DDL
        let rows = handle.query("MATCH (n:File) RETURN n.id, n.name, n.filePath, n.content")?;
        for row in &rows.rows {
            let uid = row[0].as_str().unwrap_or("").to_string();
            let name = row[1].as_str().unwrap_or("").to_string();
            let content = row[3].as_str().unwrap_or("");
            docs.push((uid.clone(), format!("{name}\n{content}")));
            meta.insert(
                uid,
                SymbolMeta {
                    name,
                    kind: "File".to_string(),
                    file_path: row[2].as_str().unwrap_or("").to_string(),
                    start_line: 0,
                    end_line: 0,
                },
            );
        }

        let matrix = SemanticMatrix::new(
            read_embeddings(handle)?
                .into_iter()
                .map(|r| SemanticRow {
                    node_uid: r.node_id,
                    chunk_index: r.chunk_index,
                    start_line: r.start_line,
                    end_line: r.end_line,
                    vector: r.vector,
                })
                .collect(),
        );

        Ok(HybridEngine {
            bm25: Bm25Index::build(docs),
            matrix,
            meta,
        })
    }

    /// Índice tem vetores? (decide o fallback BM25-only e a nota da tool)
    pub fn has_vectors(&self) -> bool {
        !self.matrix.is_empty()
    }

    pub fn doc_count(&self) -> usize {
        self.bm25.doc_count()
    }

    /// Busca híbrida: BM25 + (se `query_vec`) semantic → filtro `kind` por
    /// lado (pré-RRF, ranks re-baseados nos filtrados) → RRF → top-`limit`.
    pub fn search(
        &self,
        query: &str,
        query_vec: Option<&[f32]>,
        limit: usize,
        kind: Option<&str>,
        max_distance: f64,
    ) -> Vec<HybridResult> {
        let keep = |uid: &str| -> bool {
            match kind {
                None => true,
                Some(k) => self
                    .meta
                    .get(uid)
                    .is_some_and(|m| m.kind.eq_ignore_ascii_case(k)),
            }
        };
        let oversample = limit.saturating_mul(OVERSAMPLE).max(50);

        let mut bm25_hits = self.bm25.search(query, oversample);
        bm25_hits.retain(|(uid, _)| keep(uid));
        bm25_hits.truncate(limit.max(10));

        let mut semantic_hits: Vec<(String, f64)> = match query_vec {
            Some(qv) if !self.matrix.is_empty() => self.matrix.search(qv, oversample, max_distance),
            _ => vec![],
        };
        semantic_hits.retain(|(uid, _)| keep(uid));
        semantic_hits.truncate(limit.max(10));

        rrf_merge(&bm25_hits, &semantic_hits, limit)
            .into_iter()
            .filter_map(|hit| {
                let m = self.meta.get(&hit.uid)?;
                Some(HybridResult {
                    uid: hit.uid,
                    name: m.name.clone(),
                    kind: m.kind.clone(),
                    file_path: m.file_path.clone(),
                    start_line: m.start_line,
                    end_line: m.end_line,
                    sources: hit.sources,
                    score: hit.score,
                    semantic_distance: hit.semantic_distance,
                })
            })
            .collect()
    }
}
