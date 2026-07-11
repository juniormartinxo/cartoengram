//! Spike fail-fast (spec §9): valida a API do rmcp 2.2.0 assumida pelos Tasks 4-7.
//!
//! Task 1 validou o hello-world (`ping`); a partir do Task 4 o mesmo teste
//! cobre o servidor real: identidade, instructions, list_tools e uma chamada
//! com registry vazio (resposta válida, sem crash).

use rmcp::ServiceExt;
use rmcp::model::CallToolRequestParams;

#[tokio::test]
async fn rmcp_serve_list_call_roundtrip() {
    let tmp = tempfile::tempdir().unwrap();
    let (server_io, client_io) = tokio::io::duplex(65536);

    let registry = tmp.path().join("registry");
    let cwd = tmp.path().to_path_buf();
    let server = tokio::spawn(async move {
        let service = cartoengram_mcp::server::CartoServer::new(registry, cwd)
            .serve(server_io)
            .await
            .unwrap();
        let _ = service.waiting().await;
    });

    let client = ().serve(client_io).await.unwrap();

    // identidade + instructions no initialize
    let info = client.peer_info().unwrap();
    assert_eq!(info.server_info.name, "cartoengram");
    assert!(
        info.instructions
            .as_deref()
            .unwrap()
            .contains("cartoengram")
    );

    // list_tools contém as tools do servidor real com schema
    let tools = client.list_all_tools().await.unwrap();
    assert!(tools.iter().any(|t| t.name == "query"));
    assert!(tools.iter().any(|t| t.name == "list_repos"));
    assert!(tools.iter().any(|t| t.name == "cypher"));

    // registry vazio → list_repos responde válido (repos: []), sem crash
    let res = client
        .call_tool(CallToolRequestParams::new("list_repos"))
        .await
        .unwrap();
    let text = format!("{res:?}");
    assert!(
        text.contains("\\\"total\\\": 0") || text.contains("\"total\": 0"),
        "{text}"
    );

    let _ = client.cancel().await;
    server.abort();
}
