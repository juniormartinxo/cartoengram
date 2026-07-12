//! Resources MCP `cartoengram://` (spec §7 SP4 + §6 SP6): registry, setup,
//! overview por repo (com staleness), schema do grafo e — desde o SP6 —
//! clusters/processes (lista e detail, formato YAML do oráculo). Lookup de
//! detail por heuristicLabel case-insensitive ou id; ambíguo lista candidatos.

use crate::repos::{RepoManager, run_query};
use crate::staleness;
use cartoengram_store::cypher_str_escape;
use std::sync::Arc;

pub const URI_REPOS: &str = "cartoengram://repos";
pub const URI_SETUP: &str = "cartoengram://setup";

#[derive(Debug)]
pub enum RepoResourceKind {
    Context,
    Schema,
    Clusters,
    Processes,
    ClusterDetail(String),
    ProcessDetail(String),
}

#[derive(Debug)]
pub enum ParsedUri {
    Repos,
    Setup,
    Repo {
        name: String,
        kind: RepoResourceKind,
    },
}

fn uri_error(uri: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "unknown resource URI '{uri}' — valid: cartoengram://repos, cartoengram://setup, \
         cartoengram://repo/{{name}}/context, cartoengram://repo/{{name}}/schema, \
         cartoengram://repo/{{name}}/clusters, cartoengram://repo/{{name}}/processes, \
         cartoengram://repo/{{name}}/cluster/{{clusterName}}, \
         cartoengram://repo/{{name}}/process/{{processName}}"
    )
}

pub fn parse_uri(uri: &str) -> anyhow::Result<ParsedUri> {
    if uri == URI_REPOS {
        return Ok(ParsedUri::Repos);
    }
    if uri == URI_SETUP {
        return Ok(ParsedUri::Setup);
    }
    let rest = uri
        .strip_prefix("cartoengram://repo/")
        .ok_or_else(|| uri_error(uri))?;
    let (name, kind_rest) = rest.split_once('/').ok_or_else(|| uri_error(uri))?;
    if name.is_empty() {
        return Err(uri_error(uri));
    }
    let kind = match kind_rest {
        "context" => RepoResourceKind::Context,
        "schema" => RepoResourceKind::Schema,
        "clusters" => RepoResourceKind::Clusters,
        "processes" => RepoResourceKind::Processes,
        other => match other.split_once('/') {
            Some(("cluster", detail)) if !detail.is_empty() => {
                RepoResourceKind::ClusterDetail(detail.to_string())
            }
            Some(("process", detail)) if !detail.is_empty() => {
                RepoResourceKind::ProcessDetail(detail.to_string())
            }
            _ => return Err(uri_error(uri)),
        },
    };
    Ok(ParsedUri::Repo {
        name: name.to_string(),
        kind,
    })
}

pub async fn read(mgr: &RepoManager, uri: &str) -> anyhow::Result<String> {
    match parse_uri(uri)? {
        ParsedUri::Repos => repos_yaml(mgr),
        ParsedUri::Setup => setup_markdown(mgr),
        ParsedUri::Repo { name, kind } => match kind {
            RepoResourceKind::Context => context_yaml(mgr, &name).await,
            RepoResourceKind::Schema => Ok(schema_yaml()),
            RepoResourceKind::Clusters => clusters_yaml(mgr, &name).await,
            RepoResourceKind::Processes => processes_yaml(mgr, &name).await,
            RepoResourceKind::ClusterDetail(detail) => {
                cluster_detail_yaml(mgr, &name, &detail).await
            }
            RepoResourceKind::ProcessDetail(detail) => {
                process_detail_yaml(mgr, &name, &detail).await
            }
        },
    }
}

const TOOL_LINES: &[(&str, &str)] = &[
    (
        "query",
        "Hybrid search (BM25 + semantic via RRF) with process grouping",
    ),
    (
        "context",
        "360-degree symbol view — categorized in/out references + process participation",
    ),
    (
        "impact",
        "Blast radius by depth — what breaks if you change a symbol, with affected processes",
    ),
    (
        "trace",
        "Shortest directed path between two symbols (CALLS + HAS_METHOD)",
    ),
    (
        "detect_changes",
        "Git-diff impact — changed symbols, their direct callers and affected processes",
    ),
    (
        "route_map",
        "API routes — handlers, fetch() consumers and the processes they enter",
    ),
    (
        "tool_map",
        "MCP/RPC tool definitions — descriptions, handlers and their processes",
    ),
    (
        "cypher",
        "Raw graph queries — read the schema resource first",
    ),
    ("list_repos", "Discover indexed repositories (paginated)"),
];

fn repos_yaml(mgr: &RepoManager) -> anyhow::Result<String> {
    let entries = mgr.registry_entries()?;
    if entries.is_empty() {
        return Ok("repos: []\n# No repositories indexed. Run: cartoengram analyze".into());
    }
    let mut lines = vec!["repos:".to_string()];
    for e in &entries {
        lines.push(format!("  - name: \"{}\"", e.name));
        lines.push(format!("    path: \"{}\"", e.path));
        lines.push(format!("    indexed: \"{}\"", e.indexed_at));
        lines.push(format!(
            "    commit: \"{}\"",
            e.last_commit
                .as_deref()
                .map(|c| c.chars().take(7).collect::<String>())
                .unwrap_or_else(|| "unknown".into())
        ));
        lines.push(format!("    files: {}", e.stats.files));
        lines.push(format!("    symbols: {}", e.stats.nodes));
        lines.push(format!("    edges: {}", e.stats.edges));
    }
    if entries.len() > 1 {
        lines.push(String::new());
        lines.push("# Multiple repos indexed. Use the repo parameter in tool calls:".into());
        lines.push(format!(
            "# query({{search_query: \"auth\", repo: \"{}\"}})",
            entries[0].name
        ));
    }
    Ok(lines.join("\n"))
}

async fn context_yaml(mgr: &RepoManager, name: &str) -> anyhow::Result<String> {
    let repo = mgr.resolve(Some(name))?;
    let stale = staleness::check(&repo.repo_root, repo.meta.last_commit.as_deref());

    // SP6: contagens de clusters/processes direto do índice
    let count = |cy: &str| run_query(Arc::clone(&repo.handle), cy.to_string());
    let clusters = count("MATCH (c:Community) RETURN COUNT(*)").await?;
    let processes = count("MATCH (p:Process) RETURN COUNT(*)").await?;
    let first = |r: &cartoengram_store::QueryRows| {
        r.rows
            .first()
            .and_then(|row| row.first())
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
    };

    let mut lines = vec![format!("project: {}", repo.name)];
    if stale.is_stale {
        if let Some(hint) = &stale.hint {
            lines.push(String::new());
            lines.push(format!("staleness: \"{hint}\""));
        }
    }
    lines.push(String::new());
    lines.push("stats:".into());
    lines.push(format!("  files: {}", repo.meta.stats.files));
    lines.push(format!("  symbols: {}", repo.meta.stats.nodes));
    lines.push(format!("  edges: {}", repo.meta.stats.edges));
    lines.push(format!("  clusters: {}", first(&clusters)));
    lines.push(format!("  processes: {}", first(&processes)));
    lines.push(String::new());
    lines.push("tools_available:".into());
    for (tool, desc) in TOOL_LINES {
        lines.push(format!("  - {tool}: {desc}"));
    }
    lines.push(String::new());
    lines.push("re_index: Run `cartoengram analyze` in the repository if data is stale".into());
    lines.push(String::new());
    lines.push("resources_available:".into());
    lines.push("  - cartoengram://repos: All indexed repositories".into());
    lines.push("  - cartoengram://setup: AGENTS.md-style onboarding content".into());
    lines.push(format!(
        "  - cartoengram://repo/{}/schema: Graph schema for Cypher",
        repo.name
    ));
    lines.push(format!(
        "  - cartoengram://repo/{}/clusters: All functional areas",
        repo.name
    ));
    lines.push(format!(
        "  - cartoengram://repo/{}/processes: All execution flows",
        repo.name
    ));
    lines.push(format!(
        "  - cartoengram://repo/{}/cluster/{{name}}: Module details",
        repo.name
    ));
    lines.push(format!(
        "  - cartoengram://repo/{}/process/{{name}}: Process trace",
        repo.name
    ));
    Ok(lines.join("\n"))
}

/// `clusters` — todas as áreas funcionais (formato do oráculo: `modules:`,
/// top 20 por symbolCount DESC, cohesion como percentual quando > 0).
async fn clusters_yaml(mgr: &RepoManager, name: &str) -> anyhow::Result<String> {
    let repo = mgr.resolve(Some(name))?;
    let rows = run_query(
        Arc::clone(&repo.handle),
        "MATCH (c:Community) RETURN c.heuristicLabel, c.cohesion, c.symbolCount \
         ORDER BY c.symbolCount DESC LIMIT 100"
            .into(),
    )
    .await?;
    if rows.rows.is_empty() {
        return Ok("modules: []\n# No functional areas detected. Run: cartoengram analyze".into());
    }
    const DISPLAY: usize = 20;
    let mut lines = vec!["modules:".to_string()];
    for row in rows.rows.iter().take(DISPLAY) {
        lines.push(format!("  - name: \"{}\"", row[0].as_str().unwrap_or("")));
        lines.push(format!("    symbols: {}", row[2].as_u64().unwrap_or(0)));
        let cohesion = row[1].as_f64().unwrap_or(0.0);
        if cohesion > 0.0 {
            lines.push(format!("    cohesion: {:.0}%", cohesion * 100.0));
        }
    }
    if rows.rows.len() > DISPLAY {
        lines.push(format!(
            "\n# Showing top {DISPLAY} of {} modules. Use the query tool for deeper search.",
            rows.rows.len()
        ));
    }
    Ok(lines.join("\n"))
}

/// `processes` — todos os fluxos de execução (formato do oráculo, top 20 por
/// stepCount DESC de um cap de 50).
async fn processes_yaml(mgr: &RepoManager, name: &str) -> anyhow::Result<String> {
    let repo = mgr.resolve(Some(name))?;
    let rows = run_query(
        Arc::clone(&repo.handle),
        "MATCH (p:Process) RETURN p.heuristicLabel, p.processType, p.stepCount \
         ORDER BY p.stepCount DESC LIMIT 50"
            .into(),
    )
    .await?;
    if rows.rows.is_empty() {
        return Ok("processes: []\n# No processes detected. Run: cartoengram analyze".into());
    }
    const DISPLAY: usize = 20;
    let mut lines = vec!["processes:".to_string()];
    for row in rows.rows.iter().take(DISPLAY) {
        lines.push(format!("  - name: \"{}\"", row[0].as_str().unwrap_or("")));
        lines.push(format!(
            "    type: {}",
            row[1].as_str().unwrap_or("unknown")
        ));
        lines.push(format!("    steps: {}", row[2].as_u64().unwrap_or(0)));
    }
    if rows.rows.len() > DISPLAY {
        lines.push(format!(
            "\n# Showing top {DISPLAY} of {} processes. Use the query tool for deeper search.",
            rows.rows.len()
        ));
    }
    Ok(lines.join("\n"))
}

/// Resolve `wanted` contra (heuristicLabel case-insensitive | id exato) das
/// rows `(id, heuristicLabel, ...)`. Erros viram TEXTO YAML (paridade com o
/// oráculo: o agente lê a mensagem acionável, nunca um crash de protocolo).
fn match_by_label<'r>(
    rows: &'r [Vec<serde_json::Value>],
    entity: &str,
    wanted: &str,
) -> Result<&'r Vec<serde_json::Value>, String> {
    let matches: Vec<&Vec<serde_json::Value>> = rows
        .iter()
        .filter(|r| {
            r[1].as_str()
                .is_some_and(|l| l.eq_ignore_ascii_case(wanted))
                || r[0].as_str() == Some(wanted)
        })
        .collect();
    match matches.len() {
        0 => Err(format!("error: {entity} '{wanted}' not found")),
        1 => Ok(matches[0]),
        _ => {
            let candidates: Vec<&str> = matches.iter().filter_map(|r| r[1].as_str()).collect();
            Err(format!(
                "error: {entity} '{wanted}' is ambiguous — candidates: {}",
                candidates.join(", ")
            ))
        }
    }
}

/// `cluster/{name}` — detail com membros (formato do oráculo; 30 buscados,
/// 20 exibidos).
async fn cluster_detail_yaml(
    mgr: &RepoManager,
    name: &str,
    wanted: &str,
) -> anyhow::Result<String> {
    let repo = mgr.resolve(Some(name))?;
    let rows = run_query(
        Arc::clone(&repo.handle),
        "MATCH (c:Community) RETURN c.id, c.heuristicLabel, c.cohesion, c.symbolCount".into(),
    )
    .await?;
    let cluster = match match_by_label(&rows.rows, "Cluster", wanted) {
        Ok(c) => c,
        Err(msg) => return Ok(msg),
    };
    let id = cluster[0].as_str().unwrap_or("");
    let members = run_query(
        Arc::clone(&repo.handle),
        format!(
            "MATCH (n)-[r:CodeRelation {{type: 'MEMBER_OF'}}]->(c:Community {{id: '{}'}}) \
             RETURN DISTINCT n.name, n.id, n.filePath LIMIT 30",
            cypher_str_escape(id)
        ),
    )
    .await?;

    let mut lines = vec![
        format!("module: \"{}\"", cluster[1].as_str().unwrap_or("")),
        format!("symbols: {}", cluster[3].as_u64().unwrap_or(0)),
    ];
    let cohesion = cluster[2].as_f64().unwrap_or(0.0);
    if cohesion > 0.0 {
        lines.push(format!("cohesion: {:.0}%", cohesion * 100.0));
    }
    if !members.rows.is_empty() {
        lines.push(String::new());
        lines.push("members:".into());
        for row in members.rows.iter().take(20) {
            let kind = row[1]
                .as_str()
                .and_then(|u| u.split(':').next())
                .unwrap_or("");
            lines.push(format!("  - name: {}", row[0].as_str().unwrap_or("")));
            lines.push(format!("    type: {kind}"));
            lines.push(format!("    file: {}", row[2].as_str().unwrap_or("")));
        }
        if members.rows.len() > 20 {
            lines.push(format!("  # ... and {} more", members.rows.len() - 20));
        }
    }
    Ok(lines.join("\n"))
}

/// `process/{name}` — detail com o trace passo a passo (formato do oráculo).
async fn process_detail_yaml(
    mgr: &RepoManager,
    name: &str,
    wanted: &str,
) -> anyhow::Result<String> {
    let repo = mgr.resolve(Some(name))?;
    let rows = run_query(
        Arc::clone(&repo.handle),
        "MATCH (p:Process) RETURN p.id, p.heuristicLabel, p.processType, p.stepCount".into(),
    )
    .await?;
    let proc = match match_by_label(&rows.rows, "Process", wanted) {
        Ok(p) => p,
        Err(msg) => return Ok(msg),
    };
    let id = proc[0].as_str().unwrap_or("");
    let steps = run_query(
        Arc::clone(&repo.handle),
        format!(
            "MATCH (n)-[r:CodeRelation {{type: 'STEP_IN_PROCESS'}}]->(p:Process {{id: '{}'}}) \
             RETURN n.name, n.filePath, r.step ORDER BY r.step",
            cypher_str_escape(id)
        ),
    )
    .await?;

    let mut lines = vec![
        format!("name: \"{}\"", proc[1].as_str().unwrap_or("")),
        format!("type: {}", proc[2].as_str().unwrap_or("unknown")),
        format!("step_count: {}", proc[3].as_u64().unwrap_or(0)),
    ];
    if !steps.rows.is_empty() {
        lines.push(String::new());
        lines.push("trace:".into());
        for row in &steps.rows {
            lines.push(format!(
                "  {}: {} ({})",
                row[2].as_u64().unwrap_or(0),
                row[0].as_str().unwrap_or(""),
                row[1].as_str().unwrap_or("")
            ));
        }
    }
    Ok(lines.join("\n"))
}

fn setup_markdown(mgr: &RepoManager) -> anyhow::Result<String> {
    let entries = mgr.registry_entries()?;
    if entries.is_empty() {
        return Ok(
            "# cartoengram\n\nNo repositories indexed. Run `cartoengram analyze` in a repository."
                .into(),
        );
    }
    let mut sections = Vec::new();
    for e in &entries {
        let mut l = vec![
            format!("# cartoengram MCP — {}", e.name),
            String::new(),
            format!(
                "This project is indexed by cartoengram as **{}** ({} symbols, {} relationships).",
                e.name, e.stats.nodes, e.stats.edges
            ),
            String::new(),
            "## Tools".into(),
            String::new(),
            "| Tool | What it gives you |".into(),
            "|------|-------------------|".into(),
        ];
        for (tool, desc) in TOOL_LINES {
            l.push(format!("| `{tool}` | {desc} |"));
        }
        l.push(String::new());
        l.push("## Resources".into());
        l.push(String::new());
        l.push(format!(
            "- `cartoengram://repo/{}/context` — Stats, staleness check",
            e.name
        ));
        l.push(format!(
            "- `cartoengram://repo/{}/clusters` — All functional areas",
            e.name
        ));
        l.push(format!(
            "- `cartoengram://repo/{}/processes` — All execution flows",
            e.name
        ));
        l.push(format!(
            "- `cartoengram://repo/{}/schema` — Graph schema for Cypher",
            e.name
        ));
        l.push("- `cartoengram://repos` — All indexed repositories".into());
        sections.push(l.join("\n"));
    }
    Ok(sections.join("\n\n---\n\n"))
}

/// Schema do grafo, FIEL ao DDL do SP2 (`cartoengram_store::NODE_TABLE_DDL`) e
/// aos tipos de aresta emitidos pelo ingest hoje — validado por teste de
/// consistência anti-drift (tests/resources.rs).
pub fn schema_yaml() -> String {
    let symbol_tables = cartoengram_store::symbol_tables();
    let mut lines = vec![
        "# cartoengram Graph Schema".into(),
        String::new(),
        "nodes:".into(),
        "  - File: Source files (id, name, filePath, content)".into(),
        "  - Folder: Directory containers (id, name, filePath)".into(),
    ];
    for t in &symbol_tables {
        let extra = match *t {
            "Method" => " (+ parameterCount, returnType)",
            "Property" => " (+ declaredType)",
            _ => "",
        };
        lines.push(format!(
            "  - {t}: id, name, filePath, startLine, endLine, content{extra}"
        ));
    }
    lines.extend([
        "  - Community: Auto-detected functional area (Leiden) — heuristicLabel, cohesion, \
         symbolCount"
            .to_string(),
        "  - Process: Execution flow trace — heuristicLabel, processType ('intra_community' \
         | 'cross_community'), stepCount, communities, entryPointId, terminalId"
            .to_string(),
        "  - Route: API route — id is the '(method, url)' identity ('GET /x' or just the \
         URL for filesystem/method-agnostic routes), name is the URL; + method ('GET'..., \
         '*' or null), handlerSymbolId"
            .to_string(),
        "  - Tool: MCP/RPC tool definition — id = name (globally deduped), description \
         (≤200 chars)"
            .to_string(),
        "  - Section: created in the DDL, EMPTY (markdown docs not parsed)".to_string(),
        String::new(),
        "relationship_table: All edges live in a single CodeRelation table — \
         properties: type (STRING), confidence (DOUBLE 0-1), reason (STRING), step (INT64)"
            .to_string(),
        String::new(),
        "relationships_emitted_today:".to_string(),
        "  - CONTAINS: Folder/File containment".to_string(),
        "  - DEFINES: File defines a symbol".to_string(),
        "  - CALLS: Function/method invocation (SP3 resolution, cross-file)".to_string(),
        "  - IMPORTS: Module imports (path-resolved)".to_string(),
        "  - EXTENDS: Class inheritance".to_string(),
        "  - IMPLEMENTS: Interface implementation".to_string(),
        "  - HAS_METHOD: Class/Struct/Interface owns a Method (span containment)".to_string(),
        "  - HAS_PROPERTY: Class/Struct/Interface owns a Property (span containment)".to_string(),
        "  - ACCESSES: Field read/write (reason: 'read' | 'write')".to_string(),
        "  - METHOD_OVERRIDES: MRO metadata (C3 for Python)".to_string(),
        "  - METHOD_IMPLEMENTS: Concrete method implements interface method".to_string(),
        "  - MEMBER_OF: Symbol belongs to a Community (confidence 1.0, reason \
         'leiden-algorithm')"
            .to_string(),
        "  - STEP_IN_PROCESS: Symbol is step N in a Process (r.step is 1-indexed, reason \
         'trace-detection')"
            .to_string(),
        "  - HANDLES_ROUTE: File serves a Route (confidence 1.0, reason = detection source: \
         'nextjs-filesystem-route' | 'expo-filesystem-route' | 'framework-route' | \
         'decorator-<name>')"
            .to_string(),
        "  - HANDLES_TOOL: Handler symbol (or File) implements a Tool (confidence 1.0, \
         reason 'tool-definition')"
            .to_string(),
        "  - FETCHES: File consumes a Route via fetch() (confidence 0.9, reason \
         'fetch-url-match', '|fetches:N' appended when the file hits N>1 routes)"
            .to_string(),
        "  - ENTRY_POINT_OF: Route/Tool enters a Process (confidence 0.85, reason \
         'route-handler-entry-point' | 'tool-handler-entry-point')"
            .to_string(),
        String::new(),
        "example_queries:".to_string(),
        "  find_callers: |".to_string(),
        "    MATCH (caller)-[:CodeRelation {type: 'CALLS'}]->(f:Function {name: \"myFunc\"})"
            .to_string(),
        "    RETURN caller.name, caller.filePath".to_string(),
        "  count_by_table: |".to_string(),
        "    MATCH (n:Function) RETURN COUNT(*)".to_string(),
        "  file_imports: |".to_string(),
        "    MATCH (a:File)-[r:CodeRelation {type: 'IMPORTS'}]->(b:File)".to_string(),
        "    RETURN a.filePath, b.filePath".to_string(),
        "  find_community_members: |".to_string(),
        "    MATCH (s)-[:CodeRelation {type: 'MEMBER_OF'}]->(c:Community)".to_string(),
        "    WHERE c.heuristicLabel = \"Auth\"".to_string(),
        "    RETURN s.name".to_string(),
        "  trace_process: |".to_string(),
        "    MATCH (s)-[r:CodeRelation {type: 'STEP_IN_PROCESS'}]->(p:Process)".to_string(),
        "    WHERE p.heuristicLabel = \"LoginFlow\"".to_string(),
        "    RETURN s.name, r.step ORDER BY r.step".to_string(),
        "  route_consumers: |".to_string(),
        "    MATCH (f:File)-[r:CodeRelation {type: 'FETCHES'}]->(rt:Route)".to_string(),
        "    RETURN f.filePath, rt.name, rt.method".to_string(),
        String::new(),
        "notes: \"No PDG layers in this index. Response shapes/middleware are not \
         extracted (route_map documents the omission). \
         IMPORTANT for raw Cypher: filter relationship type with an inline pattern \
         ({type: 'X'}) — never `r.type IN [...]` in WHERE (engine bug corrupts bindings).\""
            .to_string(),
    ]);
    lines.join("\n")
}
