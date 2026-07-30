//! SP8 Task 1: ponte síncrona `cli_bridge` — as 5 funções rodam de um
//! `#[test]` comum (criam o próprio runtime tokio; um `#[tokio::test]`
//! entraria em pânico com "Cannot start a runtime from within a runtime").

mod common;

use cartoengram_mcp::cli_bridge;
use std::path::Path;

/// Helper git com o padrão do repo (sem assinatura, sem hooks).
fn git(root: &Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(root)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

#[test]
fn bridge_runs_context_impact_trace_and_cypher_synchronously() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    let root = tmp.path().join("fixa");
    common::index_repo(&root, &registry, "fixa");
    let cwd = tmp.path().to_path_buf();

    // context: top chama helper (a.py da fixture)
    let v = cli_bridge::context(
        registry.clone(),
        cwd.clone(),
        cli_bridge::ContextArgs {
            name: Some("top".into()),
            uid: None,
            file_path: None,
            kind: None,
            include_content: None,
            repo: None,
        },
    )
    .unwrap();
    assert_eq!(v["symbol"]["name"], "top", "{v}");
    assert!(
        v["outgoing"]["calls"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["name"] == "helper"),
        "{v}"
    );

    // impact upstream de helper: top aparece na profundidade 1
    let v = cli_bridge::impact(
        registry.clone(),
        cwd.clone(),
        cli_bridge::ImpactArgs {
            target: Some("helper".into()),
            target_uid: None,
            direction: "upstream".into(),
            file_path: None,
            kind: None,
            max_depth: None,
            relation_types: None,
            min_confidence: None,
            limit: None,
            offset: None,
            summary_only: None,
            repo: None,
        },
    )
    .unwrap();
    assert_eq!(v["target"]["name"], "helper", "{v}");
    assert!(
        v["byDepth"]["1"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "top"),
        "{v}"
    );

    // trace top -> helper: 1 hop de CALLS
    let v = cli_bridge::trace(
        registry.clone(),
        cwd.clone(),
        cli_bridge::TraceArgs {
            from: Some("top".into()),
            from_uid: None,
            from_file: None,
            to: Some("helper".into()),
            to_uid: None,
            to_file: None,
            max_depth: None,
            repo: None,
        },
    )
    .unwrap();
    assert_eq!(v["found"], true, "{v}");
    assert_eq!(v["edges"][0]["type"], "CALLS", "{v}");

    // cypher: markdown + row_count
    let v = cli_bridge::cypher(
        registry.clone(),
        cwd.clone(),
        cli_bridge::CypherArgs {
            statement: "MATCH (n:Function) RETURN n.name ORDER BY n.name".into(),
            repo: None,
        },
    )
    .unwrap();
    assert!(v["row_count"].as_u64().unwrap() >= 1, "{v}");
    assert!(v["markdown"].as_str().unwrap().contains("helper"), "{v}");

    // erro de domínio propaga como Err (não vira payload nem panic)
    let e = cli_bridge::context(
        registry,
        cwd,
        cli_bridge::ContextArgs {
            name: None,
            uid: Some("Bogus:x.py:y@1".into()),
            file_path: None,
            kind: None,
            include_content: None,
            repo: None,
        },
    );
    assert!(e.is_err(), "uid com prefixo inválido deveria falhar");
}

#[test]
fn bridge_detect_changes_reads_the_worktree() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    let root = tmp.path().join("fixa");

    // repo git ANTES do index (lastCommit = HEAD no cartoengram.json)
    std::fs::create_dir_all(&root).unwrap();
    for f in common::FIXTURE_FILES {
        std::fs::copy(common::fixture().join(f), root.join(f)).unwrap();
    }
    git(&root, &["init", "-q"]);
    git(&root, &["add", "."]);
    git(&root, &["commit", "--no-verify", "-q", "-m", "c1"]);
    common::index_repo(&root, &registry, "fixa");

    // edição não-commitada no corpo de `top`
    let a_py = std::fs::read_to_string(root.join("a.py")).unwrap();
    std::fs::write(
        root.join("a.py"),
        a_py.replace("    return helper(x)", "    return helper(x + 0)"),
    )
    .unwrap();

    let v = cli_bridge::detect_changes(
        registry.clone(),
        tmp.path().to_path_buf(),
        cli_bridge::DetectChangesArgs {
            scope: None,
            base_ref: None,
            repo: None,
        },
    )
    .unwrap();
    assert_eq!(v["staleness"]["isStale"], false, "{v}");
    assert_eq!(v["changed_files"][0]["path"], "a.py", "{v}");
    assert!(
        v["changed_symbols"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "top"),
        "{v}"
    );

    // compare sem base_ref → Err do tool
    let e = cli_bridge::detect_changes(
        registry,
        tmp.path().to_path_buf(),
        cli_bridge::DetectChangesArgs {
            scope: Some("compare".into()),
            base_ref: None,
            repo: None,
        },
    );
    assert!(e.is_err(), "compare sem base_ref deveria falhar");
}
