//! Spike fail-fast (spec §9): valida a API do rmcp 2.2.0 assumida pelos Tasks 4-7.
//!
//! Servidor `CartoServer` servido num transporte in-process (par de
//! `tokio::io::duplex`), client `()` (ClientHandler default do rmcp).

use rmcp::ServiceExt;

#[tokio::test]
async fn rmcp_serve_list_call_roundtrip() {
    let (server_io, client_io) = tokio::io::duplex(65536);

    let server = tokio::spawn(async move {
        let service = cartoengram_mcp::server::CartoServer::new_for_test()
            .serve(server_io)
            .await
            .unwrap();
        let _ = service.waiting().await;
    });

    let client = ().serve(client_io).await.unwrap();

    // identidade + instructions no initialize
    let info = client.peer_info().unwrap();
    assert_eq!(info.server_info.name, "cartoengram");

    // list_tools contém ping com schema
    let tools = client.list_all_tools().await.unwrap();
    assert!(tools.iter().any(|t| t.name == "ping"));

    // call_tool
    let res = client
        .call_tool(rmcp::model::CallToolRequestParams::new("ping"))
        .await
        .unwrap();
    let text = format!("{res:?}");
    assert!(text.contains("pong"), "{text}");

    let _ = client.cancel().await;
    server.abort();
}
