//! Handler rmcp do servidor: registro das tools (spec §5), next-step hints e
//! identidade. Resources/prompts entram nos Tasks 6-7.

use std::path::PathBuf;
use std::sync::Arc;

use rmcp::{
    ServerHandler,
    handler::server::{
        router::{prompt::PromptRouter, tool::ToolRouter},
        wrapper::Parameters,
    },
    model::{
        CallToolResult, ContentBlock, Implementation, ListResourceTemplatesResult,
        ListResourcesResult, PaginatedRequestParams, PromptMessage, ReadResourceRequestParams,
        ReadResourceResult, Resource, ResourceContents, ResourceTemplate, Role, ServerCapabilities,
        ServerInfo,
    },
    prompt, prompt_handler, prompt_router, schemars,
    service::{RequestContext, RoleServer},
    tool, tool_handler, tool_router,
};

use crate::repos::RepoManager;
use crate::resources;
use crate::tools;

#[derive(Clone)]
pub struct CartoServer {
    mgr: Arc<RepoManager>,
    #[expect(dead_code, reason = "a macro tool_handler acessa este campo")]
    tool_router: ToolRouter<Self>,
    #[expect(dead_code, reason = "a macro prompt_handler acessa este campo")]
    prompt_router: PromptRouter<Self>,
}

/// Hints de próximo passo (padrão do oráculo; SP6 destravou
/// processes/clusters nos payloads e resources).
fn next_step_hint(tool: &str, repo: Option<&str>) -> String {
    let repo_param = repo.map(|r| format!(", repo: \"{r}\"")).unwrap_or_default();
    let body = match tool {
        "list_repos" => "READ cartoengram://repo/{name}/context for any repo above to get its \
             overview and staleness. If pagination.hasMore is true, call list_repos \
             again with offset = pagination.nextOffset."
            .to_string(),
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
        "trace" => {
            format!("To inspect any hop in depth, use context({{uid: \"<hop uid>\"{repo_param}}}).")
        }
        "impact" => "Review depth-1 items first (WILL BREAK), then depth 2-3 for indirect effects."
            .to_string(),
        "detect_changes" => format!(
            "Use context({{uid: \"<uid>\"{repo_param}}}) on the changed symbols with most \
             callers; if staleness.isStale, re-run `cartoengram analyze` first."
        ),
        "route_map" => format!(
            "Use impact({{target: \"<handler symbol>\", direction: \"upstream\"{repo_param}}}) \
             on a route handler to see its full blast radius."
        ),
        "tool_map" => format!(
            "Use context({{name: \"<handler>\"{repo_param}}}) on a tool handler to see its \
             categorized references."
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
            prompt_router: Self::prompt_router(),
        }
    }

    #[tool(
        description = "Analyze the blast radius of changing a code symbol — BFS over the \
        knowledge graph by depth. direction: 'upstream' (what depends on this — who breaks) \
        or 'downstream' (what this depends on). Returns risk (LOW ≤3 direct / MEDIUM 4-9 / \
        HIGH ≥10), summary, byDepthCounts and byDepth (per-depth pages of symbols with the \
        edge they were reached via; omitted with summaryOnly:true). relationTypes defaults \
        to CALLS,IMPORTS,EXTENDS,IMPLEMENTS. Callgraph mode only (no PDG). Also returns \
        affected_processes (execution flows touched, with the shallowest atDepth). \
        AFTER THIS: review depth-1 items first (WILL BREAK)."
    )]
    async fn impact(
        &self,
        Parameters(args): Parameters<tools::impact::ImpactArgs>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let repo = args.repo.clone();
        to_result(
            "impact",
            repo.as_deref(),
            tools::impact::run(&self.mgr, args).await,
        )
    }

    #[tool(
        description = "Analyze uncommitted git changes and find affected symbols. Maps git \
        diff hunks (scope: unstaged default | staged | all | compare + base_ref) to indexed \
        symbols by span overlap, then attaches each symbol's direct CALLS callers. The \
        payload ALWAYS carries staleness (index commit vs HEAD) — with a stale index the \
        hunk→symbol mapping is approximate; re-run `cartoengram analyze`. Also returns \
        affected_processes (execution flows touched by the changed symbols). \
        AFTER THIS: use context() on high-risk changed symbols."
    )]
    async fn detect_changes(
        &self,
        Parameters(args): Parameters<tools::detect_changes::DetectChangesArgs>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let repo = args.repo.clone();
        to_result(
            "detect_changes",
            repo.as_deref(),
            tools::detect_changes::run(&self.mgr, args).await,
        )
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
        to_result(
            "list_repos",
            None,
            tools::list_repos::run(&self.mgr, args).await,
        )
    }

    #[tool(
        description = "HYBRID search over the code knowledge graph: BM25 (keyword, \
        code-aware tokenization) + semantic embeddings (arctic-embed-xs) merged by \
        Reciprocal Rank Fusion (K=60). Returns ranked symbols with `sources` \
        ('bm25'/'semantic'), RRF `score` and `semanticDistance`. If the index has no \
        embeddings, degrades to BM25-only with an actionable note (run `cartoengram \
        analyze --embeddings`). The FIRST hybrid query of the process loads the \
        embedding model (~1-2s). Also returns processes[] — execution flows whose \
        steps intersect the hits, ranked by summed RRF score (top 5, with \
        matchedSymbols); task_context/goal are accepted for schema parity and \
        currently ignored (no context re-ranking). \
        AFTER THIS: use context() on a symbol for its 360-degree view."
    )]
    async fn query(
        &self,
        Parameters(args): Parameters<tools::query::QueryArgs>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let repo = args.repo.clone();
        to_result(
            "query",
            repo.as_deref(),
            tools::query::run(&self.mgr, args).await,
        )
    }

    #[tool(
        description = "360-degree view of a single code symbol: categorized incoming/outgoing \
        references (calls, imports, extends, implements, has_method, has_property, accesses, \
        method_overrides, method_implements, other) with confidence, plus counts and \
        processes[] (execution flows the symbol participates in, with its step). \
        Ambiguous names return ranked candidates (never a silent pick) — use `uid` for \
        zero-ambiguity lookup, or narrow with `file_path`/`kind`. Unknown names return \
        found:false with suggestions. \
        AFTER THIS: use impact() if planning changes."
    )]
    async fn context(
        &self,
        Parameters(args): Parameters<tools::context::ContextArgs>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let repo = args.repo.clone();
        to_result(
            "context",
            repo.as_deref(),
            tools::context::run(&self.mgr, args).await,
        )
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
        to_result(
            "trace",
            repo.as_deref(),
            tools::trace::run(&self.mgr, args).await,
        )
    }

    #[tool(
        description = "Show API route mappings: which files fetch which endpoints and which \
        handler files serve them. Returns route entries {id, url, method (HTTP verb, '*' for \
        method-agnostic, or null for filesystem routes), filePath, consumers (files with \
        FETCHES edges, fetchCount when >1) and processes (execution flows entered via this \
        route)}. A single match collapses to the object itself; multiple return \
        {routes, total}. Response shapes and middleware chains are NOT extracted (out of \
        scope in this version). Filter with `route` (URL substring). \
        AFTER THIS: use impact() on a route handler for the blast radius."
    )]
    async fn route_map(
        &self,
        Parameters(args): Parameters<tools::route_map::RouteMapArgs>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let repo = args.repo.clone();
        to_result(
            "route_map",
            repo.as_deref(),
            tools::route_map::run(&self.mgr, args).await,
        )
    }

    #[tool(
        description = "Show MCP/RPC tool definitions: which tools are defined, where they \
        are handled, and their descriptions. Detects @mcp.tool/@app.tool/@server.tool \
        (Python), #[tool(description = ...)] rmcp attributes (Rust) and *tool* TS files \
        with inputSchema. Returns {tools: [{name, description, filePath, handler? (symbol \
        that implements it), processes (execution flows entered via this tool)}], total}. \
        Filter with `tool` (name substring). \
        AFTER THIS: use context() on a tool handler for its references."
    )]
    async fn tool_map(
        &self,
        Parameters(args): Parameters<tools::tool_map::ToolMapArgs>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let repo = args.repo.clone();
        to_result(
            "tool_map",
            repo.as_deref(),
            tools::tool_map::run(&self.mgr, args).await,
        )
    }

    #[tool(
        description = "Execute a raw Cypher query against the code knowledge graph. \
        READ cartoengram://repo/{name}/schema first for tables/relationships. \
        All edges live in a single CodeRelation table with a `type` property \
        (CALLS, IMPORTS, EXTENDS, IMPLEMENTS, HAS_METHOD, MEMBER_OF, STEP_IN_PROCESS, \
        HANDLES_ROUTE, HANDLES_TOOL, FETCHES, ENTRY_POINT_OF, ...); node tables carry \
        id/name/filePath/startLine/endLine/content. Community/Process are populated \
        (Leiden clusters + execution flows) and Route/Tool too (API surface: routes, \
        MCP tools, consumers). Filter relationship \
        type with an inline pattern ({type: 'X'}), never `r.type IN [...]` in WHERE. \
        The connection is read-only: writes are rejected. OUTPUT: {markdown, row_count}."
    )]
    async fn cypher(
        &self,
        Parameters(args): Parameters<tools::cypher::CypherArgs>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let repo = args.repo.clone();
        to_result(
            "cypher",
            repo.as_deref(),
            tools::cypher::run(&self.mgr, args).await,
        )
    }
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct DetectImpactPromptArgs {
    /// What to analyze: unstaged (default), staged, all, or compare.
    #[serde(default)]
    pub scope: Option<String>,
    /// Branch/commit for compare scope (e.g. 'main').
    #[serde(default)]
    pub base_ref: Option<String>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct GenerateMapPromptArgs {
    /// Repository name (omit if only one indexed).
    #[serde(default)]
    pub repo: Option<String>,
}

#[prompt_router]
impl CartoServer {
    #[prompt(
        description = "Analyze the impact of your current changes before committing. Guides \
        through change detection, per-symbol context and blast radius, ending in a risk report."
    )]
    async fn detect_impact(
        &self,
        Parameters(args): Parameters<DetectImpactPromptArgs>,
    ) -> Vec<PromptMessage> {
        let scope = args.scope.as_deref().unwrap_or("all");
        let base_ref = args
            .base_ref
            .as_deref()
            .map(|b| format!(", base_ref: \"{b}\""))
            .unwrap_or_default();
        vec![PromptMessage::new_text(
            Role::User,
            format!(
                "Analyze the impact of my current code changes before committing.\n\n\
                 Follow these steps:\n\
                 1. Run `detect_changes({{scope: \"{scope}\"{base_ref}}})` to find changed \
                 symbols and their direct callers (mind the staleness field — re-index if stale)\n\
                 2. For each changed symbol with callers, run `context({{uid: \"<uid>\"}})` \
                 to see its full categorized reference graph\n\
                 3. For high-risk items (many callers), run `impact({{target_uid: \"<uid>\", \
                 direction: \"upstream\"}})` for the full blast radius\n\
                 4. Summarize: changes, affected symbols, risk level, recommended actions\n\n\
                 Present the analysis as a clear risk report."
            ),
        )]
    }

    #[prompt(
        description = "Generate architecture documentation from the knowledge graph. Creates \
        a codebase overview with execution flows and mermaid diagrams."
    )]
    async fn generate_map(
        &self,
        Parameters(args): Parameters<GenerateMapPromptArgs>,
    ) -> Vec<PromptMessage> {
        let repo = args.repo.as_deref().unwrap_or("{name}");
        vec![PromptMessage::new_text(
            Role::User,
            format!(
                "Generate architecture documentation for this codebase using the knowledge \
                 graph.\n\n\
                 Follow these steps:\n\
                 1. READ `cartoengram://repo/{repo}/context` for codebase stats\n\
                 2. READ `cartoengram://repo/{repo}/clusters` to see all functional areas\n\
                 3. READ `cartoengram://repo/{repo}/processes` to see all execution flows\n\
                 4. For the top 5 most important processes, READ \
                 `cartoengram://repo/{repo}/process/{{name}}` for step-by-step traces\n\
                 5. Generate a mermaid architecture diagram showing the major areas and \
                 their connections\n\
                 6. Write an ARCHITECTURE.md file with: overview, functional areas, key \
                 execution flows, and the mermaid diagram"
            ),
        )]
    }
}

#[tool_handler]
#[prompt_handler]
impl ServerHandler for CartoServer {
    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, rmcp::ErrorData> {
        let mut result = ListResourcesResult::default();
        result.resources = vec![
            Resource::new(resources::URI_REPOS, "All Indexed Repositories")
                .with_description(
                    "List of all indexed repos with stats. Read this first to discover repos.",
                )
                .with_mime_type("text/yaml"),
            Resource::new(resources::URI_SETUP, "cartoengram Setup Content")
                .with_description("AGENTS.md-style content for all indexed repos (onboarding).")
                .with_mime_type("text/markdown"),
        ];
        Ok(result)
    }

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, rmcp::ErrorData> {
        let mut result = ListResourceTemplatesResult::default();
        result.resource_templates = vec![
            {
                let mut t =
                    ResourceTemplate::new("cartoengram://repo/{name}/context", "Repo Overview");
                t.description =
                    Some("Codebase stats, staleness check and available tools/resources".into());
                t.mime_type = Some("text/yaml".into());
                t
            },
            {
                let mut t =
                    ResourceTemplate::new("cartoengram://repo/{name}/schema", "Graph Schema");
                t.description = Some("Node/edge schema for Cypher queries".into());
                t.mime_type = Some("text/yaml".into());
                t
            },
            {
                let mut t =
                    ResourceTemplate::new("cartoengram://repo/{name}/clusters", "Functional Areas");
                t.description = Some("All auto-detected functional areas (Leiden clusters)".into());
                t.mime_type = Some("text/yaml".into());
                t
            },
            {
                let mut t =
                    ResourceTemplate::new("cartoengram://repo/{name}/processes", "Execution Flows");
                t.description = Some("All detected execution flows (processes)".into());
                t.mime_type = Some("text/yaml".into());
                t
            },
            {
                let mut t = ResourceTemplate::new(
                    "cartoengram://repo/{name}/cluster/{clusterName}",
                    "Cluster Detail",
                );
                t.description = Some("Module details with member symbols".into());
                t.mime_type = Some("text/yaml".into());
                t
            },
            {
                let mut t = ResourceTemplate::new(
                    "cartoengram://repo/{name}/process/{processName}",
                    "Process Detail",
                );
                t.description = Some("Step-by-step execution flow trace".into());
                t.mime_type = Some("text/yaml".into());
                t
            },
        ];
        Ok(result)
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResult, rmcp::ErrorData> {
        // Paridade com o oráculo: falha vira TEXTO de erro no contents (o
        // agente lê a mensagem acionável), nunca crash de protocolo.
        let (text, mime) = match resources::read(&self.mgr, &request.uri).await {
            Ok(text) => {
                let mime = if request.uri == resources::URI_SETUP {
                    "text/markdown"
                } else {
                    "text/yaml"
                };
                (text, mime)
            }
            Err(e) => (format!("error: {e:#}"), "text/plain"),
        };
        Ok(ReadResourceResult::new(vec![
            ResourceContents::text(text, request.uri).with_mime_type(mime),
        ]))
    }

    fn get_info(&self) -> ServerInfo {
        let mut info = ServerInfo::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_prompts()
                .enable_resources()
                .build(),
        )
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
