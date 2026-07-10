//! Task 4 (SP4): tools `list_repos`, `cypher` e `query` (lexical) via client
//! MCP in-process, contra a fixture indexada — contratos da spec §5.

mod common;

use common::{call, payload, start};

#[tokio::test]
async fn list_repos_pagination_and_stats() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    common::index_repo(&tmp.path().join("fixa"), &registry, "fixa");
    let (client, server) = start(&registry, tmp.path()).await;

    let (err, text) = call(&client, "list_repos", serde_json::json!({})).await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["repos"][0]["name"], "fixa");
    assert_eq!(p["repos"][0]["stats"]["files"], 5);
    assert_eq!(p["pagination"]["total"], 1);
    assert_eq!(p["pagination"]["hasMore"], false);
    assert!(text.contains("**Next:**"), "hint ausente: {text}");

    // limit fora do range é REJEITADO (não clampado) — paridade com o oráculo
    let (err, text) = call(&client, "list_repos", serde_json::json!({"limit": 0})).await;
    assert!(err, "{text}");
    let (err, _) = call(&client, "list_repos", serde_json::json!({"limit": 201})).await;
    assert!(err);

    let _ = client.cancel().await;
    server.abort();
}

#[tokio::test]
async fn cypher_markdown_readonly_and_errors() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    common::index_repo(&tmp.path().join("fixa"), &registry, "fixa");
    let (client, server) = start(&registry, tmp.path()).await;

    let (err, text) = call(
        &client,
        "cypher",
        serde_json::json!({"statement": "MATCH (f:File) RETURN COUNT(*)"}),
    )
    .await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["row_count"], 1);
    assert!(p["markdown"].as_str().unwrap().contains('5'), "{p}");

    // escrita rejeitada pelo engine (read-only ponta a ponta)
    let (err, text) = call(
        &client,
        "cypher",
        serde_json::json!({"statement": "CREATE (f:File {id: 'x'})"}),
    )
    .await;
    assert!(err, "escrita deveria falhar: {text}");

    // statement inválido → erro com mensagem do engine
    let (err, text) = call(
        &client,
        "cypher",
        serde_json::json!({"statement": "NOT CYPHER AT ALL"}),
    )
    .await;
    assert!(err && !text.is_empty(), "{text}");

    let _ = client.cancel().await;
    server.abort();
}

#[tokio::test]
async fn query_lexical_ranking_content_and_escape() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    common::index_repo(&tmp.path().join("fixa"), &registry, "fixa");
    let (client, server) = start(&registry, tmp.path()).await;

    let (err, text) = call(
        &client,
        "query",
        serde_json::json!({"search_query": "top"}),
    )
    .await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["symbols"][0]["name"], "top", "{p}");
    assert_eq!(p["symbols"][0]["matchType"], "exact");
    assert!(p["note"].as_str().unwrap().contains("M4"), "nota de degradação");

    // include_content devolve o span real
    let (err, text) = call(
        &client,
        "query",
        serde_json::json!({"search_query": "top", "include_content": true}),
    )
    .await;
    assert!(!err);
    let p = payload(&text);
    assert!(
        p["symbols"][0]["content"].as_str().unwrap().contains("def top"),
        "{p}"
    );

    // aspas simples na entrada não quebram o Cypher (escape obrigatório)
    let (err, text) = call(
        &client,
        "query",
        serde_json::json!({"search_query": "o'reilly"}),
    )
    .await;
    assert!(!err, "escape falhou: {text}");
    assert_eq!(payload(&text)["symbols"].as_array().unwrap().len(), 0);

    // search_query vazia → erro
    let (err, _) = call(&client, "query", serde_json::json!({"search_query": "  "})).await;
    assert!(err);

    // kind desconhecido → erro com kinds válidos
    let (err, text) = call(
        &client,
        "query",
        serde_json::json!({"search_query": "top", "kind": "Nope"}),
    )
    .await;
    assert!(err && text.contains("Function"), "{text}");

    let _ = client.cancel().await;
    server.abort();
}
