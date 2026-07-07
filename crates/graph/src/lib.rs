//! Grafo de conhecimento compacto.
//!
//! Cada [`Edge`] é uma struct de 16 bytes e cada string vive exatamente uma
//! vez no [`Interner`] — vs ~250–500 bytes/aresta em objetos V8 no GitNexus.

mod graph;
mod interner;
mod jsonl;
mod schema;

pub use graph::{Edge, KnowledgeGraph, MemStats, Node, NodeId};
pub use interner::{Interner, StrId};
pub use jsonl::write_jsonl;
pub use schema::{EdgeType, NodeLabel};

/// Flag de nó: símbolo exportado/público no seu módulo.
pub const FLAG_EXPORTED: u16 = 1;
