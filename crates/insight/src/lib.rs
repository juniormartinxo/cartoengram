//! Communities (Leiden) e processes (execution flows) — SP6/M5.
//!
//! Porte fiel do Leiden vendorizado do oráculo (mesmo RNG/seed/parâmetros —
//! validado por teste de equivalência contra o JS real via node) + detecção
//! de processes (entry-point scoring + BFS + dedup, espelho do
//! process-processor do GitNexus).

pub mod communities;
pub mod leiden;
pub(crate) mod louvain_index;
pub(crate) mod structures;
// mod processes;    // Task 4

pub use communities::{CommunitiesResult, CommunityRow, detect_communities};
pub use leiden::{LeidenOpts, LeidenResult, leiden as run_leiden};
pub use structures::LEIDEN_SEED;
