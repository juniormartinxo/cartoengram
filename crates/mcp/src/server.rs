//! Handler rmcp do servidor: registro das tools (spec §5), next-step hints e
//! identidade. Resources/prompts entram nos Tasks 6-7.

use std::path::PathBuf;
use std::sync::Arc;

use rmcp::{
    ServerHandler,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerInfo},
    tool, tool_handler, tool_router,
};

use crate::repos::RepoManager;
use crate::tools;

#[derive(Clone)]
pub struct CartoServer {
    mgr: Arc<RepoManager>,
    #[expect(dead_code, reason = "a macro tool_handler acessa este campo")]
    tool_router: ToolRouter<Self>,
}

/// Hints de próximo passo (padrão do oráculo, adaptados: nada de
/// processes/clusters até M5).
fn next_step_hint(tool: &str, repo: Option<&str>) -> String {
    let repo_param = repo
        .map(|r| format!(", repo: \"{r}\""))
        .unwrap_or_default();
    let body = match tool {
        "list_repos" => {
            "READ cartoengram://repo/{name}/context for any repo above to get its \
             overview and staleness. If pagination.hasMore is true, call list_repos \
             again with offset = pagination.nextOffset."
                .to_string()
        }
        "query" => format!(
            "To understand a symbol in depth, use context({{name: \"<symbol_name>\"{repo_param}}}) \
             to see its categorized references."
        ),
        "cypher" => format!(
            "To explore a result symbol, use context({{name: \"<name>\"{repo_param}}}). \
             For the graph schema, READ cartoengram://repo/{{name}}/schema."
        ),
        "context" => format!(
            "If planning changes, use impact({{target: \"<name>\", direction: \"upstream\"{repo_param}}}) \
             to check the blast radius."
        ),
        "trace" => format!(
            "To inspect any hop in depth, use context({{uid: \"<hop uid>\"{repo_param}}})."
        ),
        _ => String::new(),
    };
    if body.is_empty() {
        String::new()
    } else {
        format!("\n\n---\n**Next:** {body}")
    }
}

/// Payload JSON pretty + hint; `Err` de domínio vira resultado `is_error` com
/// mensagem acionável (cadeia de contexts do anyhow via `{:#}`).
fn to_result(
    tool: &str,
    repo: Option<&str>,
    out: anyhow::Result<serde_json::Value>,
) -> Result<CallToolResult, rmcp::ErrorData> {
    match out {
        Ok(v) => {
            let payload = serde_json::to_string_pretty(&v)
                .unwrap_or_else(|e| format!("{{\"error\": \"serialização: {e}\"}}"));
            let hint = next_step_hint(tool, repo);
            Ok(CallToolResult::success(vec![ContentBlock::text(format!(
                "{payload}{hint}"
            ))]))
        }
        Err(e) => Ok(CallToolResult::error(vec![ContentBlock::text(format!(
            "Error: {e:#}"
        ))])),
    }
}

#[tool_router]
impl CartoServer {
    pub fn new(registry_dir: PathBuf, cwd: PathBuf) -> Self {
        Self {
            mgr: Arc::new(RepoManager::new(registry_dir, cwd)),
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        description = "List indexed repositories available to cartoengram (paginated). \
        Returns a page of repos — name, path, indexedAt, lastCommit, stats — plus a \
        pagination object {total, limit, offset, returned, hasMore, nextOffset}. \
        When more than one repo is indexed, pass the `repo` parameter on the other tools. \
        AFTER THIS: READ cartoengram://repo/{name}/context for the repo you want."
    )]
    async fn list_repos(
        &self,
        Parameters(args): Parameters<tools::list_repos::ListReposArgs>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        to_result("list_repos", None, tools::list_repos::run(&self.mgr, args).await)
    }

    #[tool(
        description = "Search the code knowledge graph for symbols by name. \
        DEGRADED CONTRACT (SP4): lexical name match only (exact > prefix > substring, \
        case-insensitive) returning ranked symbols — NOT processes; hybrid BM25+vector \
        search lands in M4 under this same tool name. \
        AFTER THIS: use context() on a symbol for its 360-degree view."
    )]
    async fn query(
        &self,
        Parameters(args): Parameters<tools::query::QueryArgs>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let repo = args.repo.clone();
        to_result("query", repo.as_deref(), tools::query::run(&self.mgr, args).await)
    }

    #[tool(
        description = "360-degree view of a single code symbol: categorized incoming/outgoing \
        references (calls, imports, extends, implements, has_method, has_property, accesses, \
        method_overrides, method_implements, other) with confidence, plus counts. \
        Ambiguous names return ranked candidates (never a silent pick) — use `uid` for \
        zero-ambiguity lookup, or narrow with `file_path`/`kind`. Unknown names return \
        found:false with suggestions. Process participation arrives with M5. \
        AFTER THIS: use impact() if planning changes."
    )]
    async fn context(
        &self,
        Parameters(args): Parameters<tools::context::ContextArgs>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let repo = args.repo.clone();
        to_result("context", repo.as_deref(), tools::context::run(&self.mgr, args).await)
    }

    #[tool(
        description = "Find the shortest directed path between two symbols over CALLS and \
        HAS_METHOD edges. Answers 'how does A reach B?' in one call: ordered hops with \
        file:line plus an aligned edges[] with type and confidence. When no path exists, \
        reports the furthest reachable node (and truncated:true if the traversal cap was \
        hit). Both endpoints are required in v1 (cross-repo destination traces are out of \
        scope). Ambiguous endpoints return candidates tagged with which:'from'|'to'."
    )]
    async fn trace(
        &self,
        Parameters(args): Parameters<tools::trace::TraceArgs>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let repo = args.repo.clone();
        to_result("trace", repo.as_deref(), tools::trace::run(&self.mgr, args).await)
    }

    #[tool(
        description = "Execute a raw Cypher query against the code knowledge graph. \
        READ cartoengram://repo/{name}/schema first for tables/relationships. \
        All edges live in a single CodeRelation table with a `type` property \
        (CALLS, IMPORTS, EXTENDS, IMPLEMENTS, HAS_METHOD, ...); node tables carry \
        id/name/filePath/startLine/endLine/content. Community/Process/Route/Tool \
        tables exist in the DDL but are EMPTY until M5. The connection is read-only: \
        writes are rejected. OUTPUT: {markdown, row_count}."
    )]
    async fn cypher(
        &self,
        Parameters(args): Parameters<tools::cypher::CypherArgs>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let repo = args.repo.clone();
        to_result("cypher", repo.as_deref(), tools::cypher::run(&self.mgr, args).await)
    }
}

#[tool_handler]
impl ServerHandler for CartoServer {
    fn get_info(&self) -> ServerInfo {
        let mut info = ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions(
                "cartoengram: code knowledge graph server (Rust successor of GitNexus). \
                 Indexes are built with `cartoengram analyze` and read here. \
                 Start with list_repos, then READ cartoengram://repo/{name}/context. \
                 Use query→context→impact for code understanding; cypher for raw graph access.",
            );
        // `Implementation` é non_exhaustive: mutar campos de um valor base.
        let mut imp = Implementation::from_build_env();
        imp.name = "cartoengram".into();
        imp.version = env!("CARGO_PKG_VERSION").into();
        info.server_info = imp;
        info
    }
}
