//! Persistência do grafo de conhecimento: trait GraphStore + backend LadybugDB.

mod csv; // Task 3
mod insight; // SP6
mod lbug_store; // Task 5
mod meta; // Task 4
mod read; // SP4 Task 2
mod registry; // Task 4
mod schema; // Task 2
mod surface; // SP7

pub use csv::{CsvOutput, slice_lines, write_all_csvs};
pub use insight::{CommunityNodeRow, InsightRows, ProcessNodeRow};
pub use lbug_store::{
    BUFFER_POOL_SIZE_BYTES, GraphStore, LbugStore, MAX_NUM_THREADS, PersistContext, PersistStats,
    persist,
};
pub use meta::{IndexMeta, IndexStats, git_head, write_meta};
pub use read::{EmbeddingRow, QueryRows, ReadHandle, cypher_str_escape, read_embeddings};
pub use registry::{RegistryEntry, list_repos, registry_dir, upsert_repo};
pub use schema::{NODE_TABLE_DDL, REL_TABLE_DDL, all_ddl, symbol_tables, table_for_label};
pub use surface::{RouteNodeRow, SurfaceEdgeRow, SurfaceRows, ToolNodeRow};
