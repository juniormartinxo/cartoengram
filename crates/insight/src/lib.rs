//! Communities (Leiden) e processes (execution flows) — SP6/M5.
//!
//! Porte fiel do Leiden vendorizado do oráculo (mesmo RNG/seed/parâmetros —
//! validado por teste de equivalência contra o JS real via node) + detecção
//! de processes (entry-point scoring + BFS + dedup, espelho do
//! process-processor do GitNexus).

pub(crate) mod louvain_index;
pub(crate) mod structures;
// mod leiden;       // Task 2
// mod communities;  // Task 3
// mod processes;    // Task 4

pub use structures::LEIDEN_SEED;
