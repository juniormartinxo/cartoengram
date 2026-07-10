//! Helpers compartilhados dos testes de integração do crate mcp.
#![allow(dead_code)] // cada binário de teste usa um subconjunto

use cartoengram_ingest::{AnalyzeOptions, analyze};
use cartoengram_store::{PersistContext, persist};
use rmcp::ServiceExt;
use rmcp::model::CallToolRequestParams;
use std::path::{Path, PathBuf};

pub const FIXTURE_FILES: &[&str] = &["a.py", "lib.ts", "comp.tsx", "app.js", "main.rs"];

pub fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

/// Copia a fixture para `root` e indexa com o layout de produção
/// (`<root>/.cartoengram`), registrando em `registry`.
pub fn index_repo(root: &Path, registry: &Path, name: &str) {
    std::fs::create_dir_all(root).unwrap();
    for f in FIXTURE_FILES {
        std::fs::copy(fixture().join(f), root.join(f)).unwrap();
    }
    let (graph, _) = analyze(root, &AnalyzeOptions::default()).unwrap();
    persist(
        &graph,
        &PersistContext {
            repo_root: root.to_path_buf(),
            dest_dir: root.join(".cartoengram"),
            repo_name: name.into(),
            last_commit: cartoengram_store::git_head(root),
            registry_dir: registry.to_path_buf(),
            fail_before_swap: false,
        },
    )
    .unwrap();
}

pub type Client = rmcp::service::RunningService<rmcp::RoleClient, ()>;

/// Sobe o servidor real (registry/cwd dados) + client MCP in-process.
pub async fn start(registry: &Path, cwd: &Path) -> (Client, tokio::task::JoinHandle<()>) {
    let (server_io, client_io) = tokio::io::duplex(1 << 20);
    let registry = registry.to_path_buf();
    let cwd = cwd.to_path_buf();
    let server = tokio::spawn(async move {
        let service = cartoengram_mcp::server::CartoServer::new(registry, cwd)
            .serve(server_io)
            .await
            .unwrap();
        let _ = service.waiting().await;
    });
    let client = ().serve(client_io).await.unwrap();
    (client, server)
}

/// Chama uma tool e devolve (is_error, texto do primeiro content).
pub async fn call(client: &Client, name: &str, args: serde_json::Value) -> (bool, String) {
    let mut params = CallToolRequestParams::new(name.to_string());
    if let serde_json::Value::Object(map) = args {
        params = params.with_arguments(map);
    }
    let res = client.call_tool(params).await.unwrap();
    let v = serde_json::to_value(&res).unwrap();
    let is_error = v["isError"].as_bool().unwrap_or(false);
    let text = v["content"][0]["text"].as_str().unwrap_or("").to_string();
    (is_error, text)
}

/// Payload JSON = texto antes do next-step hint.
pub fn payload(text: &str) -> serde_json::Value {
    let json_part = text.split("\n\n---\n").next().unwrap();
    serde_json::from_str(json_part).unwrap_or_else(|e| panic!("payload não é JSON: {e}\n{text}"))
}
