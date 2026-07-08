use crate::languages::Lang;
use crate::scan::ScannedFile;
use cartoengram_graph::NodeLabel;
use rayon::prelude::*;
use std::panic::{AssertUnwindSafe, catch_unwind};
use streaming_iterator::StreamingIterator;
use tree_sitter::{Node as TsNode, Parser, QueryCursor};

#[derive(Clone, Debug, PartialEq)]
pub struct DefFact {
    pub label: NodeLabel,
    pub name: String,
    pub start_line: u32,
    pub end_line: u32,
    pub exported: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CallFact {
    pub callee: String,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct FileFacts {
    pub rel_path: String,
    pub lang: Lang,
    pub loc: u32,
    pub defs: Vec<DefFact>,
    pub calls: Vec<CallFact>,
    pub syntax_errors: bool,
}

#[derive(Debug, Default)]
pub struct ParseOutput {
    pub facts: Vec<FileFacts>,
    pub skipped_non_utf8: u32,
    pub skipped_minified: u32,
    pub files_failed: u32,
    pub files_with_syntax_errors: u32,
}

/// Limite de comprimento de linha usado para detectar assets vendorizados
/// minificados. Achado do SP-Bench: `zellij-client/assets/xterm.js` é um
/// bundle JS minificado de ~290KB numa única linha; o parser extraía ~604
/// "métodos" dessa linha, cada um herdando o arquivo inteiro como `content`
/// no CSV de persistência (~190MB), estourando o buffer pool do lbug no
/// persist — ver `docs/superpowers/specs/2026-07-07-sp-benchmark-aceitacao.md`.
const MAX_LINE_LEN: usize = 5_000;

/// `true` se alguma linha de `source` exceder `MAX_LINE_LEN` — sinal de
/// asset vendorizado/minificado, não de código-fonte legível.
pub(crate) fn is_minified(source: &str) -> bool {
    source.lines().any(|l| l.len() > MAX_LINE_LEN)
}

fn refine_label(lang: Lang, label: NodeLabel, node: TsNode) -> NodeLabel {
    if label != NodeLabel::Function {
        return label;
    }
    let (class_kind, func_kind) = match lang {
        Lang::Python => ("class_definition", "function_definition"),
        Lang::Rust => ("impl_item", "function_item"),
        _ => return label,
    };
    let mut cur = node.parent();
    while let Some(p) = cur {
        if p.kind() == class_kind {
            return NodeLabel::Method;
        }
        if p.kind() == func_kind {
            return NodeLabel::Function;
        }
        cur = p.parent();
    }
    label
}

fn is_exported(lang: Lang, node: TsNode, name: &str) -> bool {
    match lang {
        Lang::Python => !name.starts_with('_'),
        Lang::Rust => {
            let mut cursor = node.walk();
            let has_vis = node
                .named_children(&mut cursor)
                .any(|c| c.kind() == "visibility_modifier");
            has_vis
        }
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => {
            let mut cur = node.parent();
            for _ in 0..4 {
                let Some(p) = cur else { return false };
                if p.kind() == "export_statement" {
                    return true;
                }
                cur = p.parent();
            }
            false
        }
    }
}

/// Extrai fatos de um arquivo. Nunca entra em pânico por conteúdo — árvore com
/// `ERROR` nodes é processada normalmente e apenas flagueada (spec §8).
pub fn extract_facts(parser: &mut Parser, lang: Lang, rel_path: &str, source: &str) -> FileFacts {
    let bundle = lang.bundle();
    parser
        .set_language(&bundle.language)
        .expect("grammar embutida sempre compatível");
    let loc = source.lines().count() as u32;
    let mut defs = Vec::new();
    let mut calls = Vec::new();
    let Some(tree) = parser.parse(source.as_bytes(), None) else {
        return FileFacts {
            rel_path: rel_path.to_string(),
            lang,
            loc,
            defs,
            calls,
            syntax_errors: true,
        };
    };
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&bundle.query, tree.root_node(), source.as_bytes());
    while let Some(m) = matches.next() {
        let mut def: Option<(NodeLabel, TsNode)> = None;
        let mut name_node: Option<TsNode> = None;
        let mut call_node: Option<TsNode> = None;
        for cap in m.captures {
            if let Some(&(_, label)) = bundle.def_caps.iter().find(|&&(idx, _)| idx == cap.index) {
                def = Some((label, cap.node));
            } else if cap.index == bundle.cap_name {
                name_node = Some(cap.node);
            } else if Some(cap.index) == bundle.cap_call {
                call_node = Some(cap.node);
            }
        }
        if let (Some((label, dnode)), Some(nnode)) = (def, name_node) {
            let name = source[nnode.byte_range()].to_string();
            let label = refine_label(lang, label, dnode);
            let exported = is_exported(lang, dnode, &name);
            defs.push(DefFact {
                label,
                name,
                start_line: dnode.start_position().row as u32 + 1,
                end_line: dnode.end_position().row as u32 + 1,
                exported,
            });
        } else if let Some(cnode) = call_node {
            calls.push(CallFact {
                callee: source[cnode.byte_range()].to_string(),
                line: cnode.start_position().row as u32 + 1,
            });
        }
    }
    defs.sort_by(|a, b| (a.start_line, a.name.as_str()).cmp(&(b.start_line, b.name.as_str())));
    calls.sort_by(|a, b| (a.line, a.callee.as_str()).cmp(&(b.line, b.callee.as_str())));
    FileFacts {
        rel_path: rel_path.to_string(),
        lang,
        loc,
        defs,
        calls,
        syntax_errors: tree.root_node().has_error(),
    }
}

#[derive(Debug)]
enum FileResult {
    Ok(FileFacts),
    NonUtf8,
    Minified,
    Failed(String),
}

fn process_one(parser: &mut Parser, file: &ScannedFile) -> FileResult {
    let Ok(bytes) = std::fs::read(&file.abs_path) else {
        return FileResult::Failed(file.rel_path.clone());
    };
    let Ok(source) = String::from_utf8(bytes) else {
        return FileResult::NonUtf8;
    };
    if is_minified(&source) {
        return FileResult::Minified;
    }
    FileResult::Ok(extract_facts(parser, file.lang, &file.rel_path, &source))
}

/// Parse paralelo: um `Parser` por thread, `catch_unwind` por arquivo
/// (patologia nunca derruba o analyze — spec §8). Ordem de `files` preservada.
pub fn parse_files(files: &[ScannedFile], threads: Option<usize>) -> ParseOutput {
    let run = || {
        files
            .par_iter()
            .map_init(Parser::new, |parser, file| {
                catch_unwind(AssertUnwindSafe(|| process_one(parser, file)))
                    .unwrap_or_else(|_| FileResult::Failed(file.rel_path.clone()))
            })
            .collect::<Vec<FileResult>>()
    };
    let results = match threads {
        Some(n) => rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .build()
            .expect("thread pool")
            .install(run),
        None => run(),
    };
    let mut out = ParseOutput::default();
    for r in results {
        match r {
            FileResult::Ok(f) => {
                if f.syntax_errors {
                    out.files_with_syntax_errors += 1;
                }
                out.facts.push(f);
            }
            FileResult::NonUtf8 => out.skipped_non_utf8 += 1,
            FileResult::Minified => out.skipped_minified += 1,
            FileResult::Failed(rel_path) => {
                eprintln!("cartoengram: falha ao processar {rel_path}");
                out.files_failed += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cartoengram_graph::NodeLabel;

    fn facts(lang: Lang, src: &str) -> FileFacts {
        let mut parser = tree_sitter::Parser::new();
        extract_facts(&mut parser, lang, "test-file", src)
    }

    #[test]
    fn python_defs_methods_and_privacy() {
        let f = facts(
            Lang::Python,
            "def top(x):\n    return helper(x)\n\nclass Greeter:\n    def greet(self):\n        return top(1)\n\ndef _private():\n    pass\n",
        );
        let d: Vec<(&str, NodeLabel, bool)> = f
            .defs
            .iter()
            .map(|d| (d.name.as_str(), d.label, d.exported))
            .collect();
        assert_eq!(
            d,
            vec![
                ("top", NodeLabel::Function, true),
                ("Greeter", NodeLabel::Class, true),
                ("greet", NodeLabel::Method, true),
                ("_private", NodeLabel::Function, false),
            ]
        );
        let c: Vec<(&str, u32)> = f
            .calls
            .iter()
            .map(|c| (c.callee.as_str(), c.line))
            .collect();
        assert_eq!(c, vec![("helper", 2), ("top", 6)]);
        assert!(!f.syntax_errors);
        assert_eq!(f.loc, 9);
    }

    #[test]
    fn typescript_exports_methods_arrows() {
        let f = facts(
            Lang::TypeScript,
            "export function greet(name: string): string {\n  return decorate(name);\n}\n\nfunction decorate(s: string): string {\n  return s;\n}\n\nexport class Registry {\n  register(fn: () => void): void {\n    fn();\n  }\n}\n\nexport const shout = (s: string) => decorate(s);\n",
        );
        let d: Vec<(&str, NodeLabel, bool)> = f
            .defs
            .iter()
            .map(|d| (d.name.as_str(), d.label, d.exported))
            .collect();
        assert_eq!(
            d,
            vec![
                ("greet", NodeLabel::Function, true),
                ("decorate", NodeLabel::Function, false),
                ("Registry", NodeLabel::Class, true),
                ("register", NodeLabel::Method, true),
                ("shout", NodeLabel::Function, true),
            ]
        );
        let c: Vec<(&str, u32)> = f
            .calls
            .iter()
            .map(|c| (c.callee.as_str(), c.line))
            .collect();
        assert_eq!(c, vec![("decorate", 2), ("fn", 11), ("decorate", 15)]);
    }

    #[test]
    fn tsx_component() {
        let f = facts(
            Lang::Tsx,
            "export function Button({ label }: { label: string }) {\n  return <button>{label}</button>;\n}\n",
        );
        assert_eq!(f.defs.len(), 1);
        assert_eq!(f.defs[0].name, "Button");
        assert_eq!(f.defs[0].label, NodeLabel::Function);
        assert!(f.defs[0].exported);
        assert!(!f.syntax_errors);
    }

    #[test]
    fn javascript_member_calls() {
        let f = facts(
            Lang::JavaScript,
            "class App {\n  run() {\n    return format(\"go\");\n  }\n}\n\nfunction format(s) {\n  return s + \"!\";\n}\n\nconst boot = () => new App().run();\n",
        );
        let d: Vec<(&str, NodeLabel, bool)> = f
            .defs
            .iter()
            .map(|d| (d.name.as_str(), d.label, d.exported))
            .collect();
        assert_eq!(
            d,
            vec![
                ("App", NodeLabel::Class, false),
                ("run", NodeLabel::Method, false),
                ("format", NodeLabel::Function, false),
                ("boot", NodeLabel::Function, false),
            ]
        );
        let c: Vec<(&str, u32)> = f
            .calls
            .iter()
            .map(|c| (c.callee.as_str(), c.line))
            .collect();
        assert_eq!(c, vec![("format", 3), ("run", 11)]);
    }

    #[test]
    fn rust_impl_methods_pub_and_macros_ignored() {
        let f = facts(
            Lang::Rust,
            "pub struct Engine {\n    count: u32,\n}\n\nimpl Engine {\n    pub fn tick(&mut self) {\n        self.count += 1;\n        log(self.count);\n    }\n}\n\nfn log(n: u32) {\n    println!(\"tick {n}\");\n}\n\npub fn main() {\n    let mut e = Engine { count: 0 };\n    e.tick();\n}\n",
        );
        let d: Vec<(&str, NodeLabel, bool)> = f
            .defs
            .iter()
            .map(|d| (d.name.as_str(), d.label, d.exported))
            .collect();
        assert_eq!(
            d,
            vec![
                ("Engine", NodeLabel::Struct, true),
                ("tick", NodeLabel::Method, true),
                ("log", NodeLabel::Function, false),
                ("main", NodeLabel::Function, true),
            ]
        );
        let c: Vec<(&str, u32)> = f
            .calls
            .iter()
            .map(|c| (c.callee.as_str(), c.line))
            .collect();
        assert_eq!(c, vec![("log", 8), ("tick", 18)]);
    }

    #[test]
    fn syntax_errors_flagged_not_fatal() {
        let f = facts(Lang::Python, "def broken(:\n    pass\n");
        assert!(f.syntax_errors);
    }

    #[test]
    fn is_minified_flags_giant_single_line() {
        let giant = "x".repeat(MAX_LINE_LEN + 1);
        assert!(is_minified(&giant));
    }

    #[test]
    fn is_minified_false_for_normal_code() {
        let normal = "fn top() {\n    helper();\n}\n";
        assert!(!is_minified(normal));
    }

    #[test]
    fn is_minified_false_right_at_boundary() {
        let boundary = "x".repeat(MAX_LINE_LEN);
        assert!(!is_minified(&boundary));
    }

    #[test]
    fn minified_file_skips_facts_without_panic() {
        let mut parser = tree_sitter::Parser::new();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bundle.js");
        std::fs::write(&path, "x".repeat(MAX_LINE_LEN + 1)).unwrap();
        let file = crate::scan::ScannedFile {
            rel_path: "bundle.js".to_string(),
            abs_path: path,
            lang: Lang::JavaScript,
            size: (MAX_LINE_LEN + 1) as u64,
        };
        match process_one(&mut parser, &file) {
            FileResult::Minified => {}
            other => panic!("esperava Minified, veio {other:?}"),
        }
    }
}
