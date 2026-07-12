//! Helpers compartilhados dos testes de integração do crate mcp.
#![allow(dead_code)] // cada binário de teste usa um subconjunto

use cartoengram_ingest::{AnalyzeOptions, analyze, analyze_full};
use cartoengram_store::{PersistContext, persist};
use rmcp::ServiceExt;
use rmcp::model::CallToolRequestParams;
use std::path::{Path, PathBuf};

pub const FIXTURE_FILES: &[&str] = &["a.py", "lib.ts", "comp.tsx", "app.js", "main.rs"];

/// Fase de insight dos índices de teste — espelho da conversão NodeId→uid da
/// fase do CLI (SP6 T5), para que a fixture tenha Community/Process reais.
pub fn insight_rows(graph: &cartoengram_graph::KnowledgeGraph) -> cartoengram_store::InsightRows {
    // Surface vazio até o T7 do SP7 indexar as fixtures com surface real.
    let result = cartoengram_insight::detect(graph, &Default::default());
    let strings = graph.strings();
    let uid_of = |id: cartoengram_graph::NodeId| strings.get(graph.node(id).uid).to_string();
    cartoengram_store::InsightRows {
        communities: result
            .communities
            .communities
            .iter()
            .map(|c| cartoengram_store::CommunityNodeRow {
                id: c.id.clone(),
                heuristic_label: c.heuristic_label.clone(),
                cohesion: c.cohesion,
                symbol_count: c.symbol_count,
            })
            .collect(),
        processes: result
            .processes
            .processes
            .iter()
            .map(|p| cartoengram_store::ProcessNodeRow {
                id: p.id.clone(),
                heuristic_label: p.heuristic_label.clone(),
                process_type: p.process_type.to_string(),
                step_count: p.step_count,
                communities: p.communities.clone(),
                entry_point_id: p.entry_point_uid.clone(),
                terminal_id: p.terminal_uid.clone(),
            })
            .collect(),
        member_of: result
            .communities
            .memberships
            .iter()
            .map(|(id, comm)| (uid_of(*id), comm.clone()))
            .collect(),
        steps: result
            .processes
            .steps
            .iter()
            .map(|s| (uid_of(s.node), s.process_id.clone(), s.step))
            .collect(),
    }
}

pub fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

/// Como `index_repo`, mas com arquivos EXTRAS de superfície (rota Next.js +
/// rota/tool Flask/MCP + consumer fetch) e a pipeline REAL do SP7: surface →
/// insight (ENTRY_POINT_OF two-tier) → persist — espelho da fase do CLI T6.
/// O processo handle_hello→step_two→step_three de api.py garante
/// ENTRY_POINT_OF real (rota via bucket per-file, tool via handler exato).
pub fn index_repo_with_surface(root: &Path, registry: &Path, name: &str) {
    std::fs::create_dir_all(root).unwrap();
    for f in FIXTURE_FILES {
        std::fs::copy(fixture().join(f), root.join(f)).unwrap();
    }
    std::fs::create_dir_all(root.join("app/api/users")).unwrap();
    std::fs::write(
        root.join("app/api/users/route.ts"),
        "export function GET() { return Response.json([]); }\n",
    )
    .unwrap();
    std::fs::write(
        root.join("api.py"),
        "@app.route('/hello')\n@mcp.tool()\ndef handle_hello():\n    return step_two()\n\n\
         def step_two():\n    return step_three()\n\n\
         def step_three():\n    return 1\n",
    )
    .unwrap();
    std::fs::write(
        root.join("web.ts"),
        "export function load() {\n  fetch('/api/users');\n  return fetch('/hello');\n}\n",
    )
    .unwrap();

    let (graph, _, artifacts) = analyze_full(root, &AnalyzeOptions::default()).unwrap();
    let read = |p: &str| std::fs::read_to_string(root.join(p)).ok();
    let surface = cartoengram_ingest::surface::detect_surface(&artifacts, &graph, &read);

    let inputs = cartoengram_insight::SurfaceInputs {
        routes: surface
            .routes
            .iter()
            .map(|r| cartoengram_insight::SurfaceEntry {
                key: r.key(),
                handler_uid: r.handler_symbol_id.clone(),
                file_path: r.file_path.clone(),
            })
            .collect(),
        tools: surface
            .tools
            .iter()
            .map(|t| cartoengram_insight::SurfaceEntry {
                key: t.name.clone(),
                handler_uid: t.handler_uid.clone(),
                file_path: t.file_path.clone(),
            })
            .collect(),
    };
    let result = cartoengram_insight::detect(&graph, &inputs);
    let strings = graph.strings();
    let uid_of = |id: cartoengram_graph::NodeId| strings.get(graph.node(id).uid).to_string();
    let insight = cartoengram_store::InsightRows {
        communities: result
            .communities
            .communities
            .iter()
            .map(|c| cartoengram_store::CommunityNodeRow {
                id: c.id.clone(),
                heuristic_label: c.heuristic_label.clone(),
                cohesion: c.cohesion,
                symbol_count: c.symbol_count,
            })
            .collect(),
        processes: result
            .processes
            .processes
            .iter()
            .map(|p| cartoengram_store::ProcessNodeRow {
                id: p.id.clone(),
                heuristic_label: p.heuristic_label.clone(),
                process_type: p.process_type.to_string(),
                step_count: p.step_count,
                communities: p.communities.clone(),
                entry_point_id: p.entry_point_uid.clone(),
                terminal_id: p.terminal_uid.clone(),
            })
            .collect(),
        member_of: result
            .communities
            .memberships
            .iter()
            .map(|(id, comm)| (uid_of(*id), comm.clone()))
            .collect(),
        steps: result
            .processes
            .steps
            .iter()
            .map(|s| (uid_of(s.node), s.process_id.clone(), s.step))
            .collect(),
    };

    let edge = |from: &str, to: &str, reason: &str| cartoengram_store::SurfaceEdgeRow {
        from_uid: from.to_string(),
        to_id: to.to_string(),
        reason: reason.to_string(),
    };
    let mut surface_rows = cartoengram_store::SurfaceRows {
        routes: surface
            .routes
            .iter()
            .map(|r| cartoengram_store::RouteNodeRow {
                id: r.key(),
                url: r.url.clone(),
                file_path: r.file_path.clone(),
                method: r.method.clone(),
                handler_symbol_id: r.handler_symbol_id.clone(),
            })
            .collect(),
        tools: surface
            .tools
            .iter()
            .map(|t| cartoengram_store::ToolNodeRow {
                name: t.name.clone(),
                file_path: t.file_path.clone(),
                description: t.description.clone(),
            })
            .collect(),
        handles_route: surface
            .handles_route
            .iter()
            .map(|e| edge(&e.from_uid, &e.to_key, &e.reason))
            .collect(),
        handles_tool: surface
            .handles_tool
            .iter()
            .map(|e| edge(&e.from_uid, &e.to_key, &e.reason))
            .collect(),
        fetches: surface
            .fetches
            .iter()
            .map(|f| {
                let reason = if f.fetch_count > 1 {
                    format!("fetch-url-match|fetches:{}", f.fetch_count)
                } else {
                    "fetch-url-match".to_string()
                };
                edge(&format!("File:{}", f.file_path), &f.route_key, &reason)
            })
            .collect(),
        entry_points_route: Vec::new(),
        entry_points_tool: Vec::new(),
    };
    for ep in &result.entry_points {
        let row = edge(
            &ep.source_key,
            &ep.process_id,
            match ep.kind {
                cartoengram_insight::EntryKind::Route => cartoengram_insight::REASON_ROUTE_ENTRY,
                cartoengram_insight::EntryKind::Tool => cartoengram_insight::REASON_TOOL_ENTRY,
            },
        );
        match ep.kind {
            cartoengram_insight::EntryKind::Route => surface_rows.entry_points_route.push(row),
            cartoengram_insight::EntryKind::Tool => surface_rows.entry_points_tool.push(row),
        }
    }

    persist(
        &graph,
        &PersistContext {
            repo_root: root.to_path_buf(),
            dest_dir: root.join(".cartoengram"),
            repo_name: name.into(),
            last_commit: cartoengram_store::git_head(root),
            registry_dir: registry.to_path_buf(),
            embeddings: vec![],
            insight: Some(insight),
            surface: Some(surface_rows),
            fail_before_swap: false,
        },
    )
    .unwrap();
}

/// Copia a fixture para `root` e indexa com o layout de produção
/// (`<root>/.cartoengram`), registrando em `registry`.
pub fn index_repo(root: &Path, registry: &Path, name: &str) {
    std::fs::create_dir_all(root).unwrap();
    for f in FIXTURE_FILES {
        std::fs::copy(fixture().join(f), root.join(f)).unwrap();
    }
    let (graph, _) = analyze(root, &AnalyzeOptions::default()).unwrap();
    let insight = insight_rows(&graph);
    persist(
        &graph,
        &PersistContext {
            repo_root: root.to_path_buf(),
            dest_dir: root.join(".cartoengram"),
            repo_name: name.into(),
            last_commit: cartoengram_store::git_head(root),
            registry_dir: registry.to_path_buf(),
            embeddings: vec![],
            insight: Some(insight),
            surface: None,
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
            surface: None,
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
