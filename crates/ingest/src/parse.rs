use crate::languages::Lang;
use crate::scan::ScannedFile;
use cartoengram_graph::NodeLabel;
use rayon::prelude::*;
use std::panic::{AssertUnwindSafe, catch_unwind};
use streaming_iterator::StreamingIterator;
use tree_sitter::{Node as TsNode, Parser, QueryCursor};

/// Categoria de import. `name`/`alias` em `ImportedName` seguem a convenção:
/// `name` é o símbolo como conhecido pelo módulo-fonte (ou o próprio módulo,
/// p/ `Namespace`/`SideEffect`/wildcard); `alias` é o binding local quando
/// difere (renomeação via `as`). Nem toda variante materializa `names`
/// (`Wildcard`/`DynamicResolved`/`DynamicUnresolved`/`SideEffect` deixam
/// `names` vazio — o "nome" ali é o `source`, não um símbolo específico).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportKind {
    Named,
    Alias,
    Namespace,
    Reexport,
    Wildcard,
    DynamicResolved,
    DynamicUnresolved,
    SideEffect,
}

/// Um nome importado (com alias opcional) dentro de um `ImportFact`.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportedName {
    pub name: String,
    pub alias: Option<String>,
}

/// Um import bruto de um arquivo-fonte, capturado via query tree-sitter +
/// decomposição em `parse.rs` (SP3 Task 2) para as 5 linguagens. Path
/// resolution e materialização de bindings ficam para tasks futuras (5-6) —
/// aqui `source`/`names`/`kind` são só o texto cru do import, sem resolver
/// para qual arquivo/símbolo apontam.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportFact {
    pub kind: ImportKind,
    /// Texto cru do módulo/caminho referenciado (ex.: `"./mod"`, `"os"`).
    pub source: String,
    pub names: Vec<ImportedName>,
    pub line: u32,
}

/// Categoria de um `RefSite`: chamada, leitura ou escrita de um identificador.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefKind {
    Call,
    Read,
    Write,
}

/// Um ponto de referência a um identificador (call/read/write) num arquivo.
/// Substitui `CallFact` do SP1 com campos adicionais para resolução futura
/// (receiver, aridade, range de bytes) — nesta task só `Call` é produzido,
/// com `receiver: None` e `arg_count: None` sempre (captura real é Task 3).
#[derive(Clone, Debug, PartialEq)]
pub struct RefSite {
    pub kind: RefKind,
    /// Identificador referenciado (último segmento, ex.: `m` em `obj.m()`).
    pub name: String,
    /// Texto cru do receiver (`self`, `models.User`, `foo()`); `None` p/ free calls.
    pub receiver: Option<String>,
    /// Aridade do call site; `None` p/ `Read`/`Write` (e p/ `Call` nesta task).
    pub arg_count: Option<u8>,
    pub line: u32,
    pub start_byte: u32,
    pub end_byte: u32,
}

/// Placeholder — Task 4 completa a definição (`kind: ScopeKind`,
/// `start_byte`, `end_byte`). Nesta task `FileFacts.scopes` é sempre vazio;
/// nenhuma captura de escopos ainda.
#[derive(Clone, Debug, PartialEq)]
pub struct ScopeFact {}

#[derive(Clone, Debug, PartialEq)]
pub struct DefFact {
    pub label: NodeLabel,
    pub name: String,
    pub start_line: u32,
    pub end_line: u32,
    pub exported: bool,
    /// Aridade de Function/Method/Constructor; `None` p/ outros labels.
    pub arg_count: Option<u8>,
    pub start_byte: u32,
    pub end_byte: u32,
    /// Nomes crus de superclasses/interfaces/traits; vazio p/ não-classe e,
    /// nesta task, também vazio p/ classes (captura real é Task 3).
    pub heritage: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct FileFacts {
    pub rel_path: String,
    pub lang: Lang,
    pub loc: u32,
    pub defs: Vec<DefFact>,
    pub refs: Vec<RefSite>,
    /// Imports crus do arquivo, um `ImportFact` por statement/`use` (ou por
    /// nome decomposto — ver `decompose_import`), ordenados por linha.
    pub imports: Vec<ImportFact>,
    /// Sempre vazio nesta task (captura real é Task 4).
    pub scopes: Vec<ScopeFact>,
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

/// Aridade de um node de definição, a partir do campo `parameters` já
/// presente na subárvore capturada pela query existente (nenhuma query
/// nova). Cobre o caso de arrow function via `variable_declarator`
/// (TS/JS: `const shout = (s) => ...`) buscando `parameters` no node do
/// campo `value`. `None` quando o node não tem lista de parâmetros
/// (classes, structs, interfaces, etc.).
fn def_arg_count(dnode: TsNode) -> Option<u8> {
    let params = dnode.child_by_field_name("parameters").or_else(|| {
        dnode
            .child_by_field_name("value")
            .and_then(|v| v.child_by_field_name("parameters"))
    })?;
    Some(params.named_child_count().min(u8::MAX as usize) as u8)
}

/// Decompõe o node âncora capturado por `@import.stmt` (um statement de
/// import/use, ou uma call de import dinâmico) em zero ou mais
/// `ImportFact`. Ponto único de despacho por linguagem — cada helper
/// abaixo só entende os `node.kind()` que sua própria query produz.
/// Nunca entra em pânico: nós inesperados (inclusive dentro de árvores com
/// `ERROR`) resultam em `Vec::new()` para aquele match, nunca em `unwrap`.
fn decompose_import(lang: Lang, node: TsNode, source: &str) -> Vec<ImportFact> {
    match lang {
        Lang::Python => python_import_facts(node, source),
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => ts_js_import_facts(node, source),
        Lang::Rust => rust_import_facts(node, source),
    }
}

/// Python: `import_statement` (`import a, b as c`), `import_from_statement`
/// (`from m import a, b as c` / `from m import *`), e a call
/// `importlib.import_module(...)` (âncora dedicada na query, filtrada por
/// `#eq?` — ver `PY_QUERY`).
fn python_import_facts(node: TsNode, source: &str) -> Vec<ImportFact> {
    let line = node.start_position().row as u32 + 1;
    let text = |n: TsNode| source[n.byte_range()].to_string();
    match node.kind() {
        "import_statement" => {
            // Cada item de `import a, b as c` é seu próprio módulo/fonte —
            // decompõe em uma ImportFact por item (campo `name` cobre só os
            // itens, nunca outra coisa — ver gramática de `_import_list`).
            let mut cursor = node.walk();
            node.children_by_field_name("name", &mut cursor)
                .filter_map(|child| match child.kind() {
                    "aliased_import" => {
                        let dotted = child.child_by_field_name("name")?;
                        let alias = child.child_by_field_name("alias")?;
                        let dotted_text = text(dotted);
                        Some(ImportFact {
                            kind: ImportKind::Namespace,
                            source: dotted_text.clone(),
                            names: vec![ImportedName {
                                name: dotted_text,
                                alias: Some(text(alias)),
                            }],
                            line,
                        })
                    }
                    "dotted_name" => {
                        let t = text(child);
                        Some(ImportFact {
                            kind: ImportKind::Namespace,
                            source: t.clone(),
                            names: vec![ImportedName {
                                name: t,
                                alias: None,
                            }],
                            line,
                        })
                    }
                    _ => None,
                })
                .collect()
        }
        "import_from_statement" => {
            let module_text = node
                .child_by_field_name("module_name")
                .map(text)
                .unwrap_or_default();
            let mut wcursor = node.walk();
            let has_wildcard = node
                .named_children(&mut wcursor)
                .any(|c| c.kind() == "wildcard_import");
            if has_wildcard {
                return vec![ImportFact {
                    kind: ImportKind::Wildcard,
                    source: module_text,
                    names: Vec::new(),
                    line,
                }];
            }
            // Todos os nomes de um `from m import a, b as c` compartilham a
            // mesma fonte — uma única ImportFact com vários ImportedName
            // (diferente do `import a, b as c` acima).
            let mut cursor = node.walk();
            let names: Vec<ImportedName> = node
                .children_by_field_name("name", &mut cursor)
                .filter_map(|child| match child.kind() {
                    "aliased_import" => {
                        let dotted = child.child_by_field_name("name")?;
                        let alias = child.child_by_field_name("alias")?;
                        Some(ImportedName {
                            name: text(dotted),
                            alias: Some(text(alias)),
                        })
                    }
                    "dotted_name" => Some(ImportedName {
                        name: text(child),
                        alias: None,
                    }),
                    _ => None,
                })
                .collect();
            vec![ImportFact {
                kind: ImportKind::Named,
                source: module_text,
                names,
                line,
            }]
        }
        "call" => {
            // `importlib.import_module(<arg>)` — sempre DynamicUnresolved,
            // mesmo quando `<arg>` é um literal (mirror do oráculo: python
            // nunca resolve dynamic import estaticamente). `source` é o
            // texto cru do primeiro argumento, p/ diagnóstico.
            let arg_text = node
                .child_by_field_name("arguments")
                .and_then(|args| {
                    let mut c = args.walk();
                    args.named_children(&mut c).next()
                })
                .map(text)
                .unwrap_or_default();
            vec![ImportFact {
                kind: ImportKind::DynamicUnresolved,
                source: arg_text,
                names: Vec::new(),
                line,
            }]
        }
        _ => Vec::new(),
    }
}

/// Primeiro filho nomeado de `n` cujo `kind()` é `kind`, ou `None`. Função
/// (não closure) para que o elision de lifetimes amarre o retorno ao
/// tempo de vida de `n` sem anotação explícita.
fn find_named_child<'a>(n: TsNode<'a>, kind: &str) -> Option<TsNode<'a>> {
    let mut c = n.walk();
    n.named_children(&mut c).find(|ch| ch.kind() == kind)
}

/// TypeScript/Tsx/JavaScript compartilham as mesmas formas de node p/
/// import/export/dynamic-import (a gramática TS estende a base da JS sem
/// alterar essas regras — ver exploração em SP3 Task 2).
fn ts_js_import_facts(node: TsNode, source: &str) -> Vec<ImportFact> {
    let line = node.start_position().row as u32 + 1;
    let text = |n: TsNode| source[n.byte_range()].to_string();
    let strip_quotes = |raw: String| -> String {
        let bytes = raw.as_bytes();
        if bytes.len() >= 2 && matches!(bytes[0], b'\'' | b'"' | b'`') {
            raw[1..raw.len() - 1].to_string()
        } else {
            raw
        }
    };
    match node.kind() {
        "import_statement" => {
            let src_text = node
                .child_by_field_name("source")
                .map(|n| strip_quotes(text(n)))
                .unwrap_or_default();
            let Some(clause) = find_named_child(node, "import_clause") else {
                // `import './polyfill'` — sem clause, só efeito colateral.
                return vec![ImportFact {
                    kind: ImportKind::SideEffect,
                    source: src_text,
                    names: Vec::new(),
                    line,
                }];
            };
            let mut kind = ImportKind::Named;
            let mut names = Vec::new();
            let mut cursor = clause.walk();
            for child in clause.named_children(&mut cursor) {
                match child.kind() {
                    "identifier" => {
                        // Default import: nome interno é sempre "default",
                        // o identificador local é o alias (convenção do
                        // oráculo — ver clarificação do controlador).
                        names.push(ImportedName {
                            name: "default".to_string(),
                            alias: Some(text(child)),
                        });
                    }
                    "namespace_import" => {
                        kind = ImportKind::Namespace;
                        let mut nc = child.walk();
                        if let Some(ident) = child.named_children(&mut nc).next() {
                            names.push(ImportedName {
                                name: src_text.clone(),
                                alias: Some(text(ident)),
                            });
                        }
                    }
                    "named_imports" => {
                        let mut sc = child.walk();
                        for spec in child.named_children(&mut sc) {
                            if spec.kind() != "import_specifier" {
                                continue;
                            }
                            let Some(name_node) = spec.child_by_field_name("name") else {
                                continue;
                            };
                            let alias = spec.child_by_field_name("alias").map(text);
                            names.push(ImportedName {
                                name: text(name_node),
                                alias,
                            });
                        }
                    }
                    _ => {}
                }
            }
            vec![ImportFact {
                kind,
                source: src_text,
                names,
                line,
            }]
        }
        "export_statement" => {
            let Some(src_node) = node.child_by_field_name("source") else {
                // `export function foo() {}` / `export class X {}` — export
                // de declaração local, não referencia módulo externo.
                return Vec::new();
            };
            let src_text = strip_quotes(text(src_node));
            if let Some(ns_export) = find_named_child(node, "namespace_export") {
                // `export * as ns from './m'` — node dedicado
                // (`namespace_export`), distinto de `export_clause`.
                // Espelha `import * as ns` (mesma convenção: name = source,
                // alias = identificador local) — achado em revisão da
                // Task 2 (antes caía no braço "sem export_clause" abaixo e
                // virava Wildcard puro, perdendo o alias).
                let mut nc = ns_export.walk();
                let alias_text = ns_export.named_children(&mut nc).next().map(text);
                let names = match alias_text {
                    Some(a) => vec![ImportedName {
                        name: src_text.clone(),
                        alias: Some(a),
                    }],
                    None => Vec::new(),
                };
                return vec![ImportFact {
                    kind: ImportKind::Namespace,
                    source: src_text,
                    names,
                    line,
                }];
            }
            let Some(clause) = find_named_child(node, "export_clause") else {
                // `export * from './m'` — sem export_clause: wildcard puro
                // (vocabulário do oráculo não distingue reexport aqui).
                return vec![ImportFact {
                    kind: ImportKind::Wildcard,
                    source: src_text,
                    names: Vec::new(),
                    line,
                }];
            };
            let mut cursor = clause.walk();
            let names: Vec<ImportedName> = clause
                .named_children(&mut cursor)
                .filter_map(|spec| {
                    if spec.kind() != "export_specifier" {
                        return None;
                    }
                    let name_node = spec.child_by_field_name("name")?;
                    let alias = spec.child_by_field_name("alias").map(text);
                    Some(ImportedName {
                        name: text(name_node),
                        alias,
                    })
                })
                .collect();
            vec![ImportFact {
                kind: ImportKind::Reexport,
                source: src_text,
                names,
                line,
            }]
        }
        "call_expression" => {
            // `import('./feat')` / `import(expr)` — resolved só quando o
            // 1º argumento é um literal de string (spec: dynamic-resolved
            // exige alvo estático; expressões ficam unresolved).
            let arg = node.child_by_field_name("arguments").and_then(|args| {
                let mut c = args.walk();
                args.named_children(&mut c).next()
            });
            match arg {
                Some(n) if n.kind() == "string" => vec![ImportFact {
                    kind: ImportKind::DynamicResolved,
                    source: strip_quotes(text(n)),
                    names: Vec::new(),
                    line,
                }],
                Some(n) => vec![ImportFact {
                    kind: ImportKind::DynamicUnresolved,
                    source: text(n),
                    names: Vec::new(),
                    line,
                }],
                None => Vec::new(),
            }
        }
        _ => Vec::new(),
    }
}

/// Rust: `use_declaration` — o único node que a query de import ancora.
/// `pub use ...` vira Reexport incondicionalmente (override no fim),
/// independente da forma do `_use_clause` interno.
fn rust_import_facts(use_decl: TsNode, source: &str) -> Vec<ImportFact> {
    let line = use_decl.start_position().row as u32 + 1;
    let mut vcursor = use_decl.walk();
    let is_reexport = use_decl
        .named_children(&mut vcursor)
        .any(|c| c.kind() == "visibility_modifier");
    let Some(argument) = use_decl.child_by_field_name("argument") else {
        return Vec::new();
    };
    let mut facts = rust_use_arg_facts(argument, source, line, "");
    if is_reexport {
        for f in &mut facts {
            f.kind = ImportKind::Reexport;
        }
    }
    facts
}

/// Combina o prefixo já resolvido por um `scoped_use_list` envolvente
/// (`outer_source`) com o path próprio de um item interno (`inner`, `Some`
/// só quando o item também é um `scoped_identifier`/`use_as_clause` com
/// `path` — caso de `use a::{b::X}`, onde o item `b::X` tem seu próprio
/// `path` field `b`). Sem isso, um `outer_source` não-vazio era descartado
/// silenciosamente sempre que o item tinha path próprio (bug real, achado
/// em revisão da Task 2): `use a::{b::X}` virava `source: "b"` em vez de
/// `"a::b"`. Quando `outer_source` está vazio (nível superior de um
/// `use_declaration`, fora de qualquer lista), o path do próprio item já é
/// o caminho completo e vence sozinho.
fn join_rust_source(outer_source: &str, inner: Option<String>) -> String {
    match (outer_source.is_empty(), inner) {
        (true, Some(p)) => p,
        (true, None) => String::new(),
        (false, Some(p)) => format!("{outer_source}::{p}"),
        (false, None) => outer_source.to_string(),
    }
}

/// `outer_source`: prefixo de caminho já resolvido por um `scoped_use_list`
/// envolvente (para itens de `use a::{B, C}`); string vazia no nível
/// superior de um `use_declaration`.
fn rust_use_arg_facts(
    node: TsNode,
    source: &str,
    line: u32,
    outer_source: &str,
) -> Vec<ImportFact> {
    let text = |n: TsNode| source[n.byte_range()].to_string();
    match node.kind() {
        "scoped_identifier" => {
            let path = node.child_by_field_name("path");
            let name = node.child_by_field_name("name");
            let Some(name) = name else { return Vec::new() };
            let src = join_rust_source(outer_source, path.map(text));
            vec![ImportFact {
                kind: ImportKind::Named,
                source: src,
                names: vec![ImportedName {
                    name: text(name),
                    alias: None,
                }],
                line,
            }]
        }
        "identifier" | "self" | "super" | "crate" => vec![ImportFact {
            kind: ImportKind::Named,
            source: outer_source.to_string(),
            names: vec![ImportedName {
                name: text(node),
                alias: None,
            }],
            line,
        }],
        "use_as_clause" => {
            let Some(path) = node.child_by_field_name("path") else {
                return Vec::new();
            };
            let Some(alias) = node.child_by_field_name("alias") else {
                return Vec::new();
            };
            let (src, name_text) = if path.kind() == "scoped_identifier" {
                let p = path.child_by_field_name("path");
                match path.child_by_field_name("name") {
                    Some(n) => (join_rust_source(outer_source, p.map(text)), text(n)),
                    None => (outer_source.to_string(), text(path)),
                }
            } else {
                (outer_source.to_string(), text(path))
            };
            vec![ImportFact {
                kind: ImportKind::Alias,
                source: src,
                names: vec![ImportedName {
                    name: name_text,
                    alias: Some(text(alias)),
                }],
                line,
            }]
        }
        "scoped_use_list" => {
            let prefix = node
                .child_by_field_name("path")
                .map(text)
                .unwrap_or_else(|| outer_source.to_string());
            let Some(list) = node.child_by_field_name("list") else {
                return Vec::new();
            };
            let mut cursor = list.walk();
            list.named_children(&mut cursor)
                .flat_map(|item| rust_use_arg_facts(item, source, line, &prefix))
                .collect()
        }
        "use_wildcard" => {
            let mut cursor = node.walk();
            let path_text = node
                .named_children(&mut cursor)
                .next()
                .map(text)
                .unwrap_or_else(|| outer_source.to_string());
            vec![ImportFact {
                kind: ImportKind::Wildcard,
                source: path_text,
                names: Vec::new(),
                line,
            }]
        }
        _ => Vec::new(),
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
    let mut refs = Vec::new();
    let mut imports = Vec::new();
    let Some(tree) = parser.parse(source.as_bytes(), None) else {
        return FileFacts {
            rel_path: rel_path.to_string(),
            lang,
            loc,
            defs,
            refs,
            imports: Vec::new(),
            scopes: Vec::new(),
            syntax_errors: true,
        };
    };
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&bundle.query, tree.root_node(), source.as_bytes());
    while let Some(m) = matches.next() {
        let mut def: Option<(NodeLabel, TsNode)> = None;
        let mut name_node: Option<TsNode> = None;
        let mut call_node: Option<TsNode> = None;
        let mut import_node: Option<TsNode> = None;
        for cap in m.captures {
            if let Some(&(_, label)) = bundle.def_caps.iter().find(|&&(idx, _)| idx == cap.index) {
                def = Some((label, cap.node));
            } else if cap.index == bundle.cap_name {
                name_node = Some(cap.node);
            } else if Some(cap.index) == bundle.cap_call {
                call_node = Some(cap.node);
            } else if Some(cap.index) == bundle.cap_import {
                import_node = Some(cap.node);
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
                arg_count: def_arg_count(dnode),
                start_byte: dnode.start_byte() as u32,
                end_byte: dnode.end_byte() as u32,
                heritage: Vec::new(),
            });
        } else if let Some(cnode) = call_node {
            refs.push(RefSite {
                kind: RefKind::Call,
                name: source[cnode.byte_range()].to_string(),
                receiver: None,
                arg_count: None,
                line: cnode.start_position().row as u32 + 1,
                start_byte: cnode.start_byte() as u32,
                end_byte: cnode.end_byte() as u32,
            });
        } else if let Some(inode) = import_node {
            imports.extend(decompose_import(lang, inode, source));
        }
    }
    defs.sort_by(|a, b| (a.start_line, a.name.as_str()).cmp(&(b.start_line, b.name.as_str())));
    refs.sort_by(|a, b| (a.line, a.name.as_str()).cmp(&(b.line, b.name.as_str())));
    imports.sort_by_key(|f| f.line);
    FileFacts {
        rel_path: rel_path.to_string(),
        lang,
        loc,
        defs,
        refs,
        imports,
        scopes: Vec::new(),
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
        let c: Vec<(&str, u32)> = f.refs.iter().map(|c| (c.name.as_str(), c.line)).collect();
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
        let c: Vec<(&str, u32)> = f.refs.iter().map(|c| (c.name.as_str(), c.line)).collect();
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
        let c: Vec<(&str, u32)> = f.refs.iter().map(|c| (c.name.as_str(), c.line)).collect();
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
        let c: Vec<(&str, u32)> = f.refs.iter().map(|c| (c.name.as_str(), c.line)).collect();
        assert_eq!(c, vec![("log", 8), ("tick", 18)]);
    }

    #[test]
    fn syntax_errors_flagged_not_fatal() {
        let f = facts(Lang::Python, "def broken(:\n    pass\n");
        assert!(f.syntax_errors);
    }

    // --- SP3 Task 1: construção/roundtrip dos tipos novos ---

    #[test]
    fn import_fact_construction_and_equality() {
        let a = ImportFact {
            kind: ImportKind::Named,
            source: "./mod".to_string(),
            names: vec![
                ImportedName {
                    name: "A".to_string(),
                    alias: None,
                },
                ImportedName {
                    name: "B".to_string(),
                    alias: Some("C".to_string()),
                },
            ],
            line: 3,
        };
        let b = a.clone();
        assert_eq!(a, b);
        assert_eq!(a.names[1].alias.as_deref(), Some("C"));
        assert_eq!(a.names[0].alias, None);
    }

    #[test]
    fn import_kind_variants_are_distinct() {
        let all = [
            ImportKind::Named,
            ImportKind::Alias,
            ImportKind::Namespace,
            ImportKind::Reexport,
            ImportKind::Wildcard,
            ImportKind::DynamicResolved,
            ImportKind::DynamicUnresolved,
            ImportKind::SideEffect,
        ];
        for (i, a) in all.iter().enumerate() {
            for (j, b) in all.iter().enumerate() {
                assert_eq!(i == j, a == b, "{a:?} vs {b:?}");
            }
        }
    }

    #[test]
    fn ref_site_construction_and_equality() {
        let a = RefSite {
            kind: RefKind::Write,
            name: "count".to_string(),
            receiver: Some("this".to_string()),
            arg_count: None,
            line: 10,
            start_byte: 5,
            end_byte: 9,
        };
        let b = a.clone();
        assert_eq!(a, b);
        assert_eq!(a.kind, RefKind::Write);
        assert_ne!(a.kind, RefKind::Read);
        assert_ne!(a.kind, RefKind::Call);
    }

    #[test]
    fn file_facts_imports_and_scopes_start_empty() {
        let f = facts(Lang::Python, "def top():\n    pass\n");
        assert!(f.imports.is_empty());
        assert!(f.scopes.is_empty());
        assert!(f.refs.is_empty());
    }

    #[test]
    fn def_fact_arg_count_and_byte_range_python() {
        let src = "def two(a, b):\n    pass\n\ndef none():\n    pass\n";
        let f = facts(Lang::Python, src);
        let counts: Vec<Option<u8>> = f.defs.iter().map(|d| d.arg_count).collect();
        assert_eq!(counts, vec![Some(2), Some(0)]);
        let two = &f.defs[0];
        assert!(two.start_byte < two.end_byte);
        let span = &src[two.start_byte as usize..two.end_byte as usize];
        assert!(span.starts_with("def two"), "span era {span:?}");
        assert!(span.ends_with("pass"), "span era {span:?}");
    }

    #[test]
    fn def_fact_arg_count_typescript_including_arrow() {
        let f = facts(
            Lang::TypeScript,
            "export function greet(name: string): string {\n  return name;\n}\n\nexport class Registry {\n  register(fn: () => void): void {\n    fn();\n  }\n}\n\nexport const shout = (s: string) => s;\n",
        );
        let counts: Vec<(&str, Option<u8>)> = f
            .defs
            .iter()
            .map(|d| (d.name.as_str(), d.arg_count))
            .collect();
        assert_eq!(
            counts,
            vec![
                ("greet", Some(1)),
                ("Registry", None),
                ("register", Some(1)),
                ("shout", Some(1)),
            ]
        );
    }

    #[test]
    fn def_fact_arg_count_rust_includes_self_receiver() {
        let f = facts(
            Lang::Rust,
            "pub struct Engine {\n    count: u32,\n}\n\nimpl Engine {\n    pub fn tick(&mut self) {\n        log(self.count);\n    }\n}\n\nfn log(n: u32) {\n    println!(\"{n}\");\n}\n\npub fn main() {\n}\n",
        );
        let counts: Vec<(&str, Option<u8>)> = f
            .defs
            .iter()
            .map(|d| (d.name.as_str(), d.arg_count))
            .collect();
        assert_eq!(
            counts,
            vec![
                ("Engine", None),
                ("tick", Some(1)),
                ("log", Some(1)),
                ("main", Some(0)),
            ]
        );
    }

    #[test]
    fn heritage_not_yet_captured_stays_empty() {
        // SP3 Task 1 só cria o campo; captura real de heritage é Task 3.
        let f = facts(Lang::Python, "class B(A):\n    pass\n");
        assert_eq!(f.defs[0].name, "B");
        assert_eq!(f.defs[0].heritage, Vec::<String>::new());
    }

    // --- SP3 Task 2: captura real de ImportFact nas 5 linguagens ---

    #[test]
    fn python_import_vectors() {
        let f = facts(
            Lang::Python,
            "import os\nimport numpy as np\nfrom .mod import A, B as C\nfrom pkg import *\nimport importlib\nimportlib.import_module(f\"p.{x}\")\n",
        );
        let expected = vec![
            ImportFact {
                kind: ImportKind::Namespace,
                source: "os".to_string(),
                names: vec![ImportedName {
                    name: "os".to_string(),
                    alias: None,
                }],
                line: 1,
            },
            ImportFact {
                kind: ImportKind::Namespace,
                source: "numpy".to_string(),
                names: vec![ImportedName {
                    name: "numpy".to_string(),
                    alias: Some("np".to_string()),
                }],
                line: 2,
            },
            ImportFact {
                kind: ImportKind::Named,
                source: ".mod".to_string(),
                names: vec![
                    ImportedName {
                        name: "A".to_string(),
                        alias: None,
                    },
                    ImportedName {
                        name: "B".to_string(),
                        alias: Some("C".to_string()),
                    },
                ],
                line: 3,
            },
            ImportFact {
                kind: ImportKind::Wildcard,
                source: "pkg".to_string(),
                names: vec![],
                line: 4,
            },
            ImportFact {
                kind: ImportKind::Namespace,
                source: "importlib".to_string(),
                names: vec![ImportedName {
                    name: "importlib".to_string(),
                    alias: None,
                }],
                line: 5,
            },
            ImportFact {
                kind: ImportKind::DynamicUnresolved,
                source: "f\"p.{x}\"".to_string(),
                names: vec![],
                line: 6,
            },
        ];
        assert_eq!(f.imports, expected);
    }

    #[test]
    fn typescript_import_vectors() {
        let f = facts(
            Lang::TypeScript,
            "import { X, Y as Z } from './m';\nimport * as ns from './m';\nimport D from './m';\nexport { A } from './m';\nexport * from './m';\nimport('./feat');\nimport(expr);\nimport './polyfill';\n",
        );
        let expected = vec![
            ImportFact {
                kind: ImportKind::Named,
                source: "./m".to_string(),
                names: vec![
                    ImportedName {
                        name: "X".to_string(),
                        alias: None,
                    },
                    ImportedName {
                        name: "Y".to_string(),
                        alias: Some("Z".to_string()),
                    },
                ],
                line: 1,
            },
            ImportFact {
                kind: ImportKind::Namespace,
                source: "./m".to_string(),
                names: vec![ImportedName {
                    name: "./m".to_string(),
                    alias: Some("ns".to_string()),
                }],
                line: 2,
            },
            ImportFact {
                kind: ImportKind::Named,
                source: "./m".to_string(),
                names: vec![ImportedName {
                    name: "default".to_string(),
                    alias: Some("D".to_string()),
                }],
                line: 3,
            },
            ImportFact {
                kind: ImportKind::Reexport,
                source: "./m".to_string(),
                names: vec![ImportedName {
                    name: "A".to_string(),
                    alias: None,
                }],
                line: 4,
            },
            ImportFact {
                kind: ImportKind::Wildcard,
                source: "./m".to_string(),
                names: vec![],
                line: 5,
            },
            ImportFact {
                kind: ImportKind::DynamicResolved,
                source: "./feat".to_string(),
                names: vec![],
                line: 6,
            },
            ImportFact {
                kind: ImportKind::DynamicUnresolved,
                source: "expr".to_string(),
                names: vec![],
                line: 7,
            },
            ImportFact {
                kind: ImportKind::SideEffect,
                source: "./polyfill".to_string(),
                names: vec![],
                line: 8,
            },
        ];
        assert_eq!(f.imports, expected);
    }

    #[test]
    fn javascript_import_vectors_and_require_is_not_import() {
        let f = facts(
            Lang::JavaScript,
            "import { X, Y as Z } from './m';\nimport * as ns from './m';\nimport D from './m';\nexport { A } from './m';\nexport * from './m';\nimport('./feat');\nimport(expr);\nimport './polyfill';\nconst fs = require('fs');\n",
        );
        let expected = vec![
            ImportFact {
                kind: ImportKind::Named,
                source: "./m".to_string(),
                names: vec![
                    ImportedName {
                        name: "X".to_string(),
                        alias: None,
                    },
                    ImportedName {
                        name: "Y".to_string(),
                        alias: Some("Z".to_string()),
                    },
                ],
                line: 1,
            },
            ImportFact {
                kind: ImportKind::Namespace,
                source: "./m".to_string(),
                names: vec![ImportedName {
                    name: "./m".to_string(),
                    alias: Some("ns".to_string()),
                }],
                line: 2,
            },
            ImportFact {
                kind: ImportKind::Named,
                source: "./m".to_string(),
                names: vec![ImportedName {
                    name: "default".to_string(),
                    alias: Some("D".to_string()),
                }],
                line: 3,
            },
            ImportFact {
                kind: ImportKind::Reexport,
                source: "./m".to_string(),
                names: vec![ImportedName {
                    name: "A".to_string(),
                    alias: None,
                }],
                line: 4,
            },
            ImportFact {
                kind: ImportKind::Wildcard,
                source: "./m".to_string(),
                names: vec![],
                line: 5,
            },
            ImportFact {
                kind: ImportKind::DynamicResolved,
                source: "./feat".to_string(),
                names: vec![],
                line: 6,
            },
            ImportFact {
                kind: ImportKind::DynamicUnresolved,
                source: "expr".to_string(),
                names: vec![],
                line: 7,
            },
            ImportFact {
                kind: ImportKind::SideEffect,
                source: "./polyfill".to_string(),
                names: vec![],
                line: 8,
            },
        ];
        assert_eq!(f.imports, expected);
        // require() é call site comum (fallback do free-call), não ImportFact.
        assert!(
            f.refs
                .iter()
                .any(|r| r.name == "require" && r.line == 9 && r.kind == RefKind::Call)
        );
    }

    #[test]
    fn rust_import_vectors() {
        let f = facts(
            Lang::Rust,
            "use a::b::C;\nuse a::B as C;\nuse a::{B, C};\npub use a::B;\nuse a::*;\n",
        );
        let expected = vec![
            ImportFact {
                kind: ImportKind::Named,
                source: "a::b".to_string(),
                names: vec![ImportedName {
                    name: "C".to_string(),
                    alias: None,
                }],
                line: 1,
            },
            ImportFact {
                kind: ImportKind::Alias,
                source: "a".to_string(),
                names: vec![ImportedName {
                    name: "B".to_string(),
                    alias: Some("C".to_string()),
                }],
                line: 2,
            },
            ImportFact {
                kind: ImportKind::Named,
                source: "a".to_string(),
                names: vec![ImportedName {
                    name: "B".to_string(),
                    alias: None,
                }],
                line: 3,
            },
            ImportFact {
                kind: ImportKind::Named,
                source: "a".to_string(),
                names: vec![ImportedName {
                    name: "C".to_string(),
                    alias: None,
                }],
                line: 3,
            },
            ImportFact {
                kind: ImportKind::Reexport,
                source: "a".to_string(),
                names: vec![ImportedName {
                    name: "B".to_string(),
                    alias: None,
                }],
                line: 4,
            },
            ImportFact {
                kind: ImportKind::Wildcard,
                source: "a".to_string(),
                names: vec![],
                line: 5,
            },
        ];
        assert_eq!(f.imports, expected);
    }

    // --- SP3 Task 2 (achados de revisão): regressões de prefixo/alias ---

    #[test]
    fn rust_nested_scoped_use_list_item_keeps_outer_prefix() {
        // Bug achado em revisão: item de lista com path próprio (`b::X`
        // dentro de `use a::{...}`) descartava o prefixo externo `a`,
        // virando source="b" em vez de "a::b".
        let f = facts(Lang::Rust, "use a::{b::X};\nuse a::{b::X as Y};\n");
        let expected = vec![
            ImportFact {
                kind: ImportKind::Named,
                source: "a::b".to_string(),
                names: vec![ImportedName {
                    name: "X".to_string(),
                    alias: None,
                }],
                line: 1,
            },
            ImportFact {
                kind: ImportKind::Alias,
                source: "a::b".to_string(),
                names: vec![ImportedName {
                    name: "X".to_string(),
                    alias: Some("Y".to_string()),
                }],
                line: 2,
            },
        ];
        assert_eq!(f.imports, expected);
    }

    #[test]
    fn typescript_export_namespace_alias_captures_alias() {
        // Bug achado em revisão: `export * as ns from './m'` produz um node
        // `namespace_export` distinto de `export_clause`; sem reconhecê-lo,
        // caía no braço "sem export_clause" e virava Wildcard puro,
        // perdendo o alias `ns`. Espelha `import * as ns` (já correto).
        let f = facts(Lang::TypeScript, "export * as ns from './m';\n");
        let expected = vec![ImportFact {
            kind: ImportKind::Namespace,
            source: "./m".to_string(),
            names: vec![ImportedName {
                name: "./m".to_string(),
                alias: Some("ns".to_string()),
            }],
            line: 1,
        }];
        assert_eq!(f.imports, expected);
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
