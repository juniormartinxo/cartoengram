//! Ponte síncrona CLI → tools MCP (SP8).
//!
//! Mesmo contrato de `run_stdio_server`: o runtime tokio nasce e morre aqui
//! dentro, a API que o crate `cli` consome é 100% síncrona. Cada função só
//! delega para o `tools::x::run` correspondente — o payload é o MESMO `Value`
//! que o servidor MCP serializa, byte a byte, sem envelope nem hint.
//!
//! `RepoManager` é reconstruído a cada invocação (processo CLI one-shot; sem
//! cache de engine entre comandos, ao contrário do servidor de vida longa).

use crate::repos::RepoManager;
use std::future::Future;
use std::path::PathBuf;

pub use crate::tools::context::ContextArgs;
pub use crate::tools::cypher::CypherArgs;
pub use crate::tools::detect_changes::DetectChangesArgs;
pub use crate::tools::impact::ImpactArgs;
pub use crate::tools::trace::TraceArgs;

/// Runtime efêmero + `RepoManager` novo, e roda o future do tool até o fim.
fn run_sync<F, Fut>(registry_dir: PathBuf, cwd: PathBuf, f: F) -> anyhow::Result<serde_json::Value>
where
    F: FnOnce(RepoManager) -> Fut,
    Fut: Future<Output = anyhow::Result<serde_json::Value>>,
{
    // Processo one-shot com um único `block_on`: o runtime multi-thread
    // (workers = nproc) do `Runtime::new()` não tem nada para paralelizar.
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    rt.block_on(async move { f(RepoManager::new(registry_dir, cwd)).await })
}

/// Devolve o mesmo `Value` da tool MCP `context`; propaga qualquer erro do
/// resolve/query (repo não resolvido, args inválidos, falha do engine).
pub fn context(
    registry_dir: PathBuf,
    cwd: PathBuf,
    args: ContextArgs,
) -> anyhow::Result<serde_json::Value> {
    run_sync(registry_dir, cwd, |mgr| async move {
        crate::tools::context::run(&mgr, args).await
    })
}

/// Devolve o mesmo `Value` da tool MCP `impact`; propaga qualquer erro do
/// resolve/BFS (repo não resolvido, args inválidos, falha do engine).
pub fn impact(
    registry_dir: PathBuf,
    cwd: PathBuf,
    args: ImpactArgs,
) -> anyhow::Result<serde_json::Value> {
    run_sync(registry_dir, cwd, |mgr| async move {
        crate::tools::impact::run(&mgr, args).await
    })
}

/// Devolve o mesmo `Value` da tool MCP `trace`; propaga qualquer erro do
/// resolve/busca de caminho (repo não resolvido, args inválidos, falha do
/// engine).
pub fn trace(
    registry_dir: PathBuf,
    cwd: PathBuf,
    args: TraceArgs,
) -> anyhow::Result<serde_json::Value> {
    run_sync(registry_dir, cwd, |mgr| async move {
        crate::tools::trace::run(&mgr, args).await
    })
}

/// Devolve o mesmo `Value` da tool MCP `cypher` (`{ markdown, row_count }`);
/// propaga qualquer erro do engine, incluindo rejeição de escrita pela
/// conexão read-only.
pub fn cypher(
    registry_dir: PathBuf,
    cwd: PathBuf,
    args: CypherArgs,
) -> anyhow::Result<serde_json::Value> {
    run_sync(registry_dir, cwd, |mgr| async move {
        crate::tools::cypher::run(&mgr, args).await
    })
}

/// Devolve o mesmo `Value` da tool MCP `detect_changes`; propaga qualquer
/// erro do diff/resolve (repo não resolvido, `scope` inválido, falha do git).
pub fn detect_changes(
    registry_dir: PathBuf,
    cwd: PathBuf,
    args: DetectChangesArgs,
) -> anyhow::Result<serde_json::Value> {
    run_sync(registry_dir, cwd, |mgr| async move {
        crate::tools::detect_changes::run(&mgr, args).await
    })
}
