use cartoengram_graph::NodeLabel;
use std::path::Path;
use std::sync::LazyLock;
use tree_sitter::{Language, Query};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Lang {
    Python,
    TypeScript,
    Tsx,
    JavaScript,
    Rust,
}

pub struct LangBundle {
    pub language: Language,
    pub query: Query,
    pub cap_name: u32,
    pub cap_call: Option<u32>,
    pub cap_import: Option<u32>,
    pub def_caps: Vec<(u32, NodeLabel)>,
}

const PY_QUERY: &str = r#"
(function_definition name: (identifier) @name) @definition.function
(class_definition name: (identifier) @name) @definition.class
(call function: (identifier) @call.name)
(call function: (attribute attribute: (identifier) @call.name))
(import_statement) @import.stmt
(import_from_statement) @import.stmt
((call
   function: (attribute
     object: (identifier) @_dyn_obj
     attribute: (identifier) @_dyn_attr)) @import.stmt
 (#eq? @_dyn_obj "importlib")
 (#eq? @_dyn_attr "import_module"))
"#;

const TS_QUERY: &str = r#"
(function_declaration name: (identifier) @name) @definition.function
(class_declaration name: (type_identifier) @name) @definition.class
(method_definition name: (property_identifier) @name) @definition.method
(interface_declaration name: (type_identifier) @name) @definition.interface
(enum_declaration name: (identifier) @name) @definition.enum
(variable_declarator name: (identifier) @name value: (arrow_function)) @definition.function
(call_expression function: (identifier) @call.name)
(call_expression function: (member_expression property: (property_identifier) @call.name))
(import_statement) @import.stmt
(export_statement) @import.stmt
(call_expression function: (import)) @import.stmt
"#;

const JS_QUERY: &str = r#"
(function_declaration name: (identifier) @name) @definition.function
(class_declaration name: (identifier) @name) @definition.class
(method_definition name: (property_identifier) @name) @definition.method
(variable_declarator name: (identifier) @name value: (arrow_function)) @definition.function
(call_expression function: (identifier) @call.name)
(call_expression function: (member_expression property: (property_identifier) @call.name))
(import_statement) @import.stmt
(export_statement) @import.stmt
(call_expression function: (import)) @import.stmt
"#;

const RS_QUERY: &str = r#"
(function_item name: (identifier) @name) @definition.function
(struct_item name: (type_identifier) @name) @definition.struct
(enum_item name: (type_identifier) @name) @definition.enum
(trait_item name: (type_identifier) @name) @definition.trait
(call_expression function: (identifier) @call.name)
(call_expression function: (field_expression field: (field_identifier) @call.name))
(call_expression function: (scoped_identifier name: (identifier) @call.name))
(use_declaration) @import.stmt
"#;

fn build_bundle(language: Language, query_src: &str, lang_name: &str) -> LangBundle {
    let query = Query::new(&language, query_src)
        .unwrap_or_else(|e| panic!("query de {lang_name} não compila: {e}"));
    let mut cap_name = None;
    let mut cap_call = None;
    let mut cap_import = None;
    let mut def_caps = Vec::new();
    for (i, cname) in query.capture_names().iter().enumerate() {
        let i = i as u32;
        match *cname {
            "name" => cap_name = Some(i),
            "call.name" => cap_call = Some(i),
            "import.stmt" => cap_import = Some(i),
            other => {
                if other.starts_with('_') {
                    // Captura auxiliar usada só em predicado (#eq?/#match?),
                    // sem uso na extração — ver query de import dinâmico do Python.
                } else if let Some(suffix) = other.strip_prefix("definition.") {
                    let label = match suffix {
                        "function" => NodeLabel::Function,
                        "class" => NodeLabel::Class,
                        "method" => NodeLabel::Method,
                        "interface" => NodeLabel::Interface,
                        "struct" => NodeLabel::Struct,
                        "enum" => NodeLabel::Enum,
                        "trait" => NodeLabel::Trait,
                        _ => panic!("capture desconhecida em {lang_name}: @{other}"),
                    };
                    def_caps.push((i, label));
                } else {
                    panic!("capture desconhecida em {lang_name}: @{other}");
                }
            }
        }
    }
    LangBundle {
        language,
        query,
        cap_name: cap_name.unwrap_or_else(|| panic!("{lang_name}: falta @name")),
        cap_call,
        cap_import,
        def_caps,
    }
}

static BUNDLES: LazyLock<[LangBundle; 5]> = LazyLock::new(|| {
    [
        build_bundle(tree_sitter_python::LANGUAGE.into(), PY_QUERY, "python"),
        build_bundle(
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            TS_QUERY,
            "typescript",
        ),
        build_bundle(tree_sitter_typescript::LANGUAGE_TSX.into(), TS_QUERY, "tsx"),
        build_bundle(
            tree_sitter_javascript::LANGUAGE.into(),
            JS_QUERY,
            "javascript",
        ),
        build_bundle(tree_sitter_rust::LANGUAGE.into(), RS_QUERY, "rust"),
    ]
});

impl Lang {
    pub const ALL: [Lang; 5] = [
        Lang::Python,
        Lang::TypeScript,
        Lang::Tsx,
        Lang::JavaScript,
        Lang::Rust,
    ];

    pub fn from_path(path: &Path) -> Option<Lang> {
        match path.extension()?.to_str()? {
            "py" => Some(Lang::Python),
            "ts" | "mts" | "cts" => Some(Lang::TypeScript),
            "tsx" => Some(Lang::Tsx),
            "js" | "jsx" | "mjs" | "cjs" => Some(Lang::JavaScript),
            "rs" => Some(Lang::Rust),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Lang::Python => "python",
            Lang::TypeScript => "typescript",
            Lang::Tsx => "tsx",
            Lang::JavaScript => "javascript",
            Lang::Rust => "rust",
        }
    }

    fn idx(self) -> usize {
        match self {
            Lang::Python => 0,
            Lang::TypeScript => 1,
            Lang::Tsx => 2,
            Lang::JavaScript => 3,
            Lang::Rust => 4,
        }
    }

    pub fn bundle(self) -> &'static LangBundle {
        &BUNDLES[self.idx()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn extension_mapping() {
        assert_eq!(Lang::from_path(Path::new("a/b.py")), Some(Lang::Python));
        assert_eq!(Lang::from_path(Path::new("a.ts")), Some(Lang::TypeScript));
        assert_eq!(Lang::from_path(Path::new("a.mts")), Some(Lang::TypeScript));
        assert_eq!(Lang::from_path(Path::new("a.tsx")), Some(Lang::Tsx));
        assert_eq!(Lang::from_path(Path::new("a.jsx")), Some(Lang::JavaScript));
        assert_eq!(Lang::from_path(Path::new("a.mjs")), Some(Lang::JavaScript));
        assert_eq!(Lang::from_path(Path::new("a.rs")), Some(Lang::Rust));
        assert_eq!(Lang::from_path(Path::new("a.go")), None);
        assert_eq!(Lang::from_path(Path::new("Makefile")), None);
    }

    #[test]
    fn all_bundles_compile_and_resolve_captures() {
        for lang in Lang::ALL {
            let b = lang.bundle();
            assert!(!b.def_caps.is_empty(), "{lang:?} sem @definition.*");
            assert!(b.cap_call.is_some(), "{lang:?} sem @call.name");
            assert!(b.cap_import.is_some(), "{lang:?} sem @import.stmt");
            // cap_name é validado na construção (expect).
            let _ = b.cap_name;
        }
    }
}
