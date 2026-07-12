//! Task 6 (SP4): tools `impact` (blast radius por níveis) e `detect_changes`
//! (git diff → símbolos + callers diretos) + prompt `detect_impact` — spec §5.
//!
//! Grafo da fixture (golden): greet -CALLS-> top -CALLS-> helper (0.85).

mod common;

use common::{call, payload, start};
use std::path::Path;

async fn fixture_server() -> (
    tempfile::TempDir,
    common::Client,
    tokio::task::JoinHandle<()>,
) {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    common::index_repo(&tmp.path().join("fixa"), &registry, "fixa");
    let (client, server) = start(&registry, tmp.path()).await;
    (tmp, client, server)
}

#[tokio::test]
async fn impact_bydepth_risk_summary_and_validation() {
    let (_tmp, client, server) = fixture_server().await;

    // upstream de helper: d1 = [top] via CALLS, d2 = [greet]
    let (err, text) = call(
        &client,
        "impact",
        serde_json::json!({"target": "helper", "direction": "upstream", "maxDepth": 2}),
    )
    .await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["target"]["name"], "helper");
    assert_eq!(p["risk"], "LOW");
    assert_eq!(p["summary"]["directCount"], 1);
    assert_eq!(p["summary"]["totalCount"], 2);
    assert_eq!(p["summary"]["maxDepthReached"], 2);
    assert_eq!(p["byDepthCounts"]["1"], 1);
    assert_eq!(p["byDepthCounts"]["2"], 1);
    assert_eq!(p["byDepth"]["1"][0]["name"], "top");
    assert_eq!(p["byDepth"]["1"][0]["via"]["type"], "CALLS");
    assert_eq!(p["byDepth"]["1"][0]["via"]["confidence"], 0.85);
    assert_eq!(p["byDepth"]["2"][0]["name"], "greet");
    // SP6: affected_processes deixa de ser omitido (helper é step de um
    // processo da fixture → upstream d1 [top] o toca); affected_modules
    // continua fora de escopo e OMITIDO
    assert!(p["affected_processes"].is_array(), "{p}");
    assert!(p.get("affected_modules").is_none());

    // summaryOnly omite byDepth mas mantém byDepthCounts
    let (err, text) = call(
        &client,
        "impact",
        serde_json::json!({"target": "helper", "direction": "upstream", "summaryOnly": true}),
    )
    .await;
    assert!(!err);
    let p = payload(&text);
    assert!(p.get("byDepth").is_none(), "{p}");
    assert_eq!(p["byDepthCounts"]["1"], 1);

    // downstream de greet (a.py): d1 = [top], d2 = [helper]
    let (err, text) = call(
        &client,
        "impact",
        serde_json::json!({"target": "greet", "file_path": "a.py",
                           "direction": "downstream", "maxDepth": 2}),
    )
    .await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["byDepth"]["1"][0]["name"], "top");
    assert_eq!(p["byDepth"]["2"][0]["name"], "helper");

    // relationTypes desconhecido → erro listando os válidos
    let (err, text) = call(
        &client,
        "impact",
        serde_json::json!({"target": "helper", "direction": "upstream",
                           "relationTypes": ["NOPE"]}),
    )
    .await;
    assert!(err && text.contains("CALLS"), "{text}");

    // direction inválida → erro
    let (err, _) = call(
        &client,
        "impact",
        serde_json::json!({"target": "helper", "direction": "sideways"}),
    )
    .await;
    assert!(err);

    let _ = client.cancel().await;
    server.abort();
}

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

#[tokio::test]
async fn detect_changes_maps_diff_to_symbols_with_callers() {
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

    // edição não-commitada dentro do corpo de `top` (linha 2 de a.py)
    let a_py = std::fs::read_to_string(root.join("a.py")).unwrap();
    std::fs::write(
        root.join("a.py"),
        a_py.replace("    return helper(x)", "    return helper(x + 0)"),
    )
    .unwrap();

    let (client, server) = start(&registry, tmp.path()).await;

    let (err, text) = call(&client, "detect_changes", serde_json::json!({})).await;
    assert!(!err, "{text}");
    let p = payload(&text);
    // staleness SEMPRE presente (índice no HEAD → fresco)
    assert_eq!(p["staleness"]["isStale"], false, "{p}");
    assert_eq!(p["changed_files"][0]["path"], "a.py");
    assert_eq!(p["changed_files"][0]["status"], "modified");
    let symbols = p["changed_symbols"].as_array().unwrap();
    let top = symbols
        .iter()
        .find(|s| s["name"] == "top")
        .unwrap_or_else(|| panic!("top não mapeado: {p}"));
    assert!(
        top["direct_callers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["name"] == "greet"),
        "{p}"
    );
    assert!(p["summary"]["symbols"].as_u64().unwrap() >= 1);
    assert_eq!(p["summary"]["risk"], "LOW");
    // SP6: affected_processes sempre presente (contrato em tools_insight.rs)
    assert!(p["affected_processes"].is_array(), "{p}");

    // compare sem base_ref → erro
    let (err, _) = call(
        &client,
        "detect_changes",
        serde_json::json!({"scope": "compare"}),
    )
    .await;
    assert!(err);

    // scope inválido → erro
    let (err, _) = call(
        &client,
        "detect_changes",
        serde_json::json!({"scope": "everything"}),
    )
    .await;
    assert!(err);

    let _ = client.cancel().await;
    server.abort();
}

#[tokio::test]
async fn prompt_detect_impact_guides_the_workflow() {
    let (_tmp, client, server) = fixture_server().await;

    let prompts = client.list_all_prompts().await.unwrap();
    assert!(
        prompts.iter().any(|p| p.name == "detect_impact"),
        "{prompts:?}"
    );

    let res = client
        .get_prompt(rmcp::model::GetPromptRequestParams::new("detect_impact"))
        .await
        .unwrap();
    let text = format!("{res:?}");
    assert!(text.contains("detect_changes"), "{text}");
    assert!(text.contains("impact"), "{text}");
    assert!(text.contains("context"), "{text}");

    let _ = client.cancel().await;
    server.abort();
}

#[tokio::test]
async fn impact_with_multiple_distinct_callers_counts_all() {
    // Hotfix 2026-07-11: bug do engine lbug 0.18 — predicado `r.type IN
    // [...]` em WHERE sobre scan multi-pair de CodeRelation corrompe os
    // bindings do nó de origem (todas as rows voltam com o MESMO a.id).
    // A fixture padrão não pegava (todo alvo tinha 1 caller único); aqui
    // `shared` tem 2 callers distintos e o impact tem que ver os dois.
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    let root = tmp.path().join("multi");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("lib.py"), "def shared(x):\n    return x\n").unwrap();
    std::fs::write(
        root.join("c1.py"),
        "from lib import shared\n\ndef caller_one():\n    return shared(1)\n",
    )
    .unwrap();
    std::fs::write(
        root.join("c2.py"),
        "from lib import shared\n\ndef caller_two():\n    return shared(2)\n",
    )
    .unwrap();
    // caller de OUTRA tabela: chamada top-level (caller = File) + método de
    // classe (caller = Method) — força o scan multi-pair
    // (File→Function, Method→Function, Function→Function), o gatilho real
    // do bug (no GitNexus os callers de checkStaleness vêm de 3 tabelas).
    std::fs::write(
        root.join("c3.py"),
        "from lib import shared\n\nshared(3)\n\n\nclass Runner:\n    def go(self):\n        return shared(4)\n",
    )
    .unwrap();
    let (graph, _) =
        cartoengram_ingest::analyze(&root, &cartoengram_ingest::AnalyzeOptions::default()).unwrap();
    cartoengram_store::persist(
        &graph,
        &cartoengram_store::PersistContext {
            repo_root: root.clone(),
            dest_dir: root.join(".cartoengram"),
            repo_name: "multi".into(),
            last_commit: None,
            registry_dir: registry.clone(),
            embeddings: vec![],
            insight: None,
            surface: None,
            fail_before_swap: false,
        },
    )
    .unwrap();

    let (client, server) = start(&registry, tmp.path()).await;
    let (err, text) = call(
        &client,
        "impact",
        serde_json::json!({"target": "shared", "direction": "upstream", "maxDepth": 1}),
    )
    .await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(
        p["summary"]["directCount"], 4,
        "os QUATRO callers distintos (Function×2, File, Method) devem aparecer \
         (bug do IN em rel-property no scan multi-pair): {p}"
    );
    let names: Vec<&str> = p["byDepth"]["1"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"caller_one")
            && names.contains(&"caller_two")
            && names.contains(&"go")
            && names.contains(&"c3.py"),
        "{names:?}"
    );

    let _ = client.cancel().await;
    server.abort();
}
