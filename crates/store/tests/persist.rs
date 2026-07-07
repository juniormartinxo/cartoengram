use cartoengram_ingest::{AnalyzeOptions, analyze};
use cartoengram_store::{GraphStore, LbugStore, PersistContext, persist};
use lbug::{Connection, Database, SystemConfig};
use std::path::Path;

fn fixture() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

fn ctx(dest: &Path, registry: &Path) -> PersistContext {
    PersistContext {
        repo_root: fixture(),
        dest_dir: dest.to_path_buf(),
        repo_name: "fixture".into(),
        last_commit: None,
        registry_dir: registry.to_path_buf(),
        fail_before_swap: false,
    }
}

fn count(conn: &Connection, q: &str) -> String {
    let result = conn.query(q).unwrap();
    let mut out = String::new();
    for row in result {
        out = format!("{:?}", row[0]);
        break;
    }
    out
}

#[test]
fn persist_roundtrip_counts_calls_and_content() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();

    let (graph, report) = analyze(&fixture(), &AnalyzeOptions::default()).unwrap();
    let dest = tmp.path().join(".cartoengram");
    let stats = persist(&graph, &ctx(&dest, home.path())).unwrap();
    assert_eq!(stats.nodes_copied as usize, graph.node_count());
    assert_eq!(stats.edges_copied as usize, graph.edge_count());
    assert!(stats.db_bytes > 0);

    let db = Database::new(dest.join("lbug"), SystemConfig::default()).unwrap();
    let conn = Connection::new(&db).unwrap();
    let files = report
        .nodes_by_label
        .iter()
        .find(|(l, _)| l == "File")
        .unwrap()
        .1;
    assert!(count(&conn, "MATCH (f:File) RETURN COUNT(*)").contains(&files.to_string()));
    let call = count(
        &conn,
        "MATCH (a:Function {name:'top'})-[r:CodeRelation {type:'CALLS'}]->(b) RETURN b.name",
    );
    assert!(call.contains("helper"), "CALLS top→helper: {call}");
    let conf = count(
        &conn,
        "MATCH (a:Function {name:'top'})-[r:CodeRelation {type:'CALLS'}]->(b) RETURN r.confidence",
    );
    assert!(conf.contains("0.95"), "confidence: {conf}");
    let content = count(&conn, "MATCH (f:Function {name:'helper'}) RETURN f.content");
    assert!(content.contains("def helper"), "content do span: {content}");
    // registry recebeu upsert
    let reg = cartoengram_store::list_repos(home.path()).unwrap();
    assert_eq!(reg.len(), 1);
    assert_eq!(reg[0].name, "fixture");
}

#[test]
fn failed_persist_preserves_previous_index() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let dest = tmp.path().join(".cartoengram");
    let (graph, _) = analyze(&fixture(), &AnalyzeOptions::default()).unwrap();

    persist(&graph, &ctx(&dest, home.path())).unwrap(); // índice bom
    let mut bad = ctx(&dest, home.path());
    bad.fail_before_swap = true;
    assert!(persist(&graph, &bad).is_err()); // falha ANTES do swap

    // índice anterior segue consultável e tmp órfão não vaza para lbug/
    let db = Database::new(dest.join("lbug"), SystemConfig::default()).unwrap();
    let conn = Connection::new(&db).unwrap();
    assert!(count(&conn, "MATCH (f:File) RETURN COUNT(*)").contains('5'));

    persist(&graph, &ctx(&dest, home.path())).unwrap(); // re-persist limpa órfãos e substitui
}

#[test]
fn graph_store_trait_delegates_to_free_function() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let dest = tmp.path().join(".cartoengram");
    let (graph, _) = analyze(&fixture(), &AnalyzeOptions::default()).unwrap();

    let store: Box<dyn GraphStore> = Box::new(LbugStore);
    let stats = store.persist(&graph, &ctx(&dest, home.path())).unwrap();
    assert_eq!(stats.nodes_copied as usize, graph.node_count());
    assert_eq!(stats.edges_copied as usize, graph.edge_count());

    let db = Database::new(dest.join("lbug"), SystemConfig::default()).unwrap();
    let conn = Connection::new(&db).unwrap();
    assert!(count(&conn, "MATCH (f:File) RETURN COUNT(*)").contains('5'));
}

#[test]
fn persist_dest_dir_with_single_quote_in_path() {
    // repo_root/dest_dir são derivados do path do repo (user-controlled — ex.:
    // um clone sob `~/dev/john's-projects/repo`); os CSVs de staging e o
    // arquivo da DB temporária vivem sob dest_dir, e seus paths são
    // interpolados literalmente nas queries `COPY ... FROM '<path>'`. Sem
    // escaping, um path com aspas simples quebra a query Cypher.
    let tmp = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let quoted_root = tmp.path().join("it's-a-test");
    std::fs::create_dir_all(&quoted_root).unwrap();
    let dest = quoted_root.join(".cartoengram");
    let (graph, _) = analyze(&fixture(), &AnalyzeOptions::default()).unwrap();
    let stats = persist(&graph, &ctx(&dest, home.path()))
        .expect("persist() deve suportar dest_dir com aspas simples no path");
    assert_eq!(stats.nodes_copied as usize, graph.node_count());
    assert_eq!(stats.edges_copied as usize, graph.edge_count());

    let db = Database::new(dest.join("lbug"), SystemConfig::default()).unwrap();
    let conn = Connection::new(&db).unwrap();
    assert!(count(&conn, "MATCH (f:File) RETURN COUNT(*)").contains('5'));
}
