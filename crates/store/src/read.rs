//! Superfície de LEITURA do índice (SP4): abertura read-only + queries Cypher
//! materializadas em valores JSON.
//!
//! O servidor MCP é o consumidor; o design single-writer do SP2 é preservado —
//! `read_only(true)` faz o engine rejeitar qualquer escrita, então as tool
//! annotations read-only do MCP são garantia real, não promessa. Cache de
//! conexões e reopen-on-swap são papel do consumidor (`cartoengram-mcp`), não
//! deste handle.

use anyhow::{Context, Result};
use std::path::Path;
use std::sync::Arc;

use crate::lbug_store::{BUFFER_POOL_SIZE_BYTES, MAX_NUM_THREADS};

/// Handle read-only de um índice `.cartoengram/`. `Database` do lbug é
/// `Send + Sync` (unsafe impl no crate), então o handle pode ser compartilhado
/// entre threads (`Arc`) com uma `Connection` criada por chamada — sem struct
/// auto-referencial.
pub struct ReadHandle {
    db: Arc<lbug::Database>,
}

const fn _assert_send_sync<T: Send + Sync>() {}
const _: () = _assert_send_sync::<ReadHandle>();

impl std::fmt::Debug for ReadHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // `lbug::Database` não implementa Debug — struct opaca.
        f.debug_struct("ReadHandle").finish_non_exhaustive()
    }
}

/// Resultado materializado de uma query: colunas nomeadas + linhas de valores
/// JSON (o `QueryResult` do lbug empresta a conexão; aqui tudo é owned).
#[derive(Debug)]
pub struct QueryRows {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<serde_json::Value>>,
}

impl ReadHandle {
    /// Abre `<index_dir>/lbug` em modo somente-leitura com a MESMA calibração
    /// de buffer pool/threads do persist (constantes travadas pelo tripwire
    /// `buffer_pool_constants_tripwire`).
    pub fn open(index_dir: &Path) -> Result<ReadHandle> {
        let db_path = index_dir.join("lbug");
        if !db_path.exists() {
            anyhow::bail!(
                "índice ausente em '{}' — rode `cartoengram analyze` no repositório",
                index_dir.display()
            );
        }
        let db = lbug::Database::new(
            &db_path,
            lbug::SystemConfig::default()
                .read_only(true)
                .buffer_pool_size(BUFFER_POOL_SIZE_BYTES)
                .max_num_threads(MAX_NUM_THREADS),
        )
        .with_context(|| format!("abrindo índice lbug em '{}'", db_path.display()))?;
        Ok(ReadHandle { db: Arc::new(db) })
    }

    /// Executa `cypher` e materializa o resultado. Erros do engine (sintaxe,
    /// escrita em modo read-only, …) são propagados com a mensagem original.
    pub fn query(&self, cypher: &str) -> Result<QueryRows> {
        let conn = lbug::Connection::new(&self.db).context("abrindo conexão lbug (leitura)")?;
        let result = conn
            .query(cypher)
            .with_context(|| format!("executando query: {cypher}"))?;
        let columns = result.get_column_names();
        let mut rows = Vec::new();
        for row in result {
            rows.push(row.into_iter().map(value_to_json).collect());
        }
        Ok(QueryRows { columns, rows })
    }
}

/// Linha da tabela `CodeEmbedding` (SP5): um chunk embedado de um nó.
/// Escrita pelo persist (CLI monta via pipeline de embeddings), lida em lote
/// por `read_embeddings` (preservação incremental + matriz de busca).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EmbeddingRow {
    pub id: String,
    pub node_id: String,
    pub chunk_index: u32,
    pub start_line: u64,
    pub end_line: u64,
    pub vector: Vec<f32>,
    pub content_hash: String,
}

/// Carrega a tabela `CodeEmbedding` inteira (vazia se nunca embedado).
pub fn read_embeddings(handle: &ReadHandle) -> Result<Vec<EmbeddingRow>> {
    let rows = handle.query(
        "MATCH (e:CodeEmbedding) RETURN e.id, e.nodeId, e.chunkIndex, \
         e.startLine, e.endLine, e.embedding, e.contentHash",
    )?;
    let mut out = Vec::with_capacity(rows.rows.len());
    for row in &rows.rows {
        let vector = row[5]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|v| v.as_f64().unwrap_or(0.0) as f32)
                    .collect::<Vec<f32>>()
            })
            .unwrap_or_default();
        out.push(EmbeddingRow {
            id: row[0].as_str().unwrap_or("").to_string(),
            node_id: row[1].as_str().unwrap_or("").to_string(),
            chunk_index: row[2].as_u64().unwrap_or(0) as u32,
            start_line: row[3].as_u64().unwrap_or(0),
            end_line: row[4].as_u64().unwrap_or(0),
            vector,
            content_hash: row[6].as_str().unwrap_or("").to_string(),
        });
    }
    Ok(out)
}

/// Escapa um literal para interpolação dentro de `'...'` em Cypher do lbug:
/// backslash-style (`\` → `\\`, `'` → `\'`) — a duplicação SQL (`''`) NÃO é
/// aceita pelo parser do engine (comprovado empiricamente no SP2, ver
/// `escape_cypher_path`). TODA interpolação de entrada do agente nas tools do
/// MCP passa por aqui (Global Constraint do plano SP4).
pub fn cypher_str_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\'', "\\'")
}

/// `Value` do lbug → JSON. Tipos exóticos (datas, nós, UUID, decimal, …) caem
/// no fallback via `Display` como string — o grafo do cartoengram só usa
/// STRING/INT64/INT32/DOUBLE/BOOLEAN/STRING[], então o fallback é defensivo.
fn value_to_json(v: lbug::Value) -> serde_json::Value {
    use lbug::Value as V;
    use serde_json::Value as J;
    match v {
        V::Null(_) => J::Null,
        V::Bool(b) => J::Bool(b),
        V::Int64(n) => n.into(),
        V::Int32(n) => n.into(),
        V::Int16(n) => n.into(),
        V::Int8(n) => n.into(),
        V::UInt64(n) => n.into(),
        V::UInt32(n) => n.into(),
        V::UInt16(n) => n.into(),
        V::UInt8(n) => n.into(),
        V::Int128(n) => i64::try_from(n)
            .map(J::from)
            .unwrap_or_else(|_| J::String(n.to_string())),
        V::Double(f) => serde_json::Number::from_f64(f)
            .map(J::Number)
            .unwrap_or(J::Null),
        V::Float(f) => serde_json::Number::from_f64(f64::from(f))
            .map(J::Number)
            .unwrap_or(J::Null),
        V::String(s) => J::String(s),
        V::Json(j) => j,
        V::List(_, items) | V::Array(_, items) => {
            J::Array(items.into_iter().map(value_to_json).collect())
        }
        V::Struct(fields) => J::Object(
            fields
                .into_iter()
                .map(|(k, v)| (k, value_to_json(v)))
                .collect(),
        ),
        V::Map(_, entries) => J::Object(
            entries
                .into_iter()
                .map(|(k, v)| (k.to_string(), value_to_json(v)))
                .collect(),
        ),
        other => J::String(other.to_string()),
    }
}
