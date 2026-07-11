//! Resources MCP `cartoengram://` (spec §7): registry, setup, overview por
//! repo (com staleness) e schema do grafo — YAML/markdown gerados por linhas,
//! fiéis ao DDL do SP2 e aos tipos de aresta REALMENTE emitidos pelo ingest.

use crate::repos::RepoManager;
use crate::staleness;

pub const URI_REPOS: &str = "cartoengram://repos";
pub const URI_SETUP: &str = "cartoengram://setup";

#[derive(Debug)]
pub enum RepoResourceKind {
    Context,
    Schema,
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
         cartoengram://repo/{{name}}/context, cartoengram://repo/{{name}}/schema"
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
    let (name, kind) = rest.rsplit_once('/').ok_or_else(|| uri_error(uri))?;
    if name.is_empty() {
        return Err(uri_error(uri));
    }
    let kind = match kind {
        "context" => RepoResourceKind::Context,
        "schema" => RepoResourceKind::Schema,
        _ => return Err(uri_error(uri)),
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
            RepoResourceKind::Context => context_yaml(mgr, &name),
            RepoResourceKind::Schema => Ok(schema_yaml()),
        },
    }
}

const TOOL_LINES: &[(&str, &str)] = &[
    (
        "query",
        "Symbol search by name (lexical in SP4; hybrid lands in M4)",
    ),
    (
        "context",
        "360-degree symbol view — categorized in/out references",
    ),
    (
        "impact",
        "Blast radius by depth — what breaks if you change a symbol",
    ),
    (
        "trace",
        "Shortest directed path between two symbols (CALLS + HAS_METHOD)",
    ),
    (
        "detect_changes",
        "Git-diff impact — changed symbols + their direct callers",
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

fn context_yaml(mgr: &RepoManager, name: &str) -> anyhow::Result<String> {
    let repo = mgr.resolve(Some(name))?;
    let stale = staleness::check(&repo.repo_root, repo.meta.last_commit.as_deref());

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
        "  - Community: created in the DDL, EMPTY until M5".to_string(),
        "  - Process: created in the DDL, EMPTY until M5".to_string(),
        "  - Route: created in the DDL, EMPTY until M5".to_string(),
        "  - Tool: created in the DDL, EMPTY until M5".to_string(),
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
        "  - ACCESSES: Field read/write (reason: 'read' | 'write')".to_string(),
        "  - METHOD_OVERRIDES: MRO metadata (C3 for Python)".to_string(),
        "  - METHOD_IMPLEMENTS: Concrete method implements interface method".to_string(),
        String::new(),
        "declared_but_not_emitted_yet: \"HAS_METHOD and HAS_PROPERTY exist in the DDL but \
         the ingest does not emit them yet — zero rows on any index today\""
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
        String::new(),
        "notes: \"No PDG layers in this index. Community/Process/Route/Tool populate with M5; \
         hybrid search (FTS+vector) with M4.\""
            .to_string(),
    ]);
    lines.join("\n")
}
