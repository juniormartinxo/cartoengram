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
async fn query_bm25_only_contract_without_vectors() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    common::index_repo(&tmp.path().join("fixa"), &registry, "fixa");
    let (client, server) = start(&registry, tmp.path()).await;

    let (err, text) = call(&client, "query", serde_json::json!({"search_query": "top"})).await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["symbols"][0]["name"], "top", "{p}");
    assert_eq!(p["symbols"][0]["sources"], serde_json::json!(["bm25"]));
    assert!(
        p["symbols"][0].get("matchType").is_none(),
        "contrato SP4 saiu"
    );
    assert!(p["note"].as_str().unwrap().contains("BM25-only"), "{p}");

    // include_content devolve o span real
    let (err, text) = call(
        &client,
        "query",
        serde_json::json!({"search_query": "top", "include_content": true}),
    )
    .await;
    assert!(!err);
    let p = payload(&text);
    let top = p["symbols"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "top")
        .unwrap();
    assert!(top["content"].as_str().unwrap().contains("def top"), "{p}");

    // task_context/goal aceitos (paridade de schema) e anotados como ignorados
    let (err, text) = call(
        &client,
        "query",
        serde_json::json!({"search_query": "top", "task_context": "adding auth",
                           "goal": "find validation"}),
    )
    .await;
    assert!(!err, "{text}");
    assert!(
        payload(&text)["note"]
            .as_str()
            .unwrap()
            .contains("ignored until M5")
    );

    // aspas simples na entrada não quebram nada (tokenizer + escape)
    let (err, text) = call(
        &client,
        "query",
        serde_json::json!({"search_query": "o'reilly"}),
    )
    .await;
    assert!(!err, "{text}");
    assert_eq!(payload(&text)["symbols"].as_array().unwrap().len(), 0);

    // search_query vazia → erro; kind desconhecido → erro com kinds válidos
    let (err, _) = call(&client, "query", serde_json::json!({"search_query": "  "})).await;
    assert!(err);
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

#[tokio::test]
async fn query_hybrid_with_vectors_and_cache_invalidation_on_swap() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    let root = tmp.path().join("fixa");
    common::index_repo_embedded(&root, &registry, "fixa");
    let (client, server) = start(&registry, tmp.path()).await;

    // híbrida: nota correta e pelo menos um hit com fonte semântica
    let (err, text) = call(
        &client,
        "query",
        serde_json::json!({"search_query": "function that doubles a value"}),
    )
    .await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert!(p["note"].as_str().unwrap().contains("hybrid"), "{p}");
    let symbols = p["symbols"].as_array().unwrap();
    assert!(!symbols.is_empty(), "{p}");
    assert!(
        symbols.iter().any(|s| s["sources"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x == "semantic")),
        "{p}"
    );

    // kind filtra nos dois lados da fusão
    let (err, text) = call(
        &client,
        "query",
        serde_json::json!({"search_query": "greet", "kind": "Method"}),
    )
    .await;
    assert!(!err);
    let p = payload(&text);
    assert!(
        p["symbols"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["kind"] == "Method"),
        "{p}"
    );

    // re-persist SEM vetores por baixo do servidor → reopen-on-swap derruba o
    // engine cacheado e a query seguinte degrada para BM25-only
    common::index_repo(&root, &registry, "fixa");
    let (err, text) = call(&client, "query", serde_json::json!({"search_query": "top"})).await;
    assert!(!err, "{text}");
    assert!(
        payload(&text)["note"]
            .as_str()
            .unwrap()
            .contains("BM25-only"),
        "cache do engine deveria morrer no swap: {text}"
    );

    let _ = client.cancel().await;
    server.abort();
}
