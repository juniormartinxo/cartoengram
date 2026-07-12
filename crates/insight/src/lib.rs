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
pub use processes::{
    EntryKind, EntryPointRow, ProcessRow, ProcessesResult, REASON_ROUTE_ENTRY, REASON_TOOL_ENTRY,
    StepRow, SurfaceEntry, SurfaceInputs, detect_processes, link_entry_points,
};
pub use structures::LEIDEN_SEED;

/// Resultado completo da fase de insight (communities + processes +
/// ENTRY_POINT_OF do SP7) — o CLI orquestra `detect()` pós-resolução e
/// alimenta o persist (Task 5 SP6 / T5-T6 SP7).
pub struct InsightResult {
    pub communities: CommunitiesResult,
    pub processes: ProcessesResult,
    /// Arestas ENTRY_POINT_OF (Route/Tool → Process, two-tier — SP7 T5).
    pub entry_points: Vec<EntryPointRow>,
}

/// Communities primeiro (o processType dos processes depende delas);
/// `surface` liga Route/Tool aos processes (vazio ⇒ nenhum ENTRY_POINT_OF).
pub fn detect(
    graph: &cartoengram_graph::KnowledgeGraph,
    surface: &SurfaceInputs,
) -> InsightResult {
    let communities = detect_communities(graph);
    let processes = detect_processes(graph, &communities.memberships);
    let entry_points = link_entry_points(graph, &processes, surface);
    InsightResult {
        communities,
        processes,
        entry_points,
    }
}
