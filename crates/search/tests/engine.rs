//! SP5 Task 5: HybridEngine ponta a ponta contra a fixture do ingest —
//! BM25-only (índice sem vetores) e híbrida (vetores sintéticos injetados
//! pelo persist real; nenhum modelo é carregado aqui).

use cartoengram_ingest::{AnalyzeOptions, analyze};
use cartoengram_search::HybridEngine;
use cartoengram_store::{EmbeddingRow, PersistContext, ReadHandle, persist};
use std::path::{Path, PathBuf};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

fn persist_fixture(embeddings: Vec<EmbeddingRow>) -> (tempfile::TempDir, PathBuf) {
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
            embeddings,
            insight: None,
            surface: None,
            fail_before_swap: false,
        },
    )
    .unwrap();
    (tmp, dest)
}

/// Vetor 384D com 1.0 na posição `axis` (ortogonais entre si).
fn axis_vec(axis: usize) -> Vec<f32> {
    let mut v = vec![0.0f32; 384];
    v[axis] = 1.0;
    v
}

fn row(node_uid: &str, axis: usize) -> EmbeddingRow {
    EmbeddingRow {
        id: format!("{node_uid}#0"),
        node_id: node_uid.into(),
        chunk_index: 0,
        start_line: 1,
        end_line: 2,
        vector: axis_vec(axis),
        content_hash: format!("h-{axis}"),
    }
}

#[test]
fn bm25_only_when_index_has_no_vectors() {
    let (_tmp, dest) = persist_fixture(vec![]);
    let h = ReadHandle::open(&dest).unwrap();
    let engine = HybridEngine::load(&h).unwrap();

    assert!(!engine.has_vectors());
    // 20 símbolos + 5 Files na fixture
    assert_eq!(engine.doc_count(), 25);

    let hits = engine.search("top", None, 10, None, 0.6);
    assert!(!hits.is_empty());
    assert_eq!(hits[0].name, "top", "{hits:?}");
    assert_eq!(hits[0].kind, "Function");
    assert_eq!(hits[0].sources, vec!["bm25"]);
    assert!(hits[0].semantic_distance.is_none());

    // kind filtra
    let hits = engine.search("greet", None, 10, Some("Method"), 0.6);
    assert!(hits.iter().all(|h| h.kind == "Method"), "{hits:?}");
    assert!(!hits.is_empty());
}

#[test]
fn hybrid_merges_semantic_and_bm25_sources() {
    // vetores sintéticos: top no eixo 0, helper no eixo 1
    let (_tmp, dest) = persist_fixture(vec![
        row("Function:a.py:top@1", 0),
        row("Function:a.py:helper@4", 1),
    ]);
    let h = ReadHandle::open(&dest).unwrap();
    let engine = HybridEngine::load(&h).unwrap();
    assert!(engine.has_vectors());

    // query "top" + query_vec no eixo 0: top é achado pelos DOIS lados
    let hits = engine.search("top", Some(&axis_vec(0)), 10, None, 0.6);
    let top = hits.iter().find(|h| h.name == "top").unwrap();
    assert_eq!(top.sources, vec!["bm25", "semantic"], "{hits:?}");
    assert!(top.semantic_distance.unwrap() < 1e-6);
    assert_eq!(hits[0].name, "top", "duas fontes somam RRF: {hits:?}");

    // query lexical irrelevante + vetor do helper: só semantic acha helper
    let hits = engine.search("zzz_nada", Some(&axis_vec(1)), 10, None, 0.6);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].name, "helper");
    assert_eq!(hits[0].sources, vec!["semantic"]);

    // max_distance apertado filtra o vetor ortogonal
    let hits = engine.search("zzz_nada", Some(&axis_vec(2)), 10, None, 0.6);
    assert!(hits.is_empty(), "eixo 2 é ortogonal aos dois: {hits:?}");
}
