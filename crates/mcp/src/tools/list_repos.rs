//! `list_repos`: registry global paginado (spec §5).

use crate::repos::RepoManager;
use rmcp::schemars;
use serde_json::json;

pub const LIST_REPOS_DEFAULT_LIMIT: u32 = 50;
pub const LIST_REPOS_MAX_LIMIT: u32 = 200;

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct ListReposArgs {
    /// Max repositories per page (default 50, 1..=200; out-of-range values are
    /// rejected, not capped).
    #[serde(default)]
    pub limit: Option<u32>,
    /// Repositories to skip before this page (default 0). Pass
    /// pagination.nextOffset from the previous response for the next page.
    #[serde(default)]
    pub offset: Option<u32>,
}

pub async fn run(mgr: &RepoManager, args: ListReposArgs) -> anyhow::Result<serde_json::Value> {
    let limit = super::require_range(
        "limit",
        args.limit.unwrap_or(LIST_REPOS_DEFAULT_LIMIT),
        1,
        LIST_REPOS_MAX_LIMIT,
    )? as usize;
    let offset = args.offset.unwrap_or(0) as usize;

    let entries = mgr.registry_entries()?;
    let total = entries.len();
    let page: Vec<serde_json::Value> = entries
        .iter()
        .skip(offset)
        .take(limit)
        .map(|e| serde_json::to_value(e).expect("IndexMeta serializa"))
        .collect();
    let returned = page.len();
    let has_more = offset + returned < total;

    Ok(json!({
        "repos": page,
        "pagination": {
            "total": total,
            "limit": limit,
            "offset": offset,
            "returned": returned,
            "hasMore": has_more,
            "nextOffset": if has_more { json!(offset + returned) } else { json!(null) },
        },
    }))
}
