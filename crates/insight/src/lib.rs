//! Communities (Leiden) e processes (execution flows) — SP6/M5.
//!
//! Porte fiel do Leiden vendorizado do oráculo (mesmo RNG/seed/parâmetros —
//! validado por teste de equivalência contra o JS real via node) + detecção
//! de processes (entry-point scoring + BFS + dedup, espelho do
//! process-processor do GitNexus).

pub mod communities;
pub mod entry_scoring;
pub mod leiden;
pub(crate) mod louvain_index;
pub mod processes;
pub(crate) mod structures;

pub use communities::{
    ClusteringGraph, CommunitiesResult, CommunityRow, clustering_graph, detect_communities,
};
pub use leiden::{LeidenOpts, LeidenResult, leiden as run_leiden};
pub use processes::{ProcessRow, ProcessesResult, StepRow, detect_processes};
pub use structures::LEIDEN_SEED;

/// Resultado completo da fase de insight (communities + processes) — o CLI
/// orquestra `detect()` pós-resolução e alimenta o persist (Task 5).
pub struct InsightResult {
    pub communities: CommunitiesResult,
    pub processes: ProcessesResult,
}

/// Communities primeiro (o processType dos processes depende delas).
pub fn detect(graph: &cartoengram_graph::KnowledgeGraph) -> InsightResult {
    let communities = detect_communities(graph);
    let processes = detect_processes(graph, &communities.memberships);
    InsightResult {
        communities,
        processes,
    }
}
