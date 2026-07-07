//! Persistência do grafo de conhecimento: trait GraphStore + backend LadybugDB.

mod schema; // Task 2
// mod csv;         // Task 3
// mod meta;        // Task 4
// mod registry;    // Task 4
// mod lbug_store;  // Task 5

pub use schema::{NODE_TABLE_DDL, REL_TABLE_DDL, all_ddl, rel_pairs_for, table_for_label};
