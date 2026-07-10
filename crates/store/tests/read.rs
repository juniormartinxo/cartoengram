//! Task 2 (SP4): superfície de leitura read-only do store.
//!
//! Valida `ReadHandle` (abertura read-only com a calibração do SP2, queries →
//! `QueryRows` JSON), `cypher_str_escape` e `schema::symbol_tables()` contra um
//! índice persistido real da fixture do ingest.

use cartoengram_ingest::{AnalyzeOptions, analyze};
use cartoengram_store::{PersistContext, ReadHandle, cypher_str_escape, persist, symbol_tables};
use std::path::{Path, PathBuf};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

/// Persiste a fixture num tempdir e devolve (tempdir vivo, dir do índice).
fn persisted_index() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let (graph, _) = analyze(&fixture(), &AnalyzeOptions::default()).unwrap();
    let dest = tmp.path().join(".cartoengram");
    persist(
        &graph,
        &PersistContext {
            repo_root: fixture(),
            dest_dir: dest.clone(),
            repo_name: "fixture".into(),
            last_commit: None,
            registry_dir: home.path().to_path_buf(),
            fail_before_swap: false,
        },
    )
    .unwrap();
    (tmp, dest)
}

#[test]
fn read_handle_queries_persisted_index() {
    let (_tmp, dest) = persisted_index();
    let h = ReadHandle::open(&dest).unwrap();

    let r = h.query("MATCH (f:File) RETURN COUNT(*)").unwrap();
    assert_eq!(r.columns.len(), 1);
    assert_eq!(r.rows[0][0], serde_json::json!(5));

    let r = h
        .query(
            "MATCH (a:Function {name: 'top'})-[r:CodeRelation {type: 'CALLS'}]->(b) \
             RETURN b.name, r.confidence",
        )
        .unwrap();
    assert_eq!(r.columns, vec!["b.name", "r.confidence"]);
    assert_eq!(r.rows[0][0], serde_json::json!("helper"));
    // SP3 Task 12: este CALLS vem de resolve::free_calls (scope-chain, mesmo
    // arquivo) com confidence fixa 0.85 — mesmo valor validado em persist.rs.
    assert_eq!(r.rows[0][1], serde_json::json!(0.85));
}

#[test]
fn read_handle_rejects_writes() {
    // read_only(true) → o engine rejeita escrita (garantia read-only da spec §2)
    let (_tmp, dest) = persisted_index();
    let h = ReadHandle::open(&dest).unwrap();
    assert!(h.query("CREATE (f:File {id: 'x'})").is_err());
}

#[test]
fn open_missing_index_is_actionable() {
    let e = ReadHandle::open(Path::new("/nonexistent/.cartoengram")).unwrap_err();
    assert!(e.to_string().contains("analyze"), "{e}");
}

#[test]
fn escape_and_symbol_tables() {
    assert_eq!(cypher_str_escape(r"o'reilly\x"), r"o\'reilly\\x");
    assert_eq!(cypher_str_escape("plain"), "plain");
    let t = symbol_tables();
    assert!(t.contains(&"Function") && t.contains(&"Method") && t.contains(&"Struct"));
    assert!(!t.contains(&"File") && !t.contains(&"Community") && !t.contains(&"Process"));
    assert!(!t.contains(&"Section"), "Section é doc, não símbolo de código");
}
