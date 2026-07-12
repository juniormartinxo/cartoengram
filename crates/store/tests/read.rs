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
            embeddings: vec![],
            insight: None,
            surface: None,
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
fn code_embedding_roundtrip_via_ddl_and_copy() {
    // DDL real do store + COPY no formato de array validado no spike SP5 →
    // read_embeddings devolve os vetores (o persist só escreve esta tabela
    // a partir do Task 4; aqui valida-se o caminho de leitura).
    use lbug::{Connection, Database, SystemConfig};
    let dir = tempfile::tempdir().unwrap();
    let db_dir = dir.path().join(".cartoengram");
    std::fs::create_dir_all(&db_dir).unwrap();
    {
        let db = Database::new(db_dir.join("lbug"), SystemConfig::default()).unwrap();
        let conn = Connection::new(&db).unwrap();
        for ddl in cartoengram_store::all_ddl() {
            conn.query(ddl).unwrap();
        }
        let vec384 = (0..384)
            .map(|i| format!("{}", i as f32 / 384.0))
            .collect::<Vec<_>>()
            .join(",");
        let csv = dir.path().join("emb.csv");
        std::fs::write(
            &csv,
            format!(
                "\"F:a.py:top@1#0\",\"F:a.py:top@1\",\"0\",\"1\",\"2\",\"[{vec384}]\",\"hash0\"\n"
            ),
        )
        .unwrap();
        conn.query(&format!("COPY CodeEmbedding FROM '{}'", csv.display()))
            .unwrap();
    }
    let h = ReadHandle::open(&db_dir).unwrap();
    let rows = cartoengram_store::read_embeddings(&h).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].node_id, "F:a.py:top@1");
    assert_eq!(rows[0].vector.len(), 384);
    assert!((rows[0].vector[383] - 383.0 / 384.0).abs() < 1e-5);
    assert_eq!(rows[0].content_hash, "hash0");
}

#[test]
fn persist_carries_embeddings_through_the_swap() {
    // Caminho REAL (SP5 Task 4): PersistContext.embeddings → CSV → COPY →
    // atomic swap → read_embeddings.
    use cartoengram_store::EmbeddingRow;
    let tmp = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let (graph, _) = analyze(&fixture(), &AnalyzeOptions::default()).unwrap();
    let dest = tmp.path().join(".cartoengram");
    let rows = vec![
        EmbeddingRow {
            id: "Function:a.py:top@1#0".into(),
            node_id: "Function:a.py:top@1".into(),
            chunk_index: 0,
            start_line: 1,
            end_line: 2,
            vector: (0..384).map(|i| i as f32 / 384.0).collect(),
            content_hash: "h-top".into(),
        },
        EmbeddingRow {
            id: "Function:a.py:helper@4#0".into(),
            node_id: "Function:a.py:helper@4".into(),
            chunk_index: 0,
            start_line: 4,
            end_line: 5,
            vector: vec![0.5; 384],
            content_hash: "h-helper".into(),
        },
    ];
    let stats = persist(
        &graph,
        &PersistContext {
            repo_root: fixture(),
            dest_dir: dest.clone(),
            repo_name: "fixture".into(),
            last_commit: None,
            registry_dir: home.path().to_path_buf(),
            embeddings: rows,
            insight: None,
            surface: None,
            fail_before_swap: false,
        },
    )
    .unwrap();
    assert_eq!(stats.embeddings_copied, 2);

    let h = ReadHandle::open(&dest).unwrap();
    let mut back = cartoengram_store::read_embeddings(&h).unwrap();
    back.sort_by(|a, b| a.id.cmp(&b.id));
    assert_eq!(back.len(), 2);
    assert_eq!(back[1].content_hash, "h-top");
    assert!((back[1].vector[383] - 383.0 / 384.0).abs() < 1e-5);
    assert_eq!(back[0].node_id, "Function:a.py:helper@4");
}

#[test]
fn escape_and_symbol_tables() {
    assert_eq!(cypher_str_escape(r"o'reilly\x"), r"o\'reilly\\x");
    assert_eq!(cypher_str_escape("plain"), "plain");
    let t = symbol_tables();
    assert!(t.contains(&"Function") && t.contains(&"Method") && t.contains(&"Struct"));
    assert!(!t.contains(&"File") && !t.contains(&"Community") && !t.contains(&"Process"));
    assert!(
        !t.contains(&"Section"),
        "Section é doc, não símbolo de código"
    );
}
