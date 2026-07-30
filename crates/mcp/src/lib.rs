//! Servidor MCP (stdio) sobre os índices `.cartoengram/`.
//!
//! Único crate do workspace com runtime async (tokio); a API pública consumida
//! pelo CLI é síncrona (`run_stdio_server` cria o runtime internamente).
//!
//! stdout é o canal JSON-RPC do protocolo: nenhum caminho deste crate pode
//! escrever em stdout — avisos e logs vão para stderr.

pub mod cli_bridge;
pub mod repos;
pub mod resources;
pub mod server;
pub mod staleness;
mod tools;

use rmcp::ServiceExt;

/// Serve o MCP em stdio até o cliente desconectar (stdin fechado) ou cancelar.
/// Registry global via `CARTOENGRAM_HOME`/`~/.cartoengram`; o cwd do processo
/// participa da resolução de repo (spec §6).
pub fn run_stdio_server() -> anyhow::Result<()> {
    let registry = cartoengram_store::registry_dir();
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async {
        let service = server::CartoServer::new(registry, cwd)
            .serve(rmcp::transport::stdio())
            .await?;
        service.waiting().await?;
        Ok(())
    })
}
