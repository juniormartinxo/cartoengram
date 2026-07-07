//! Grafo de conhecimento compacto.
//!
//! Cada [`Edge`] é uma struct de 16 bytes e cada string vive exatamente uma
//! vez no [`Interner`] — vs ~250–500 bytes/aresta em objetos V8 no GitNexus.

mod interner;
mod schema;   // Task 2
// mod graph;    // Task 3
// mod jsonl;    // Task 4

pub use interner::{Interner, StrId};
pub use schema::{EdgeType, NodeLabel};
