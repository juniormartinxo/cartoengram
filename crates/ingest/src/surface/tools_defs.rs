//! Detecção de Tools MCP/RPC — porte da fase `tools.ts` do oráculo
//! (dedup GLOBAL por nome: tool defs de decorator primeiro, heurística TS
//! depois) + a associação decorator→definição de `parse-worker.ts:2209-2241`
//! (decorator com nome `tool` a ≤5 linhas acima do def).
//!
//! Fontes: decorator Python `@mcp.tool`/`@app.tool`/`@server.tool` (o
//! oráculo só exige nome `tool` — receiver livre); attribute Rust
//! `#[tool(description = ...)]` (extensão ADITIVA, decisão 4 do SP7 — o
//! nome é a fn decorada e a description sai do token_tree); heurística TS
//! (arquivos `*tool*` com `inputSchema`, regex name/description, cap 200).
//!
//! Divergência consciente: o fallback de description para a DOCSTRING da
//! função Python (`dec.arg || description`) fica vazio — nosso parse não
//! captura docstrings (registrado em pontos-abertos no T8).

use super::ToolRow;
use super::django::FileReader;
use crate::languages::Lang;
use crate::pipeline::FileSurface;
use hashbrown::{HashMap, HashSet};
use regex::Regex;
use std::sync::LazyLock;

/// Visão mínima de uma definição p/ associação decorator→def e handler —
/// projetada do KnowledgeGraph pelo orquestrador (T5).
#[derive(Debug, Clone)]
pub struct HandlerDef {
    pub name: String,
    pub uid: String,
    /// 1-based (convenção de DefFact/Node).
    pub start_line: u32,
}

/// Gap máximo (em linhas) entre o FIM do decorator e o INÍCIO do def
/// (MAX_DECORATOR_SCAN_LINES do oráculo).
const MAX_DECORATOR_SCAN_LINES: u32 = 5;

static TS_TOOL_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"name:\s*['"]([A-Za-z0-9_]+)['"]\s*,\s*\n?\s*description:\s*[`'"]([\s\S]*?)[`'"]"#)
        .unwrap()
});
static RUST_DESCRIPTION_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"description\s*=\s*""#).unwrap());

/// Cap de 200 do oráculo (slice(0,200)) — em chars (aprox. do UTF-16 do JS).
fn cap_200(text: &str) -> String {
    text.chars().take(200).collect()
}

/// Tools de decorator/attribute: associa cada def do arquivo aos decorators
/// `tool` que terminam a ≤5 linhas acima do início do def (mais próximo
/// primeiro, consumido uma vez — first def wins). `defs_of_file` entrega os
/// defs do arquivo ORDENADOS por start_line.
pub fn decorator_tool_defs(
    files: &[FileSurface],
    defs_of_file: &dyn Fn(&str) -> Vec<HandlerDef>,
) -> Vec<ToolRow> {
    let mut out = Vec::new();
    for file in files {
        // end_line → decorator `tool` (Map.set do oráculo: o último na
        // mesma linha vence).
        let mut tool_decorators: HashMap<u32, &crate::parse::DecoratorCapture> = HashMap::new();
        for d in &file.decorators {
            if d.name == "tool" {
                tool_decorators.insert(d.end_line, d);
            }
        }
        if tool_decorators.is_empty() {
            continue;
        }
        for def in defs_of_file(&file.rel_path) {
            let start = def.start_line;
            let lowest = start.saturating_sub(MAX_DECORATOR_SCAN_LINES).max(1);
            let mut check = start.saturating_sub(1);
            while check >= lowest && check > 0 {
                if let Some(dec) = tool_decorators.remove(&check) {
                    let description = match file.lang {
                        Lang::Rust => rust_tool_description(dec.arg.as_deref().unwrap_or("")),
                        _ => cap_200(dec.arg.as_deref().unwrap_or("")),
                    };
                    out.push(ToolRow {
                        name: def.name.clone(),
                        file_path: file.rel_path.clone(),
                        description,
                        handler_uid: Some(def.uid.clone()),
                    });
                }
                check -= 1;
            }
        }
    }
    out
}

/// Heurística TS do oráculo (tools.ts:57-84): arquivos .ts/.js com "tool"
/// no path lowercase (sem node_modules/test/__), conteúdo com `inputSchema`,
/// pares name/description por regex; description cap 200, \n→espaço, trim.
pub fn ts_heuristic_tool_defs(all_paths: &[String], read: FileReader) -> Vec<ToolRow> {
    let mut out = Vec::new();
    for path in all_paths {
        if !(path.ends_with(".ts") || path.ends_with(".js")) {
            continue;
        }
        if !path.to_lowercase().contains("tool")
            || path.contains("node_modules")
            || path.contains("test")
            || path.contains("__")
        {
            continue;
        }
        let Some(content) = read(path) else {
            continue;
        };
        if !content.contains("inputSchema") {
            continue;
        }
        for caps in TS_TOOL_PATTERN.captures_iter(&content) {
            let description = cap_200(&caps[2]).replace('\n', " ").trim().to_string();
            out.push(ToolRow {
                name: caps[1].to_string(),
                file_path: path.clone(),
                description,
                handler_uid: None,
            });
        }
    }
    out
}

/// Orquestra as duas fontes com dedup GLOBAL por nome (ordem do oráculo:
/// decorator defs primeiro, heurística TS depois — primeiro nome vence).
pub fn detect_tools(
    files: &[FileSurface],
    defs_of_file: &dyn Fn(&str) -> Vec<HandlerDef>,
    all_paths: &[String],
    read: FileReader,
) -> Vec<ToolRow> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for row in decorator_tool_defs(files, defs_of_file) {
        if seen.insert(row.name.clone()) {
            out.push(row);
        }
    }
    for row in ts_heuristic_tool_defs(all_paths, read) {
        if seen.insert(row.name.clone()) {
            out.push(row);
        }
    }
    out
}

/// Extrai a description de um token_tree cru de `#[tool(...)]` Rust:
/// `description = "..."` com unescape mínimo (aspas/backslash/n/t e a
/// CONTINUAÇÃO de linha `\<newline><ws>*` do rmcp); cap 200 chars.
pub(super) fn rust_tool_description(token_tree: &str) -> String {
    let Some(m) = RUST_DESCRIPTION_RE.find(token_tree) else {
        return String::new();
    };
    let mut result = String::new();
    let mut chars = token_tree[m.end()..].chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => break,
            '\\' => match chars.next() {
                Some('"') => result.push('"'),
                Some('\\') => result.push('\\'),
                Some('n') => result.push('\n'),
                Some('t') => result.push('\t'),
                Some('\n') => {
                    // Continuação de linha do Rust: consome o whitespace
                    // que abre a linha seguinte.
                    while chars.peek().is_some_and(|c| c.is_whitespace()) {
                        chars.next();
                    }
                }
                Some(other) => result.push(other),
                None => break,
            },
            _ => result.push(ch),
        }
    }
    cap_200(&result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::DecoratorCapture;

    fn file(rel_path: &str, lang: Lang, decorators: Vec<DecoratorCapture>) -> FileSurface {
        FileSurface {
            rel_path: rel_path.to_string(),
            lang,
            decorators,
            fetch_calls: Vec::new(),
        }
    }

    fn dec(
        name: &str,
        arg: Option<&str>,
        receiver: Option<&str>,
        end_line: u32,
    ) -> DecoratorCapture {
        DecoratorCapture {
            name: name.to_string(),
            arg: arg.map(str::to_string),
            receiver: receiver.map(str::to_string),
            line: end_line,
            end_line,
        }
    }

    fn def(name: &str, uid: &str, start_line: u32) -> HandlerDef {
        HandlerDef {
            name: name.to_string(),
            uid: uid.to_string(),
            start_line,
        }
    }

    fn tool_view(rows: &[ToolRow]) -> Vec<(&str, &str, &str, Option<&str>)> {
        rows.iter()
            .map(|t| {
                (
                    t.name.as_str(),
                    t.file_path.as_str(),
                    t.description.as_str(),
                    t.handler_uid.as_deref(),
                )
            })
            .collect()
    }

    #[test]
    fn python_tool_decorator_associates_definition() {
        // @mcp.tool() na linha 4 (end_line 4), def na linha 5 → associa;
        // gap >5 não associa; decorator não-tool ignorado.
        let files = vec![file(
            "tools.py",
            Lang::Python,
            vec![
                dec("tool", None, Some("mcp"), 4),
                dec("route", Some("/x"), Some("app"), 8),
                dec("tool", Some("faz coisa"), Some("server"), 20),
            ],
        )];
        let defs = |path: &str| -> Vec<HandlerDef> {
            assert_eq!(path, "tools.py");
            vec![
                def("do_thing", "py:do_thing", 5),
                def("handler", "py:handler", 9),
                def("far_away", "py:far_away", 30),
            ]
        };
        let rows = decorator_tool_defs(&files, &defs);
        assert_eq!(
            tool_view(&rows),
            vec![("do_thing", "tools.py", "", Some("py:do_thing"))]
        );
    }

    #[test]
    fn python_tool_decorator_arg_becomes_description() {
        let files = vec![file(
            "t.py",
            Lang::Python,
            vec![dec("tool", Some("minha descrição"), Some("mcp"), 1)],
        )];
        let defs = |_: &str| vec![def("f", "py:f", 2)];
        let rows = decorator_tool_defs(&files, &defs);
        assert_eq!(
            tool_view(&rows),
            vec![("f", "t.py", "minha descrição", Some("py:f"))]
        );
    }

    #[test]
    fn rust_tool_attribute_description_unescapes_and_associates() {
        // Forma real do rmcp (nosso server.rs): multi-linha com continuação
        // `\<newline><ws>` e aspas escapadas.
        let token_tree = "(\n        description = \"Analyze the \\\"blast radius\\\" of a change \\\n        across the graph\"\n    )";
        let files = vec![file(
            "server.rs",
            Lang::Rust,
            vec![DecoratorCapture {
                name: "tool".to_string(),
                arg: Some(token_tree.to_string()),
                receiver: None,
                line: 10,
                end_line: 13,
            }],
        )];
        let defs = |_: &str| vec![def("impact", "rs:impact", 14)];
        let rows = decorator_tool_defs(&files, &defs);
        assert_eq!(
            tool_view(&rows),
            vec![(
                "impact",
                "server.rs",
                "Analyze the \"blast radius\" of a change across the graph",
                Some("rs:impact"),
            )]
        );
    }

    #[test]
    fn rust_tool_description_caps_at_200_chars() {
        let long = format!("(description = \"{}\")", "x".repeat(300));
        assert_eq!(rust_tool_description(&long).chars().count(), 200);
        assert_eq!(rust_tool_description("(name = \"t\")"), "");
    }

    #[test]
    fn ts_heuristic_matches_oracle() {
        // Valores de referência da regex REAL do oráculo (tools.ts) via
        // node, SP7 T4: o gate de inputSchema é POR ARQUIVO (vizinho sem
        // schema ainda casa); description multi-linha vira espaço; ordem
        // name→description obrigatória.
        let tools_ts = "export const TOOLS = [\n  {\n    name: 'query_codebase',\n    description: 'Search the code graph',\n    inputSchema: { type: 'object' },\n  },\n  {\n    name: \"trace_process\",\n    description: `Multi\nline desc`,\n    inputSchema: {},\n  },\n  { name: 'no_schema_neighbor', description: 'still matches (gate é por arquivo)' },\n  { description: 'sem name antes', name: 'order_wrong' },\n];\n";
        let files: HashMap<&str, &str> = HashMap::from_iter([
            ("src/mcp/tools.ts", tools_ts),
            (
                "src/mcp/toolbox.js",
                "const x = { name: 'ignored', description: 'arquivo sem o schema-gate' };\n",
            ),
            (
                "node_modules/tool/index.ts",
                "name: 'dep', description: 'x', inputSchema: {}",
            ),
            (
                "src/tool.test.ts",
                "name: 'test', description: 'x', inputSchema: {}",
            ),
            (
                "src/__tools__/x.ts",
                "name: 'dunder', description: 'x', inputSchema: {}",
            ),
            (
                "src/other.ts",
                "name: 'no_tool_in_path', description: 'x', inputSchema: {}",
            ),
        ]);
        let all_paths: Vec<String> = vec![
            "src/mcp/tools.ts".to_string(),
            "src/mcp/toolbox.js".to_string(),
            "node_modules/tool/index.ts".to_string(),
            "src/tool.test.ts".to_string(),
            "src/__tools__/x.ts".to_string(),
            "src/other.ts".to_string(),
        ];
        let read = |p: &str| files.get(p).map(|c| c.to_string());
        let rows = ts_heuristic_tool_defs(&all_paths, &read);
        assert_eq!(
            tool_view(&rows),
            vec![
                (
                    "query_codebase",
                    "src/mcp/tools.ts",
                    "Search the code graph",
                    None
                ),
                ("trace_process", "src/mcp/tools.ts", "Multi line desc", None),
                (
                    "no_schema_neighbor",
                    "src/mcp/tools.ts",
                    "still matches (gate é por arquivo)",
                    None,
                ),
            ]
        );
    }

    #[test]
    fn detect_tools_dedups_globally_decorators_first() {
        // Mesmo nome nas duas fontes → decorator vence (ordem do oráculo).
        let files = vec![file(
            "t.py",
            Lang::Python,
            vec![dec("tool", Some("do decorator"), Some("mcp"), 1)],
        )];
        let defs = |_: &str| vec![def("query_codebase", "py:qc", 2)];
        let contents: HashMap<&str, &str> = HashMap::from_iter([(
            "tools.ts",
            "name: 'query_codebase', description: 'da heurística', inputSchema: {}",
        )]);
        let all_paths = vec!["tools.ts".to_string()];
        let read = |p: &str| contents.get(p).map(|c| c.to_string());
        let rows = detect_tools(&files, &defs, &all_paths, &read);
        assert_eq!(
            tool_view(&rows),
            vec![("query_codebase", "t.py", "do decorator", Some("py:qc"))]
        );
    }
}
