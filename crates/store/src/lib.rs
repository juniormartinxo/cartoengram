//! Persistência do grafo de conhecimento: trait GraphStore + backend LadybugDB.

mod csv; // Task 3
mod lbug_store; // Task 5
mod meta; // Task 4
mod read; // SP4 Task 2
mod registry; // Task 4
mod schema; // Task 2

pub use csv::{CsvOutput, write_all_csvs};
pub use lbug_store::{
    BUFFER_POOL_SIZE_BYTES, GraphStore, LbugStore, MAX_NUM_THREADS, PersistContext, PersistStats,
    persist,
};
pub use meta::{IndexMeta, IndexStats, git_head, write_meta};
pub use read::{QueryRows, ReadHandle, cypher_str_escape};
pub use registry::{RegistryEntry, list_repos, registry_dir, upsert_repo};
pub use schema::{NODE_TABLE_DDL, REL_TABLE_DDL, all_ddl, symbol_tables, table_for_label};
