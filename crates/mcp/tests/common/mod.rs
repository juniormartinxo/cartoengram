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
            embeddings: vec![],
            insight: None,
            fail_before_swap: false,
        },
    )
    .unwrap();
}

/// Como `index_repo`, mas EMBEDADO de verdade (modelo real via cache fixo da
/// máquina — Global Constraint: `~/.cartoengram/models`, sem redownload).
pub fn index_repo_embedded(root: &Path, registry: &Path, name: &str) {
    std::fs::create_dir_all(root).unwrap();
    for f in FIXTURE_FILES {
        std::fs::copy(fixture().join(f), root.join(f)).unwrap();
    }
    let (graph, _) = analyze(root, &AnalyzeOptions::default()).unwrap();

    // chunks de símbolos + File (mesma lógica da fase do CLI, versão de teste)
    let strings = graph.strings();
    let tables = cartoengram_store::symbol_tables();
    let mut chunks = Vec::new();
    for node in graph.nodes() {
        let Some(table) = cartoengram_store::table_for_label(node.label) else {
            continue;
        };
        if table != "File" && !tables.contains(&table) {
            continue;
        }
        let file_path = strings.get(node.file);
        let Ok(source) = std::fs::read_to_string(root.join(file_path)) else {
            continue;
        };
        let (start, content) = if table == "File" {
            (1u64, source.clone())
        } else {
            (
                u64::from(node.start_line),
                cartoengram_store::slice_lines(&source, node.start_line, node.end_line).to_string(),
            )
        };
        chunks.extend(cartoengram_search::chunks_for(
            strings.get(node.uid),
            table,
            strings.get(node.name),
            file_path,
            start,
            &content,
        ));
    }
    let home = std::env::var_os("HOME").unwrap();
    let cache = std::path::PathBuf::from(home).join(".cartoengram/models");
    let mut embedder = cartoengram_search::Embedder::new(&cache).unwrap();
    let rows = cartoengram_search::generate(chunks, &mut |t| embedder.embed_batch(t)).unwrap();

    persist(
        &graph,
        &PersistContext {
            repo_root: root.to_path_buf(),
            dest_dir: root.join(".cartoengram"),
            repo_name: name.into(),
            last_commit: cartoengram_store::git_head(root),
            registry_dir: registry.to_path_buf(),
            embeddings: rows,
            insight: None,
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
