//! Servidor MCP (stdio) sobre os índices `.cartoengram/`.
//!
//! Único crate do workspace com runtime async (tokio); a API pública consumida
//! pelo CLI é síncrona (`run_stdio_server` cria o runtime internamente).
//!
//! stdout é o canal JSON-RPC do protocolo: nenhum caminho deste crate pode
//! escrever em stdout — avisos e logs vão para stderr.

pub mod repos;
pub mod server;
pub mod staleness;

use rmcp::ServiceExt;

/// Serve o MCP em stdio até o cliente desconectar (stdin fechado) ou cancelar.
pub fn run_stdio_server() -> anyhow::Result<()> {
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async {
        let service = server::CartoServer::new_for_test()
            .serve(rmcp::transport::stdio())
            .await?;
        service.waiting().await?;
        Ok(())
    })
}
