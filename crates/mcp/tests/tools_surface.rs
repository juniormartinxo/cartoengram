//! SP7 T7: contratos de `route_map`/`tool_map` (spec §6) contra um índice
//! REAL com surface — fixture estendida por `index_repo_with_surface`
//! (rota Next.js /api/users + rota Flask GET /hello + tool handle_hello com
//! handler exato + consumer web.ts com 2 fetches + processo
//! handle_hello→step_two→step_three p/ ENTRY_POINT_OF).

mod common;

use common::{call, payload, start};

async fn surface_server() -> (
    tempfile::TempDir,
    common::Client,
    tokio::task::JoinHandle<()>,
) {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    common::index_repo_with_surface(&tmp.path().join("surf"), &registry, "surf");
    let (client, server) = start(&registry, tmp.path()).await;
    (tmp, client, server)
}

#[tokio::test]
async fn route_map_lists_routes_with_consumers_and_processes() {
    let (_tmp, client, server) = surface_server().await;

    // Sem filtro: 2 rotas → shape {routes, total}.
    let (err, text) = call(&client, "route_map", serde_json::json!({})).await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["total"].as_u64(), Some(2), "{p}");
    let routes = p["routes"].as_array().unwrap();

    // Rota filesystem: method null, consumer com fetchCount 2 (web.ts
    // consome 2 rotas → |fetches:2).
    let users = routes
        .iter()
        .find(|r| r["url"] == "/api/users")
        .unwrap_or_else(|| panic!("{p}"));
    assert_eq!(users["id"], "/api/users", "{p}");
    assert_eq!(users["method"], serde_json::Value::Null, "{p}");
    assert_eq!(users["filePath"], "app/api/users/route.ts", "{p}");
    let consumers = users["consumers"].as_array().unwrap();
    assert_eq!(consumers.len(), 1, "{p}");
    assert_eq!(consumers[0]["filePath"], "web.ts", "{p}");
    assert_eq!(consumers[0]["fetchCount"].as_u64(), Some(2), "{p}");

    // Rota decorator: method GET, ENTRY_POINT_OF via bucket per-file do
    // processo de api.py.
    let hello = routes
        .iter()
        .find(|r| r["url"] == "/hello")
        .unwrap_or_else(|| panic!("{p}"));
    assert_eq!(hello["id"], "GET /hello", "{p}");
    assert_eq!(hello["method"], "GET", "{p}");
    assert_eq!(hello["filePath"], "api.py", "{p}");
    let procs = hello["processes"].as_array().unwrap();
    assert!(!procs.is_empty(), "rota entra num processo real: {p}");
    assert!(procs[0]["id"].as_str().unwrap().starts_with("proc_"), "{p}");
    procs[0]["label"].as_str().expect("label presente");

    server.abort();
}

#[tokio::test]
async fn route_map_single_match_collapses_and_zero_has_message() {
    let (_tmp, client, server) = surface_server().await;

    // Filtro que casa 1 rota → objeto único (sem wrapper) — spec §6.
    let (err, text) = call(&client, "route_map", serde_json::json!({"route": "/hello"})).await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["id"], "GET /hello", "objeto único: {p}");
    assert!(p.get("routes").is_none(), "sem wrapper: {p}");

    // Zero matches → mensagem acionável.
    let (err, text) = call(
        &client,
        "route_map",
        serde_json::json!({"route": "/nao-existe"}),
    )
    .await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["total"].as_u64(), Some(0), "{p}");
    assert!(
        p["message"].as_str().unwrap().contains("/nao-existe"),
        "{p}"
    );

    server.abort();
}

#[tokio::test]
async fn tool_map_lists_tools_with_handler_and_processes() {
    let (_tmp, client, server) = surface_server().await;

    let (err, text) = call(&client, "tool_map", serde_json::json!({})).await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["total"].as_u64(), Some(1), "{p}");
    let tools = p["tools"].as_array().unwrap();
    let t = &tools[0];
    assert_eq!(t["name"], "handle_hello", "{p}");
    assert_eq!(t["filePath"], "api.py", "{p}");
    // handler = símbolo da aresta HANDLES_TOOL (não o File do fallback).
    assert_eq!(t["handler"], "handle_hello", "{p}");
    // ENTRY_POINT_OF via handler EXATO (tier 1 do two-tier).
    let procs = t["processes"].as_array().unwrap();
    assert!(!procs.is_empty(), "tool entra num processo real: {p}");

    // Filtro sem match → mensagem acionável.
    let (err, text) = call(
        &client,
        "tool_map",
        serde_json::json!({"tool": "inexistente"}),
    )
    .await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["total"].as_u64(), Some(0), "{p}");
    assert!(
        p["message"].as_str().unwrap().contains("inexistente"),
        "{p}"
    );

    server.abort();
}

#[tokio::test]
async fn schema_resource_documents_surface_layer() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    common::index_repo_with_surface(&tmp.path().join("surf"), &registry, "surf");
    let m = cartoengram_mcp::repos::RepoManager::new(registry.clone(), tmp.path().to_path_buf());

    let text = cartoengram_mcp::resources::read(&m, "cartoengram://repo/surf/schema")
        .await
        .unwrap();
    assert!(!text.contains("EMPTY (routes/tools"), "{text}");
    for rel in ["HANDLES_ROUTE", "HANDLES_TOOL", "FETCHES", "ENTRY_POINT_OF"] {
        assert!(text.contains(rel), "schema documenta {rel}: {text}");
    }
}

#[tokio::test]
async fn impact_aceita_file_path_de_diretorio() {
    let (_tmp, client, server) = surface_server().await;

    // Shape real do base-v2: o símbolo mora em `<dir>/route.ts` e o hint que o
    // chamador passa é o DIRETÓRIO. `filePath ENDS WITH '<dir>'` não casa, e
    // isso zerava o impact de um símbolo que existe e tem nome único.
    let (err, text) = call(
        &client,
        "impact",
        serde_json::json!({"target": "GET", "file_path": "app/api/users",
                           "direction": "upstream"}),
    )
    .await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["target"]["name"], "GET", "{p}");
    assert_eq!(p["target"]["filePath"], "app/api/users/route.ts", "{p}");

    let _ = client.cancel().await;
    server.abort();
}
