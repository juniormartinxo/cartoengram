//! Busca híbrida do cartoengram: BM25 (keyword, in-process) + busca semântica
//! (embeddings arctic-embed-xs 384D via fastembed) fundidas por RRF (K=60).
//!
//! Único crate do workspace com dependência de ONNX Runtime (via fastembed);
//! consumidores: `cartoengram-cli` (fase de embeddings do analyze + comando
//! query) e `cartoengram-mcp` (tool query).

mod bm25;
mod embedder;
mod engine;
mod pipeline;
mod rrf;
mod semantic;
mod text;
mod tokenize;

pub use bm25::Bm25Index;
pub use embedder::{EMBED_BATCH, Embedder, model_cache_dir};
pub use engine::{HybridEngine, HybridResult, SymbolMeta};
pub use pipeline::{EmbedFn, EmbedPlan, EmbedStats, generate, old_vectors_by_hash, plan};
pub use rrf::{RRF_K, RrfHit, rrf_merge};
pub use semantic::{SemanticMatrix, SemanticRow};
pub use text::{CHUNK_LINES, CHUNK_OVERLAP, Chunk, chunks_for, embedding_row_id, sha256_hex};
pub use tokenize::tokenize;
