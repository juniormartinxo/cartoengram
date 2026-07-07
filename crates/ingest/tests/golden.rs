use cartoengram_graph::write_jsonl;
use cartoengram_ingest::{AnalyzeOptions, analyze};
use std::path::Path;

fn run_fixture() -> (String, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixture");
    let (graph, report) = analyze(&root, &AnalyzeOptions::default()).unwrap();
    // Sanidade do report na fixture.
    assert_eq!(report.files_failed, 0);
    assert_eq!(report.files_with_syntax_errors, 0);
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    write_jsonl(&graph, &mut nodes, &mut edges).unwrap();
    (
        String::from_utf8(nodes).unwrap(),
        String::from_utf8(edges).unwrap(),
    )
}

#[test]
fn fixture_matches_golden() {
    let (nodes, edges) = run_fixture();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    if std::env::var("UPDATE_GOLDEN").is_ok() {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("nodes.jsonl"), &nodes).unwrap();
        std::fs::write(dir.join("edges.jsonl"), &edges).unwrap();
        return;
    }
    let want_nodes = std::fs::read_to_string(dir.join("nodes.jsonl")).unwrap();
    let want_edges = std::fs::read_to_string(dir.join("edges.jsonl")).unwrap();
    assert_eq!(nodes, want_nodes, "nodes.jsonl divergiu do golden");
    assert_eq!(edges, want_edges, "edges.jsonl divergiu do golden");
}

#[test]
fn deterministic_across_thread_counts() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixture");
    let single = AnalyzeOptions {
        threads: Some(1),
        ..Default::default()
    };
    let (g1, _) = analyze(&root, &AnalyzeOptions::default()).unwrap();
    let (g2, _) = analyze(&root, &single).unwrap();
    let dump = |g: &cartoengram_graph::KnowledgeGraph| {
        let mut n = Vec::new();
        let mut e = Vec::new();
        write_jsonl(g, &mut n, &mut e).unwrap();
        (n, e)
    };
    assert_eq!(dump(&g1), dump(&g2));
}
