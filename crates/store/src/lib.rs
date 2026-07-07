//! Persistência do grafo de conhecimento: trait GraphStore + backend LadybugDB.

mod csv; // Task 3
mod lbug_store; // Task 5
mod meta; // Task 4
mod registry; // Task 4
mod schema; // Task 2

pub use csv::{CsvOutput, write_all_csvs};
pub use lbug_store::{GraphStore, LbugStore, PersistContext, PersistStats, persist};
pub use meta::{IndexMeta, IndexStats, git_head, write_meta};
pub use registry::{RegistryEntry, list_repos, registry_dir, upsert_repo};
pub use schema::{NODE_TABLE_DDL, REL_TABLE_DDL, all_ddl, rel_pairs_for, table_for_label};
