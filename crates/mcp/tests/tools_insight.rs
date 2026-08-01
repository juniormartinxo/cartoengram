//! Task 6 (SP6): cascata do insight nas tools/resources — spec §6.
//!
//! A fixture indexada por `common::index_repo` agora carrega Community/
//! Process reais (cadeia a.py: greet→top→helper ≥3 steps → processo
//! detectável). Contratos: query.processes[], context.processes[],
//! impact/detect_changes.affected_processes, 4 resources novos, prompt
//! generate_map e reopen-on-swap derrubando o mapa de processes.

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
async fn query_groups_processes_by_rrf_score() {
    let (_tmp, client, server) = fixture_server().await;

    let (err, text) = call(&client, "query", serde_json::json!({"search_query": "top"})).await;
    assert!(!err, "{text}");
    let p = payload(&text);
    let procs = p["processes"].as_array().unwrap_or_else(|| {
        panic!("processes[] deve estar presente (aditivo): {p}");
    });
    assert!(!procs.is_empty(), "top é step de um processo: {p}");
    assert!(procs.len() <= 5, "top 5: {p}");
    let first = &procs[0];
    assert!(first["id"].as_str().unwrap().starts_with("proc_"), "{p}");
    first["label"].as_str().expect("label presente");
    assert!(
        first["processType"] == "intra_community" || first["processType"] == "cross_community",
        "{p}"
    );
    assert!(first["stepCount"].as_u64().unwrap() >= 3, "{p}");
    assert!(first["score"].as_f64().unwrap() > 0.0, "{p}");
    let matched = first["matchedSymbols"].as_array().unwrap();
    assert!(
        matched
            .iter()
            .any(|u| u.as_str().unwrap().contains(":top@")),
        "matchedSymbols contém o hit que casou: {p}"
    );

    // symbols[] intacto (aditivo)
    assert!(!p["symbols"].as_array().unwrap().is_empty(), "{p}");

    // busca sem interseção com steps → processes[] vazio, nunca omitido
    let (err, text) = call(
        &client,
        "query",
        serde_json::json!({"search_query": "zzz_nada"}),
    )
    .await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["processes"].as_array().unwrap().len(), 0, "{p}");

    let _ = client.cancel().await;
    server.abort();
}

#[tokio::test]
async fn context_reports_process_participation() {
    let (_tmp, client, server) = fixture_server().await;

    let (err, text) = call(
        &client,
        "context",
        serde_json::json!({"name": "top", "file_path": "a.py"}),
    )
    .await;
    assert!(!err, "{text}");
    let p = payload(&text);
    let procs = p["processes"].as_array().unwrap_or_else(|| {
        panic!("processes[] de participação deve estar presente: {p}");
    });
    assert!(!procs.is_empty(), "top participa de um processo: {p}");
    let first = &procs[0];
    assert!(first["id"].as_str().unwrap().starts_with("proc_"), "{p}");
    first["label"].as_str().expect("label");
    first["processType"].as_str().expect("processType");
    assert!(first["step"].as_u64().unwrap() >= 1, "step 1-indexed: {p}");

    let _ = client.cancel().await;
    server.abort();
}

#[tokio::test]
async fn impact_reports_affected_processes_with_depth() {
    let (_tmp, client, server) = fixture_server().await;

    // upstream de helper: d1=[top], d2=[greet] — ambos steps do processo
    let (err, text) = call(
        &client,
        "impact",
        serde_json::json!({"target": "helper", "direction": "upstream", "maxDepth": 2}),
    )
    .await;
    assert!(!err, "{text}");
    let p = payload(&text);
    let procs = p["affected_processes"].as_array().unwrap_or_else(|| {
        panic!("affected_processes deixa de ser omitido no M5: {p}");
    });
    assert!(!procs.is_empty(), "top (d1) é step de um processo: {p}");
    let first = &procs[0];
    assert!(first["id"].as_str().unwrap().starts_with("proc_"), "{p}");
    first["label"].as_str().expect("label");
    first["processType"].as_str().expect("processType");
    assert_eq!(first["atDepth"].as_u64().unwrap(), 1, "menor depth: {p}");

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
async fn detect_changes_reports_affected_processes() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    let root = tmp.path().join("fixa");

    std::fs::create_dir_all(&root).unwrap();
    for f in common::FIXTURE_FILES {
        std::fs::copy(common::fixture().join(f), root.join(f)).unwrap();
    }
    git(&root, &["init", "-q"]);
    git(&root, &["add", "."]);
    git(&root, &["commit", "--no-verify", "-q", "-m", "c1"]);
    common::index_repo(&root, &registry, "fixa");

    // edição não-commitada no corpo de `top` (step do processo da fixture)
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
    let procs = p["affected_processes"].as_array().unwrap_or_else(|| {
        panic!("affected_processes deixa de ser omitido no M5: {p}");
    });
    assert!(!procs.is_empty(), "top mudou e é step de um processo: {p}");
    let first = &procs[0];
    assert!(first["id"].as_str().unwrap().starts_with("proc_"), "{p}");
    first["label"].as_str().expect("label");
    first["processType"].as_str().expect("processType");
    assert!(
        first["matchedSymbols"]
            .as_array()
            .unwrap()
            .iter()
            .any(|u| u.as_str().unwrap().contains(":top@")),
        "{p}"
    );

    let _ = client.cancel().await;
    server.abort();
}

#[tokio::test]
async fn insight_resources_list_and_detail() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    common::index_repo(&tmp.path().join("fixa"), &registry, "fixa");
    let mgr = cartoengram_mcp::repos::RepoManager::new(registry, tmp.path().to_path_buf());
    use cartoengram_mcp::resources;

    // clusters: formato do oráculo (modules: / name / symbols / cohesion)
    let clusters = resources::read(&mgr, "cartoengram://repo/fixa/clusters")
        .await
        .unwrap();
    assert!(clusters.starts_with("modules:"), "{clusters}");
    assert!(clusters.contains("  - name: \""), "{clusters}");
    assert!(clusters.contains("    symbols: "), "{clusters}");

    // processes: processes: / name / type / steps
    let processes = resources::read(&mgr, "cartoengram://repo/fixa/processes")
        .await
        .unwrap();
    assert!(processes.starts_with("processes:"), "{processes}");
    assert!(processes.contains("    type: "), "{processes}");
    assert!(processes.contains("    steps: "), "{processes}");

    // detail por heuristicLabel (extraído do próprio resource de lista)
    let cluster_name = clusters
        .lines()
        .find_map(|l| l.trim().strip_prefix("- name: "))
        .unwrap()
        .trim_matches('"')
        .to_string();
    let detail = resources::read(
        &mgr,
        &format!("cartoengram://repo/fixa/cluster/{cluster_name}"),
    )
    .await
    .unwrap();
    assert!(detail.starts_with("module: "), "{detail}");
    assert!(detail.contains("members:"), "{detail}");

    let process_name = processes
        .lines()
        .find_map(|l| l.trim().strip_prefix("- name: "))
        .unwrap()
        .trim_matches('"')
        .to_string();
    let detail = resources::read(
        &mgr,
        &format!("cartoengram://repo/fixa/process/{process_name}"),
    )
    .await
    .unwrap();
    assert!(detail.starts_with("name: "), "{detail}");
    assert!(detail.contains("trace:"), "{detail}");
    // trace passo a passo "N: name (filePath)" com step 1 presente
    assert!(detail.contains("  1: "), "{detail}");

    // lookup case-insensitive
    let detail_ci = resources::read(
        &mgr,
        &format!(
            "cartoengram://repo/fixa/process/{}",
            process_name.to_uppercase()
        ),
    )
    .await
    .unwrap();
    assert!(detail_ci.starts_with("name: "), "{detail_ci}");

    // nome desconhecido → mensagem acionável (não crash)
    let missing = resources::read(&mgr, "cartoengram://repo/fixa/process/NopeFlow")
        .await
        .unwrap();
    assert!(missing.contains("not found"), "{missing}");

    // schema atualizado: Community/Process/Route/Tool populados (SP6+SP7)
    let schema = resources::schema_yaml();
    assert!(schema.contains("MEMBER_OF"), "{schema}");
    assert!(schema.contains("STEP_IN_PROCESS"), "{schema}");
    assert!(
        !schema.contains("Community: created in the DDL, EMPTY"),
        "{schema}"
    );
    assert!(
        !schema.contains("Process: created in the DDL, EMPTY"),
        "{schema}"
    );
    assert!(
        !schema.contains("Route: created in the DDL, EMPTY"),
        "{schema}"
    );
    assert!(
        !schema.contains("Tool: created in the DDL, EMPTY"),
        "{schema}"
    );
    // HAS_METHOD/HAS_PROPERTY são emitidos desde o hotfix de resolução
    assert!(!schema.contains("declared_but_not_emitted_yet"), "{schema}");
    assert!(schema.contains("HAS_METHOD"), "{schema}");
}

#[tokio::test]
async fn prompt_generate_map_guides_the_workflow() {
    let (_tmp, client, server) = fixture_server().await;

    let prompts = client.list_all_prompts().await.unwrap();
    assert!(
        prompts.iter().any(|p| p.name == "generate_map"),
        "{prompts:?}"
    );

    let res = client
        .get_prompt(rmcp::model::GetPromptRequestParams::new("generate_map"))
        .await
        .unwrap();
    let text = format!("{res:?}");
    assert!(text.contains("clusters"), "{text}");
    assert!(text.contains("processes"), "{text}");
    assert!(text.contains("mermaid"), "{text}");
    assert!(text.contains("ARCHITECTURE.md"), "{text}");

    let _ = client.cancel().await;
    server.abort();
}

#[tokio::test]
async fn reopen_on_swap_drops_the_process_map() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    let root = tmp.path().join("fixa");
    common::index_repo(&root, &registry, "fixa");
    let mgr = cartoengram_mcp::repos::RepoManager::new(registry.clone(), tmp.path().to_path_buf());

    let repo = mgr.resolve(Some("fixa")).unwrap();
    let pm1 = mgr.process_map(&repo).await.unwrap();
    let pm2 = mgr.process_map(&repo).await.unwrap();
    assert!(
        std::sync::Arc::ptr_eq(&pm1, &pm2),
        "mesma geração → mapa cacheado"
    );
    assert!(!pm1.processes.is_empty(), "fixture tem processo");

    // re-index por baixo (atomic swap → inode novo) → resolve reabre e o
    // OpenRepo antigo (com o mapa) é substituído
    common::index_repo(&root, &registry, "fixa");
    let repo2 = mgr.resolve(Some("fixa")).unwrap();
    let pm3 = mgr.process_map(&repo2).await.unwrap();
    assert!(
        !std::sync::Arc::ptr_eq(&pm1, &pm3),
        "swap deve derrubar o mapa antigo"
    );
    assert!(mgr.reopen_count() >= 1);
}
