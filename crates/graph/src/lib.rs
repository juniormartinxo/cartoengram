//! Compact in-memory knowledge graph.
//!
//! This crate is the reason cartoengram exists: GitNexus represents every
//! node/edge as a V8 heap object keyed by long id strings (~250-500 bytes per
//! edge once Map/Set index entries are counted). Here an [`Edge`] is a packed
//! 16-byte struct and every string lives exactly once in an [`Interner`].

mod graph;
mod interner;
mod schema;

pub use graph::{Edge, KnowledgeGraph, MemStats, Node, NodeId};
pub use interner::{Interner, StrId};
pub use schema::{EdgeType, NodeLabel};

/// Node flag: symbol is exported / public in its module.
pub const FLAG_EXPORTED: u16 = 1 << 0;
