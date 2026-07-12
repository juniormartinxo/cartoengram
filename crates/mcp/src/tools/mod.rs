//! Tools do servidor MCP — um módulo por tool (spec §5). Cada `run` devolve
//! `anyhow::Result<serde_json::Value>`; o server.rs serializa (JSON pretty),
//! anexa o next-step hint e mapeia `Err` para resultado `is_error`.

pub mod context;
pub mod cypher;
pub mod detect_changes;
pub mod impact;
pub mod list_repos;
pub mod query;
pub mod resolve;
pub mod route_map;
pub mod tool_map;
pub mod trace;

/// Valida um inteiro num range fechado — REJEITA fora do range (não clampa),
/// paridade com o oráculo (`list_repos` #2119).
pub(crate) fn require_range(name: &str, v: u32, min: u32, max: u32) -> anyhow::Result<u32> {
    if v < min || v > max {
        anyhow::bail!("{name} must be between {min} and {max}, got {v}");
    }
    Ok(v)
}
