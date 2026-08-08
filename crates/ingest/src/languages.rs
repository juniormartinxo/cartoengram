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
    /// `@access.node` — nó de member/attribute/field access (usado tanto p/
    /// receiver de calls quanto p/ sites de leitura/escrita ACCESSES; a
    /// decisão call-vs-access é feita em `parse.rs` andando a árvore a
    /// partir do node capturado, sem query nova por caso).
    pub cap_access: Option<u32>,
    /// `@impl.trait`/`@impl.self` (só Rust) — par de captures do mesmo match
    /// de `impl Trait for S`, usado para anexar heritage ao DefFact de `S`
    /// depois que os defs já foram todos coletados (heritage cruzado entre
    /// dois nodes distintos, ao contrário de Python/TS onde a classe já
    /// carrega sua própria heritage no mesmo node de definição).
    pub cap_impl_trait: Option<u32>,
    pub cap_impl_self: Option<u32>,
    /// `@scope.node` — só Rust (`impl_item`, capturado inteiro). Function/
    /// Class scopes das demais 4 linguagens (e do próprio Rust p/
    /// struct/enum/trait/function/method) são derivados em `parse.rs` a
    /// partir do node de definição já capturado por `@definition.*` — sem
    /// capture nova (mesmo padrão de `refine_label`/`heritage_of`). Rust
    /// precisa desta capture extra porque métodos moram num `impl_item`
    /// SEPARADO do `struct_item`/`enum_item`/`trait_item` (ao contrário de
    /// Python/TS/JS, onde o corpo da classe já contém os métodos), e
    /// `impl_item` sem trait (`impl S { ... }`) não é capturado por nenhum
    /// padrão existente (`@impl.trait`/`@impl.self` só casa `impl Trait for
    /// S`) — ver Task 4 SP3.
    pub cap_scope: Option<u32>,
    /// `@decorator.node`/`.name`/`.arg`/`.receiver` (SP7 T2, side-channel):
    /// decorator TS identifier-call, decorator Python attribute-call (com
    /// receiver) e attribute Rust `#[tool(...)]` (arg = token_tree cru,
    /// filtrado por `#eq?` a "tool"). Padrões ADITIVOS — não tocam a
    /// emissão de defs/refs/imports existente (goldens byte-idênticos).
    pub cap_decorator: Option<u32>,
    pub cap_decorator_name: Option<u32>,
    pub cap_decorator_arg: Option<u32>,
    pub cap_decorator_receiver: Option<u32>,
    /// `@fetch.node`/`.url`/`.template_url` (SP7 T2, side-channel): chamada
    /// do global `fetch` em TS/JS com string literal (url = string_fragment
    /// sem aspas) ou template literal (COM backticks — porte da query do
    /// oráculo; `normalize_fetch_url` remove).
    pub cap_fetch: Option<u32>,
    pub cap_fetch_url: Option<u32>,
    pub cap_fetch_template: Option<u32>,
    pub def_caps: Vec<(u32, NodeLabel)>,
}

const PY_QUERY: &str = r#"
(function_definition name: (identifier) @name) @definition.function
(class_definition name: (identifier) @name) @definition.class
(class_definition body: (block (expression_statement (assignment left: (identifier) @name) @definition.property)))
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
(attribute) @access.node
(decorator
  (call
    function: (attribute
      object: (identifier) @decorator.receiver
      attribute: (identifier) @decorator.name)
    arguments: (argument_list
      (string (string_content) @decorator.arg)?))) @decorator.node
"#;

// `(new_expression constructor: (identifier) @call.name)` (SP3 Task 10,
// TS/JS): extensão aditiva confirmada empiricamente via `to_sexp()` real
// (`new Foo(1, 2)` ⇒ `new_expression constructor: (identifier) arguments:
// (arguments ...)`, campos confirmados iguais em TS e JS) — sem ela,
// `new X()` não gerava NENHUM `RefSite` (só `call_expression` era
// capturado), então a "forma construtora" do free-call pass (`resolve::
// free_calls`) não tinha nem o dado bruto pra resolver. Reaproveita o MESMO
// `@call.name`/`cap_call` das chamadas normais (nenhuma capture nova) — o
// braço `call_site_context` de `parse.rs` foi estendido em paralelo pra
// tratar o pai `new_expression` como mais um free call (sem receiver, com
// aridade real via seu próprio campo `arguments`). SÓ casa quando
// `constructor:` é um `identifier` simples — `new ns.Bar()` (constructor
// composto, `member_expression`) não casa este padrão e continua sem
// `RefSite` (mesmo espírito YAGNI do caso 1/5 de `receiver_calls.rs`: não
// generalizado além do vetor mínimo pedido).

// Sufixo JSX (2026-08-07): trata `<Componente />` como call site, igual ao
// oráculo (`TSX_JSX_QUERY_SUFFIX` em typescript/query.ts). Reaproveita o MESMO
// `@call.name`/`cap_call` das chamadas normais — nenhuma capture nova, mesmo
// padrão aditivo de `new_expression` (SP3 T10) e `struct_expression` (hotfix).
//
// DUAS ARMADILHAS, ambas fixadas por teste:
// 1. Este sufixo NÃO pode entrar em `TS_QUERY`: o grammar `typescript` puro não
//    conhece `jsx_self_closing_element`, `Query::new` devolve "Invalid node
//    type", e `build_bundle` entra em pânico dentro de um `LazyLock` — o
//    binário morreria no startup, em qualquer comando.
// 2. Ancorar em `jsx_opening_element`, NUNCA em `jsx_element`: o `close_tag`
//    tem `name: (identifier)` idêntico ao do `open_tag`, e a contagem dobraria.
//
// O filtro `^[A-Z]` é o que separa componente de intrínseco (`<div>`,
// `<span>`) — fidelidade ao oráculo, não otimização.
const JSX_SUFFIX: &str = r#"
((jsx_self_closing_element name: (identifier) @call.name)
 (#match? @call.name "^[A-Z]"))
((jsx_opening_element name: (identifier) @call.name)
 (#match? @call.name "^[A-Z]"))
(jsx_self_closing_element
  name: (member_expression
    object: (identifier) @access.node
    property: (property_identifier) @call.name))
(jsx_opening_element
  name: (member_expression
    object: (identifier) @access.node
    property: (property_identifier) @call.name))
"#;

const TS_QUERY: &str = r#"
(function_declaration name: (identifier) @name) @definition.function
(class_declaration name: (type_identifier) @name) @definition.class
(method_definition name: (property_identifier) @name) @definition.method
(interface_declaration name: (type_identifier) @name) @definition.interface
(enum_declaration name: (identifier) @name) @definition.enum
(variable_declarator name: (identifier) @name value: (arrow_function)) @definition.function
(public_field_definition name: (property_identifier) @name) @definition.property
(call_expression function: (identifier) @call.name)
(call_expression function: (member_expression property: (property_identifier) @call.name))
(new_expression constructor: (identifier) @call.name)
(import_statement) @import.stmt
(export_statement) @import.stmt
(call_expression function: (import)) @import.stmt
(member_expression) @access.node
(decorator
  (call_expression
    function: (identifier) @decorator.name
    arguments: (arguments (string (string_fragment) @decorator.arg)?))) @decorator.node
(call_expression
  function: (identifier) @_fetch_fn (#eq? @_fetch_fn "fetch")
  arguments: (arguments
    [(string (string_fragment) @fetch.url)
     (template_string) @fetch.template_url])) @fetch.node
"#;

const JS_QUERY: &str = r#"
(function_declaration name: (identifier) @name) @definition.function
(class_declaration name: (identifier) @name) @definition.class
(method_definition name: (property_identifier) @name) @definition.method
(variable_declarator name: (identifier) @name value: (arrow_function)) @definition.function
(field_definition property: (property_identifier) @name) @definition.property
(call_expression function: (identifier) @call.name)
(call_expression function: (member_expression property: (property_identifier) @call.name))
(new_expression constructor: (identifier) @call.name)
(import_statement) @import.stmt
(export_statement) @import.stmt
(call_expression function: (import)) @import.stmt
(member_expression) @access.node
(call_expression
  function: (identifier) @_fetch_fn (#eq? @_fetch_fn "fetch")
  arguments: (arguments
    [(string (string_fragment) @fetch.url)
     (template_string) @fetch.template_url])) @fetch.node
"#;

// `(struct_expression name: (type_identifier) @call.name)` (HOTFIX,
// fast-follow SP3 #2): mirror exato do padrão `new_expression` acima (Task
// 10) — extensão aditiva confirmada empiricamente via `to_sexp()` real
// (`Point { x: 1, y: 2 }` ⇒ `struct_expression name: (type_identifier)
// body: (field_initializer_list ...)`, mesmo campo `name:` de `struct_item`;
// `Empty {}` casa igual, com `field_initializer_list` vazio). O oráculo
// GitNexus trata struct-literal como call site implícito ao próprio Struct
// (`@reference.call.constructor`); sem esta captura, `Point { .. }` não
// gerava NENHUM `RefSite`. Reaproveita o MESMO `@call.name`/`cap_call` das
// chamadas normais (nenhuma capture nova) — `call_site_context` (`parse.rs`)
// foi estendido em paralelo pra tratar o pai `struct_expression` como mais
// um free call: sem receiver, e SEM aridade (`struct_expression` não tem
// campo `arguments` — structs usam `field_initializer_list`, não
// posicional — `parent.child_by_field_name("arguments")` retorna `None`
// naturalmente, o que já é o comportamento CORRETO: aridade desconhecida,
// não elimina candidatos, mesma Opção A usada em todo o pipeline).
// `free_calls.rs::try_scope_chain` resolve o nome pro Struct SEM nenhuma
// mudança de lógica (não filtra por label; só prefere Constructor quando o
// binding é `NodeLabel::Class`, e Struct não é Class).
const RS_QUERY: &str = r#"
(function_item name: (identifier) @name) @definition.function
(struct_item name: (type_identifier) @name) @definition.struct
(enum_item name: (type_identifier) @name) @definition.enum
(trait_item name: (type_identifier) @name) @definition.trait
(field_declaration name: (field_identifier) @name) @definition.property
(call_expression function: (identifier) @call.name)
(call_expression function: (field_expression field: (field_identifier) @call.name))
(call_expression function: (scoped_identifier name: (identifier) @call.name))
(struct_expression name: (type_identifier) @call.name)
(use_declaration) @import.stmt
(field_expression) @access.node
(impl_item trait: (type_identifier) @impl.trait type: (type_identifier) @impl.self)
(impl_item) @scope.node
((attribute_item
   (attribute
     (identifier) @decorator.name
     arguments: (token_tree) @decorator.arg)) @decorator.node
 (#eq? @decorator.name "tool"))
"#;

// `concat!` exige literais; TSX/JS-com-JSX derivam de `const` não-literal
// (`TS_QUERY`/`JS_QUERY` + `JSX_SUFFIX`), daí `format!` atrás de `LazyLock`.
static TSX_QUERY: LazyLock<String> = LazyLock::new(|| format!("{TS_QUERY}{JSX_SUFFIX}"));
static JS_QUERY_COM_JSX: LazyLock<String> = LazyLock::new(|| format!("{JS_QUERY}{JSX_SUFFIX}"));

fn build_bundle(language: Language, query_src: &str, lang_name: &str) -> LangBundle {
    let query = Query::new(&language, query_src)
        .unwrap_or_else(|e| panic!("query de {lang_name} não compila: {e}"));
    let mut cap_name = None;
    let mut cap_call = None;
    let mut cap_import = None;
    let mut cap_access = None;
    let mut cap_impl_trait = None;
    let mut cap_impl_self = None;
    let mut cap_scope = None;
    let mut cap_decorator = None;
    let mut cap_decorator_name = None;
    let mut cap_decorator_arg = None;
    let mut cap_decorator_receiver = None;
    let mut cap_fetch = None;
    let mut cap_fetch_url = None;
    let mut cap_fetch_template = None;
    let mut def_caps = Vec::new();
    for (i, cname) in query.capture_names().iter().enumerate() {
        let i = i as u32;
        match *cname {
            "name" => cap_name = Some(i),
            "call.name" => cap_call = Some(i),
            "import.stmt" => cap_import = Some(i),
            "access.node" => cap_access = Some(i),
            "impl.trait" => cap_impl_trait = Some(i),
            "impl.self" => cap_impl_self = Some(i),
            "scope.node" => cap_scope = Some(i),
            "decorator.node" => cap_decorator = Some(i),
            "decorator.name" => cap_decorator_name = Some(i),
            "decorator.arg" => cap_decorator_arg = Some(i),
            "decorator.receiver" => cap_decorator_receiver = Some(i),
            "fetch.node" => cap_fetch = Some(i),
            "fetch.url" => cap_fetch_url = Some(i),
            "fetch.template_url" => cap_fetch_template = Some(i),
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
                        "property" => NodeLabel::Property,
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
        cap_access,
        cap_impl_trait,
        cap_impl_self,
        cap_scope,
        cap_decorator,
        cap_decorator_name,
        cap_decorator_arg,
        cap_decorator_receiver,
        cap_fetch,
        cap_fetch_url,
        cap_fetch_template,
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
        build_bundle(
            tree_sitter_typescript::LANGUAGE_TSX.into(),
            &TSX_QUERY,
            "tsx",
        ),
        build_bundle(
            tree_sitter_javascript::LANGUAGE.into(),
            &JS_QUERY_COM_JSX,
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
    use tree_sitter::StreamingIterator;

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
            assert!(b.cap_access.is_some(), "{lang:?} sem @access.node");
            // cap_name é validado na construção (expect).
            let _ = b.cap_name;
        }
    }

    #[test]
    fn rust_bundle_resolves_impl_heritage_captures() {
        // impl.trait/impl.self só existem na query do Rust (heritage
        // via `impl Trait for S` — Python/TS carregam heritage na própria
        // definição da classe, ver `heritage_of` em parse.rs).
        let b = Lang::Rust.bundle();
        assert!(b.cap_impl_trait.is_some(), "rust sem @impl.trait");
        assert!(b.cap_impl_self.is_some(), "rust sem @impl.self");
        assert!(Lang::Python.bundle().cap_impl_trait.is_none());
        assert!(Lang::TypeScript.bundle().cap_impl_trait.is_none());
    }

    #[test]
    fn rust_bundle_resolves_scope_capture_others_dont() {
        // `@scope.node` (SP3 Task 4) só existe na query do Rust — captura
        // `impl_item` inteiro (com ou sem trait) p/ servir de Class-scope
        // que hospeda os métodos (que moram num node separado do
        // struct/enum/trait). Python/TS/JS derivam Function/Class scope
        // direto do node de `@definition.*` já capturado, sem capture
        // nova — ver `scope_kind_for_label` em `parse.rs`.
        assert!(
            Lang::Rust.bundle().cap_scope.is_some(),
            "rust sem @scope.node"
        );
        assert!(Lang::Python.bundle().cap_scope.is_none());
        assert!(Lang::TypeScript.bundle().cap_scope.is_none());
        assert!(Lang::Tsx.bundle().cap_scope.is_none());
        assert!(Lang::JavaScript.bundle().cap_scope.is_none());
    }

    #[test]
    fn tsx_tem_captura_jsx_e_typescript_puro_nao() {
        // O grammar `typescript` puro nao conhece os nodes JSX; se a query do
        // Tsx fosse compartilhada com a do TypeScript, `Query::new` entraria em
        // panico no LazyLock e o binario morreria no startup.
        let fonte = "const A = () => <Foo />;";
        let mut p = tree_sitter::Parser::new();
        p.set_language(&Lang::Tsx.bundle().language).unwrap();
        let arvore = p.parse(fonte, None).unwrap();
        let b = Lang::Tsx.bundle();
        let mut cursor = tree_sitter::QueryCursor::new();
        let mut nomes = Vec::new();
        let mut m = cursor.matches(&b.query, arvore.root_node(), fonte.as_bytes());
        while let Some(mat) = m.next() {
            for c in mat.captures {
                if Some(c.index) == b.cap_call {
                    nomes.push(&fonte[c.node.byte_range()]);
                }
            }
        }
        assert!(
            nomes.contains(&"Foo"),
            "Tsx nao capturou <Foo />: {nomes:?}"
        );
    }

    #[test]
    fn intrinsecos_minusculos_nao_viram_call() {
        let fonte = "const A = () => <div><span>x</span></div>;";
        let mut p = tree_sitter::Parser::new();
        p.set_language(&Lang::Tsx.bundle().language).unwrap();
        let arvore = p.parse(fonte, None).unwrap();
        let b = Lang::Tsx.bundle();
        let mut cursor = tree_sitter::QueryCursor::new();
        let mut nomes = Vec::new();
        let mut m = cursor.matches(&b.query, arvore.root_node(), fonte.as_bytes());
        while let Some(mat) = m.next() {
            for c in mat.captures {
                if Some(c.index) == b.cap_call {
                    nomes.push(&fonte[c.node.byte_range()]);
                }
            }
        }
        assert!(nomes.is_empty(), "intrinsecos viraram call: {nomes:?}");
    }

    #[test]
    fn tag_com_fechamento_gera_uma_captura_so() {
        // `jsx_element` tem open_tag E close_tag, ambos com name: (identifier).
        // Ancorar no jsx_element dobraria a contagem.
        let fonte = "const A = () => <Baz>oi</Baz>;";
        let mut p = tree_sitter::Parser::new();
        p.set_language(&Lang::Tsx.bundle().language).unwrap();
        let arvore = p.parse(fonte, None).unwrap();
        let b = Lang::Tsx.bundle();
        let mut cursor = tree_sitter::QueryCursor::new();
        let mut n = 0usize;
        let mut m = cursor.matches(&b.query, arvore.root_node(), fonte.as_bytes());
        while let Some(mat) = m.next() {
            for c in mat.captures {
                if Some(c.index) == b.cap_call && &fonte[c.node.byte_range()] == "Baz" {
                    n += 1;
                }
            }
        }
        assert_eq!(n, 1, "<Baz>oi</Baz> gerou {n} capturas, esperado 1");
    }

    #[test]
    fn jsx_tambem_vale_para_javascript() {
        // `.jsx` mapeia para Lang::JavaScript e o grammar JS conhece JSX.
        let fonte = "const A = () => <Foo />;";
        let mut p = tree_sitter::Parser::new();
        p.set_language(&Lang::JavaScript.bundle().language).unwrap();
        let arvore = p.parse(fonte, None).unwrap();
        let b = Lang::JavaScript.bundle();
        let mut cursor = tree_sitter::QueryCursor::new();
        let mut nomes = Vec::new();
        let mut m = cursor.matches(&b.query, arvore.root_node(), fonte.as_bytes());
        while let Some(mat) = m.next() {
            for c in mat.captures {
                if Some(c.index) == b.cap_call {
                    nomes.push(&fonte[c.node.byte_range()]);
                }
            }
        }
        assert!(nomes.contains(&"Foo"), "JS nao capturou <Foo />: {nomes:?}");
    }
}
