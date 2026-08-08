use crate::languages::Lang;
use crate::scan::ScannedFile;
use crate::scopes::ScopeKind;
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
/// Substitui `CallFact` do SP1 com campos adicionais (receiver, aridade,
/// range de bytes) — capturados de verdade a partir da Task 3 (SP3).
/// `receiver`/`arg_count` são derivados andando a árvore a partir do node
/// já capturado pela query (mesmo padrão de `refine_label`/`is_exported`),
/// nunca via captures novas por caso.
#[derive(Clone, Debug, PartialEq)]
pub struct RefSite {
    pub kind: RefKind,
    /// Identificador referenciado (último segmento, ex.: `m` em `obj.m()`).
    pub name: String,
    /// Texto cru do receiver (`self`, `models.User`, `svc.api`); `None` p/
    /// free calls (`f()`) e nunca `None` p/ `Read`/`Write` (só emitidos a
    /// partir de member/attribute/field access, que sempre tem receiver).
    pub receiver: Option<String>,
    /// Aridade do call site; `None` p/ `Read`/`Write` (não se aplica).
    pub arg_count: Option<u8>,
    pub line: u32,
    pub start_byte: u32,
    pub end_byte: u32,
}

/// Um escopo léxico bruto (module/class/function; block fica para task
/// futura — ver `scope_kind_for_label`) capturado por arquivo: `kind` +
/// range de bytes. A estrutura de aninhamento (parent/child) NÃO é
/// carregada aqui — é inferida depois por `ScopeTree::build` a partir da
/// contenção de ranges (mesma ideia de "capturar âncora mínima, resolver
/// depois" já usada por `RefSite`/`DefFact`). Nenhum binding mora aqui:
/// bindings (nomes visíveis dentro do escopo) são responsabilidade do
/// `ScopeTree`, materializados a partir de `DefFact`s locais (Task 4,
/// `BindingOrigin::Local`) e de imports resolvidos (Task 5/6, demais
/// origins) — nunca dentro de `ScopeFact`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScopeFact {
    pub kind: ScopeKind,
    pub start_byte: u32,
    pub end_byte: u32,
}

/// Rust apenas: um bloco `impl` do arquivo (`impl S { .. }` OU `impl Trait
/// for S { .. }`) — `start_byte`/`end_byte` são o MESMO range do
/// `ScopeFact` de kind `Class` pushado para o mesmo `impl_item` (via
/// `cap_scope`/`@scope.node`, Task 4); `self_name` é o texto cru do
/// tipo-alvo `S` (mesmo campo `type:` do `impl_item` que
/// `pending_impl_heritage` já lê para mesclar heritage em
/// `extract_facts`, aqui também preservado).
///
/// Existe porque, ao contrário de Python/TS/JS/Tsx (onde o corpo da classe
/// contém os métodos e um `DefFact` de struct/enum/trait basta pra achar
/// "métodos próprios" por contenção de range), um `impl_item` em Rust é um
/// node IRMÃO do `struct_item`/`enum_item`/`trait_item` a que se refere —
/// nunca seu filho. Sem persistir esse vínculo em algum lugar de
/// `FileFacts`, nada rio abaixo (SP3 Task 8, `resolve::dispatch`) consegue
/// achar "os métodos de Dog" a partir de `struct Dog;` sozinho, mesmo sem
/// heritage nenhuma envolvida — bug real encontrado na revisão da Task 8
/// (reproduzido com `struct Dog; impl Dog { fn bark(&self) {} }`, sem
/// trait, sem herança: `find_member` retornava `NotFound` pra um método
/// PRÓPRIO). Vazio nas demais 4 linguagens (sem blocos `impl` separados do
/// corpo da classe).
#[derive(Clone, Debug, PartialEq)]
pub struct ImplBlock {
    pub start_byte: u32,
    pub end_byte: u32,
    pub self_name: String,
}

/// Mapeia o label (já refinado — Method/Constructor incluídos) de uma
/// definição para o `ScopeKind` que ela forma, se algum. `Function`/
/// `Method`/`Constructor` formam escopo de função; `Class`/`Interface`/
/// `Struct`/`Enum`/`Trait` formam escopo de classe (métodos de Rust
/// entram por uma via separada — ver `cap_scope`/`@scope.node` em
/// `languages.rs`, já que moram num `impl_item` fora do `struct_item`).
/// `Property`/`Variable`/outros não formam escopo (`None`).
pub(crate) fn scope_kind_for_label(label: NodeLabel) -> Option<ScopeKind> {
    match label {
        NodeLabel::Function | NodeLabel::Method | NodeLabel::Constructor => {
            Some(ScopeKind::Function)
        }
        NodeLabel::Class
        | NodeLabel::Interface
        | NodeLabel::Struct
        | NodeLabel::Enum
        | NodeLabel::Trait => Some(ScopeKind::Class),
        _ => None,
    }
}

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
    /// Nomes crus (não resolvidos) de superclasses/interfaces/traits; vazio
    /// p/ labels que não os carregam. Python (`class B(A)`): ordem da
    /// `superclasses` list. TS/JS (`class B extends A implements I, J`):
    /// extends antes de implements (ordem de origem). Rust: heritage de um
    /// `struct`/`enum` ganha o nome do trait via `impl Trait for S`
    /// (node separado do próprio def, mesclado depois — ver
    /// `cap_impl_trait`/`cap_impl_self` em `languages.rs`).
    pub heritage: Vec<String>,
}

/// Capture crua de decorator/attribute (side-channel do SP7 T2, aditiva) —
/// sem interpretação nenhuma aqui; a camada `surface` (T3/T4) associa às
/// definições por linha e interpreta rotas/tools. Nunca entra no grafo.
#[derive(Clone, Debug, PartialEq)]
pub struct DecoratorCapture {
    /// Nome do decorator: `Get` (TS `@Get('/x')`), `route` (Python
    /// `@app.route('/x')`), `tool` (Rust `#[tool(...)]`).
    pub name: String,
    /// TS/Python: conteúdo da primeira string literal dos argumentos (sem
    /// aspas). Rust: texto CRU do token_tree inteiro, com parênteses
    /// (`(description = "...")`) — quem extrai description é o T4.
    pub arg: Option<String>,
    /// Receiver (`app` em `@app.route`) — só existe na forma Python; a
    /// query TS do oráculo captura apenas decorator de identifier puro e
    /// atributo Rust não tem receiver.
    pub receiver: Option<String>,
    /// Linha (1-based) de início do decorator.
    pub line: u32,
    /// Linha (1-based) de FIM — a associação decorator→definição compara a
    /// linha final com o início do def (oráculo: endPosition.row, gap ≤5).
    pub end_line: u32,
}

/// Capture crua de `fetch('literal')` / fetch(template) em JS/TS
/// (side-channel do SP7 T2) — consumers de rota. Só o global `fetch`;
/// wrappers ficaram fora do escopo (decisão 2 do SP7).
#[derive(Clone, Debug, PartialEq)]
pub struct FetchCapture {
    /// Texto CRU do argumento: string sem aspas (string_fragment) ou
    /// template COM backticks (`normalize_fetch_url` remove depois).
    pub url: String,
    /// Linha (1-based) da chamada.
    pub line: u32,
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
    /// Escopos léxicos brutos do arquivo (Task 4 SP3): sempre inclui um
    /// `Module` cobrindo o arquivo inteiro, mais um `Function`/`Class` por
    /// definição que forma escopo (ver `scope_kind_for_label`); ordenado
    /// por `(start_byte asc, end_byte desc)` — escopo maior primeiro em
    /// empate de início. `Block` não é capturado ainda (ver Task 4 SP3).
    pub scopes: Vec<ScopeFact>,
    /// Rust apenas: um `ImplBlock` por bloco `impl` do arquivo — ver
    /// docstring de `ImplBlock` pra por que isso existe (dispatch de
    /// método via `struct`/`impl` separado, SP3 Task 8). Vazio nas demais
    /// 4 linguagens. Ordenado por `start_byte` (mesma convenção de
    /// `scopes`), sem sobreposição entre blocos (nodes irmãos no nível do
    /// módulo, nunca aninhados).
    pub impl_blocks: Vec<ImplBlock>,
    /// Side-channel SP7: decorators/attributes crus (TS/Python/Rust-`tool`),
    /// ordenados por linha. Não afetam defs/refs/grafo.
    pub decorators: Vec<DecoratorCapture>,
    /// Side-channel SP7: chamadas `fetch('...')` cruas (TS/JS), ordenadas
    /// por linha. Não afetam defs/refs/grafo.
    pub fetch_calls: Vec<FetchCapture>,
    pub syntax_errors: bool,
    /// Sites de call originados de tags JSX (`<Componente />`) neste arquivo.
    /// Contado no parse porque a origem JSX não sobrevive no `RefSite` — ele
    /// guarda nome/receiver/aridade, não o kind do node de origem.
    pub jsx_call_sites: u32,
}

#[derive(Debug, Default)]
pub struct ParseOutput {
    pub facts: Vec<FileFacts>,
    pub skipped_non_utf8: u32,
    pub skipped_minified: u32,
    pub files_failed: u32,
    pub files_with_syntax_errors: u32,
    /// Soma de `FileFacts::jsx_call_sites` de todos os arquivos parseados.
    pub jsx_call_sites: u32,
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

/// Reclassifica o label bruto de uma definição a partir de contexto que a
/// query não expressa sozinha: Function→Method dentro de classe/impl
/// (Python/Rust — como antes), e Method→Constructor quando o nome é
/// literalmente "constructor" (TS/JS/Tsx — não existe node de gramática
/// dedicado para isso, é puramente convenção de nome, ver exploração da
/// árvore real em `method_definition`). Python `__init__` fica Method,
/// paridade com o oráculo (não há relabeling equivalente por nome no braço
/// Python).
fn refine_label(lang: Lang, label: NodeLabel, node: TsNode, name: &str) -> NodeLabel {
    if label == NodeLabel::Method
        && name == "constructor"
        && matches!(lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript)
    {
        return NodeLabel::Constructor;
    }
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
            node.named_children(&mut cursor)
                .any(|c| c.kind() == "visibility_modifier")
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

/// Heritage crua (nomes não resolvidos) de uma definição `Class`, a partir
/// do próprio `dnode` já capturado por `@definition.class` — sem query
/// nova. `None`/vazio p/ labels que não carregam heritage no próprio node
/// (Rust fica sempre vazio aqui: heritage de struct/enum via `impl Trait
/// for S` chega por um node separado, mesclada depois em `extract_facts`).
fn heritage_of(lang: Lang, label: NodeLabel, dnode: TsNode, source: &str) -> Vec<String> {
    if label != NodeLabel::Class {
        return Vec::new();
    }
    let text = |n: TsNode| source[n.byte_range()].to_string();
    match lang {
        Lang::Python => {
            let Some(superclasses) = dnode.child_by_field_name("superclasses") else {
                return Vec::new();
            };
            let mut cursor = superclasses.walk();
            superclasses
                .named_children(&mut cursor)
                // `metaclass=Foo` (keyword_argument) não é base — ver
                // `class Foo(Base, metaclass=Meta)`.
                .filter(|c| c.kind() != "keyword_argument")
                .map(text)
                .collect()
        }
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => {
            // `class_heritage` é filho nomeado sem field name dedicado
            // (não é `child_by_field_name`-acessível); contém
            // `extends_clause` (sempre antes) e `implements_clause`
            // (TS only) na ordem de origem — confirmado via `to_sexp()`.
            let Some(heritage) = find_named_child(dnode, "class_heritage") else {
                return Vec::new();
            };
            let mut result = Vec::new();
            let mut cursor = heritage.walk();
            for child in heritage.named_children(&mut cursor) {
                match child.kind() {
                    "extends_clause" => {
                        if let Some(v) = child.child_by_field_name("value") {
                            result.push(text(v));
                        }
                    }
                    "implements_clause" => {
                        let mut tc = child.walk();
                        result.extend(child.named_children(&mut tc).map(text));
                    }
                    _ => {}
                }
            }
            result
        }
        Lang::Rust => Vec::new(),
    }
}

/// Nomes de campo (receiver, name) de um node de member/attribute/field
/// access, por `node.kind()` — cada gramática usa nomes de campo próprios
/// (confirmado via `to_sexp()`: Python `attribute` = object/attribute,
/// TS/JS `member_expression` = object/property, Rust `field_expression` =
/// value/field). `scoped_identifier` (Rust, `Api::new()`) não entra aqui —
/// só usado como receiver de call, nunca como ACCESSES site (ver brief).
fn member_field_names(kind: &str) -> Option<(&'static str, &'static str)> {
    match kind {
        "attribute" => Some(("object", "attribute")),
        "member_expression" => Some(("object", "property")),
        "field_expression" => Some(("value", "field")),
        _ => None,
    }
}

/// `true` para os dois kinds de tag JSX que `JSX_SUFFIX` (`languages.rs`)
/// usa como call site: `<Foo />` (self-closing) e `<Foo>...</Foo>`
/// (opening; NUNCA `jsx_element`, que dobraria a contagem — mesma armadilha
/// documentada em `languages.rs`). Compartilhado por `is_call_function`,
/// `is_swallowed_intermediate` e `call_site_context` — as três precisam
/// reconhecer o mesmo par de kinds como contexto "call-like".
fn is_jsx_tag(kind: &str) -> bool {
    matches!(kind, "jsx_self_closing_element" | "jsx_opening_element")
}

/// `true` se `node` é exatamente o campo `function` de um `call`/
/// `call_expression`, OU o campo `name` de uma tag JSX (`<Ns.Botao />`:
/// `node` é o `member_expression` "Ns.Botao" inteiro) — usado para dedup:
/// um member/attribute/field usado como alvo de uma chamada (`obj.m()`) ou
/// como nome de uma tag JSX na forma member já vira `RefKind::Call` no
/// braço de call (a query JSX de `languages.rs` também captura
/// `@access.node`/`@call.name` para esse mesmo node — ver `JSX_SUFFIX`);
/// sem esta checagem, o mesmo node casaria de novo via o padrão genérico
/// `(member_expression) @access.node` de `TS_QUERY`/`JS_QUERY` (que casa
/// qualquer member_expression do arquivo, dentro ou fora de call/JSX) e
/// duplicaria como um Read espúrio de `Botao` — achado de revisão real da
/// Task 5, defeito Critical já presente no HEAD antes desta task, pin de
/// teste em `jsx_member_nao_duplica_em_read_fantasma`.
/// Só olha o pai DIRETO (0 hops) — é o caso "este node em si é o alvo".
/// Para segmentos intermediários de uma cadeia composta (`svc.api.get()`:
/// o `svc.api` interno, que não é filho direto de nenhum call), ver
/// `is_swallowed_intermediate` logo abaixo — as duas funções se combinam
/// no braço de ACCESSES de `extract_facts` (achado de revisão real,
/// pin de teste em `typescript_compound_receiver_no_intermediate_leak`).
fn is_call_function(node: TsNode) -> bool {
    node.parent()
        .map(|p| {
            (matches!(p.kind(), "call" | "call_expression")
                && p.child_by_field_name("function") == Some(node))
                || (is_jsx_tag(p.kind()) && p.child_by_field_name("name") == Some(node))
        })
        .unwrap_or(false)
}

/// `true` se `node` é o lado esquerdo (`left`) de uma atribuição simples ou
/// composta — nas 3 gramáticas, kind names distintos sem colisão
/// (confirmado via `to_sexp()`): Python `assignment`/`augmented_assignment`,
/// TS/JS `assignment_expression`/`augmented_assignment_expression`, Rust
/// `assignment_expression`/`compound_assignment_expr`.
fn is_write_target(node: TsNode) -> bool {
    node.parent()
        .map(|p| {
            matches!(
                p.kind(),
                "assignment"
                    | "augmented_assignment"
                    | "assignment_expression"
                    | "augmented_assignment_expression"
                    | "compound_assignment_expr"
            ) && p.child_by_field_name("left") == Some(node)
        })
        .unwrap_or(false)
}

/// `true` se `node` é um elo INTERMEDIÁRIO (não o mais externo) de uma
/// cadeia de member/attribute/field cujo elo mais externo acaba sendo o
/// alvo de uma call (`function`) ou o lado esquerdo de uma atribuição
/// (`left`) — ex.: em `svc.api.get()`, o `member_expression` interno
/// `svc.api` é filho do `member_expression` externo `svc.api.get`
/// (via campo `object`), que por sua vez é o `function` da call externa;
/// em `this.a.b = 1`, o `member_expression` interno `this.a` alimenta o
/// externo `this.a.b`, que é o `left` da atribuição.
///
/// Achado de revisão real (não hipotético): `is_call_function`/
/// `is_write_target` só checam o PAI DIRETO — por isso o `svc.api`
/// interno não era reconhecido como "já coberto pelo Call" e vazava um
/// `RefSite::Read{name:"api", receiver:"svc"}` fantasma (a mesma
/// informação já está, em texto cru, no `receiver: Some("svc.api")` do
/// Call — duplicar seria contar o mesmo fato 2x). O mesmo padrão vazaria
/// em writes encadeados (`this.a.b = 1` → leak de Read de `a`). Esta
/// função sobe a cadeia (`node` → pai → pai do pai → ...) enquanto `node`
/// for exatamente o campo receiver do pai (mesmo kind de
/// member/attribute/field via `member_field_names`), e só considera
/// "engolido" (`true`) se a subida encontrar uma terminação em call ou
/// write **depois de pelo menos 1 hop** — o elo MAIS EXTERNO em si (0
/// hops) nunca é engolido aqui: ele é tratado normalmente por
/// `is_call_function` (suprimido por completo, vira só o Call) ou por
/// `is_write_target` (mantido, vira o próprio `RefSite::Write`).
///
/// Limite consciente (YAGNI): só sobe através dos 3 kinds que
/// `member_field_names` conhece. Uma cadeia que atravessa outro tipo de
/// node no meio (acesso computado `a[b].c`, optional chaining `a?.b`) para
/// a subida ali e não é reconhecida como engolida — não exercitado pelos
/// vetores desta task; se aparecer em Tasks futuras de ACCESSES, vale
/// generalizar `member_field_names`/esta função juntas.
///
/// Terminação também aceita tag JSX — mesma checagem estrutural do campo
/// `function` de call, com `is_jsx_tag`/campo `name` no lugar (ver
/// docstring de `is_call_function`). NÃO é um caso hipotético: `JSX_SUFFIX`
/// só gera `@call.name`/`@access.node` para a forma member de 1 nível
/// (`object: (identifier)` — ver `languages.rs`), mas o padrão genérico
/// `(member_expression) @access.node`, sem esse filtro, casa qualquer
/// profundidade. Em `<Ns.Sub.Botao />` (achado de revisão real, confirmado
/// via `to_sexp()`), o elo externo "Ns.Sub.Botao" é engolido por
/// `is_call_function` (0 hops, campo `name` direto da tag) e o elo interno
/// "Ns.Sub" é engolido AQUI (1 hop: sobe de "Ns.Sub" até "Ns.Sub.Botao", que
/// termina na tag) — o efeito líquido é ZERO `RefSite` para essa tag, não
/// um Call (a query não gera `@call.name` pra profundidade 2+, então não há
/// Call pra emitir) e não os dois `Read` fantasma que vazavam antes desta
/// task (mesma família de ruído do defeito da forma de 1 nível). Pin de
/// teste em `jsx_membro_2_niveis_nao_gera_read_fantasma_nem_call`.
fn is_swallowed_intermediate(node: TsNode) -> bool {
    let mut current = node;
    let mut hops = 0u32;
    loop {
        let Some(parent) = current.parent() else {
            return false;
        };
        let is_call_term = (matches!(parent.kind(), "call" | "call_expression")
            && parent.child_by_field_name("function") == Some(current))
            || (is_jsx_tag(parent.kind()) && parent.child_by_field_name("name") == Some(current));
        if is_call_term || is_write_target(current) {
            return hops > 0;
        }
        let Some((recv_field, _)) = member_field_names(parent.kind()) else {
            return false;
        };
        if parent.child_by_field_name(recv_field) != Some(current) {
            return false;
        }
        current = parent;
        hops += 1;
    }
}

/// Deriva receiver textual e node de argumentos de um call site a partir
/// do node `@call.name` já capturado (a própria identificador da chamada)
/// — mesmo padrão de "capturar âncora mínima, andar a árvore em Rust" já
/// usado por `refine_label`/`is_exported`/`def_arg_count`, nenhuma capture
/// nova. Cobre free calls (`f()` — sem receiver), member/attribute/field
/// calls (`obj.m()`, `cfg.load()` — receiver = texto cru do subtree
/// completo do campo receiver, incluindo cadeias compostas tipo
/// `svc.api.get()` → `"svc.api"`, sem decompor), Rust scoped calls
/// (`Api::new()` — receiver = texto do campo `path`), TS/JS `new X(...)`
/// (SP3 Task 10 — `cnode` é o campo `constructor` do próprio
/// `new_expression`; tratado como mais um free call: sem receiver — a
/// "forma construtora" é resolução em `resolve::free_calls`, não um
/// receiver de verdade —, mas COM aridade real via o campo `arguments` do
/// próprio `new_expression`), Rust `struct_expression` (HOTFIX, fast-follow
/// SP3 #2 — `cnode` é o campo `name` do próprio `struct_expression`; mesmo
/// tratamento de free call sem receiver, mas SEM aridade: `struct_expression`
/// não tem campo `arguments`, `child_by_field_name("arguments")` retorna
/// `None` naturalmente, que é o comportamento correto) e JSX (2026-08-07,
/// `JSX_SUFFIX` em `languages.rs`): forma simples (`<Foo />` — `cnode` é o
/// campo `name` direto da tag) é free call, sem receiver e SEM aridade —
/// JSX usa atributos, não argumentos posicionais, e `arguments` não existe
/// nessas gramáticas para uma tag, então `None` é o comportamento correto
/// (aridade desconhecida não elimina candidatos, mesma Opção A do resto do
/// pipeline); forma member (`<Ns.Botao />` — `cnode` é o `property` do
/// `member_expression` que é o campo `name` da tag) leva o `object` como
/// receiver, também sem aridade.
fn call_site_context<'a>(cnode: TsNode<'a>) -> (Option<TsNode<'a>>, Option<TsNode<'a>>) {
    let is_call = |k: &str| {
        matches!(
            k,
            "call" | "call_expression" | "new_expression" | "struct_expression"
        )
    };
    let Some(parent) = cnode.parent() else {
        return (None, None);
    };
    if is_jsx_tag(parent.kind()) {
        // Forma simples: cnode já é o campo `name` direto da tag.
        return (None, None);
    }
    if is_call(parent.kind()) {
        // Free call: cnode já é o campo `function`/`constructor` direto do
        // call/new_expression.
        return (None, parent.child_by_field_name("arguments"));
    }
    let receiver_field = match parent.kind() {
        "attribute" | "member_expression" => "object",
        "field_expression" => "value",
        "scoped_identifier" => "path",
        _ => return (None, None),
    };
    let receiver_node = parent.child_by_field_name(receiver_field);
    // Forma member (`<Ns.Botao />`): o avô é a tag JSX, não um call —
    // receiver vale, aridade não (mesmo raciocínio da forma simples acima).
    if parent.parent().is_some_and(|gp| is_jsx_tag(gp.kind())) {
        return (receiver_node, None);
    }
    let args = parent
        .parent()
        .filter(|gp| is_call(gp.kind()))
        .and_then(|gp| gp.child_by_field_name("arguments"));
    (receiver_node, args)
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
    // Module scope é sempre o arquivo inteiro — nunca vem de uma query
    // (não existe node de gramática para "o módulo"), então é sintetizado
    // aqui incondicionalmente, mesmo quando o parse falhar por completo
    // logo abaixo (o texto-fonte ainda existe, mesmo sem árvore utilizável).
    let mut scopes = vec![ScopeFact {
        kind: ScopeKind::Module,
        start_byte: 0,
        end_byte: source.len() as u32,
    }];
    // (self_type_name, trait_name) de cada `impl Trait for S` (Rust) — o
    // node de heritage é separado do próprio def de `S`, então só dá pra
    // mesclar depois que todos os defs já foram coletados (ver fim da
    // função, antes do sort).
    let mut pending_impl_heritage: Vec<(String, String)> = Vec::new();
    // Um `ImplBlock` por `impl_item` (Rust, com ou sem trait) — ver
    // docstring de `ImplBlock` (SP3 Task 8, correção pós-review).
    let mut impl_blocks: Vec<ImplBlock> = Vec::new();
    let mut decorators: Vec<DecoratorCapture> = Vec::new();
    let mut fetch_calls: Vec<FetchCapture> = Vec::new();
    let mut jsx_call_sites: u32 = 0;
    let Some(tree) = parser.parse(source.as_bytes(), None) else {
        return FileFacts {
            rel_path: rel_path.to_string(),
            lang,
            loc,
            defs,
            refs,
            imports: Vec::new(),
            scopes,
            impl_blocks,
            decorators,
            fetch_calls,
            syntax_errors: true,
            jsx_call_sites,
        };
    };
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&bundle.query, tree.root_node(), source.as_bytes());
    while let Some(m) = matches.next() {
        let mut def: Option<(NodeLabel, TsNode)> = None;
        let mut name_node: Option<TsNode> = None;
        let mut call_node: Option<TsNode> = None;
        let mut import_node: Option<TsNode> = None;
        let mut access_node: Option<TsNode> = None;
        let mut impl_trait_node: Option<TsNode> = None;
        let mut impl_self_node: Option<TsNode> = None;
        let mut scope_node: Option<TsNode> = None;
        let mut decorator_node: Option<TsNode> = None;
        let mut decorator_name_node: Option<TsNode> = None;
        let mut decorator_arg_node: Option<TsNode> = None;
        let mut decorator_receiver_node: Option<TsNode> = None;
        let mut fetch_node: Option<TsNode> = None;
        let mut fetch_url_node: Option<TsNode> = None;
        let mut fetch_template_node: Option<TsNode> = None;
        for cap in m.captures {
            if let Some(&(_, label)) = bundle.def_caps.iter().find(|&&(idx, _)| idx == cap.index) {
                def = Some((label, cap.node));
            } else if cap.index == bundle.cap_name {
                name_node = Some(cap.node);
            } else if Some(cap.index) == bundle.cap_call {
                call_node = Some(cap.node);
            } else if Some(cap.index) == bundle.cap_import {
                import_node = Some(cap.node);
            } else if Some(cap.index) == bundle.cap_access {
                access_node = Some(cap.node);
            } else if Some(cap.index) == bundle.cap_impl_trait {
                impl_trait_node = Some(cap.node);
            } else if Some(cap.index) == bundle.cap_impl_self {
                impl_self_node = Some(cap.node);
            } else if Some(cap.index) == bundle.cap_scope {
                scope_node = Some(cap.node);
            } else if Some(cap.index) == bundle.cap_decorator {
                decorator_node = Some(cap.node);
            } else if Some(cap.index) == bundle.cap_decorator_name {
                decorator_name_node = Some(cap.node);
            } else if Some(cap.index) == bundle.cap_decorator_arg {
                decorator_arg_node = Some(cap.node);
            } else if Some(cap.index) == bundle.cap_decorator_receiver {
                decorator_receiver_node = Some(cap.node);
            } else if Some(cap.index) == bundle.cap_fetch {
                fetch_node = Some(cap.node);
            } else if Some(cap.index) == bundle.cap_fetch_url {
                fetch_url_node = Some(cap.node);
            } else if Some(cap.index) == bundle.cap_fetch_template {
                fetch_template_node = Some(cap.node);
            }
        }
        if let (Some((label, dnode)), Some(nnode)) = (def, name_node) {
            let name = source[nnode.byte_range()].to_string();
            let label = refine_label(lang, label, dnode, &name);
            let exported = is_exported(lang, dnode, &name);
            let heritage = heritage_of(lang, label, dnode, source);
            if let Some(kind) = scope_kind_for_label(label) {
                scopes.push(ScopeFact {
                    kind,
                    start_byte: dnode.start_byte() as u32,
                    end_byte: dnode.end_byte() as u32,
                });
            }
            defs.push(DefFact {
                label,
                name,
                start_line: dnode.start_position().row as u32 + 1,
                end_line: dnode.end_position().row as u32 + 1,
                exported,
                arg_count: def_arg_count(dnode),
                start_byte: dnode.start_byte() as u32,
                end_byte: dnode.end_byte() as u32,
                heritage,
            });
        } else if let Some(cnode) = call_node {
            let (receiver_node, args_node) = call_site_context(cnode);
            // JSX vira RefSite::Call (Tasks 5-6 do ciclo SP-fidelidade-react),
            // mas a origem JSX não sobrevive no RefSite em si — só aqui, no
            // parse, dá pra saber que a tag era `<Componente />` em vez de
            // uma call de verdade. Duas checagens: pai direto cobre a forma
            // simples (`<Botao />` — @call.name É a tag); avô cobre a forma
            // member (`<Ns.Botao />` — @call.name é o member_expression,
            // filho do member, que é o `name` field da tag).
            if cnode.parent().is_some_and(|p| is_jsx_tag(p.kind()))
                || cnode
                    .parent()
                    .and_then(|p| p.parent())
                    .is_some_and(|gp| is_jsx_tag(gp.kind()))
            {
                jsx_call_sites += 1;
            }
            refs.push(RefSite {
                kind: RefKind::Call,
                name: source[cnode.byte_range()].to_string(),
                receiver: receiver_node.map(|n| source[n.byte_range()].to_string()),
                arg_count: args_node.map(|a| a.named_child_count().min(u8::MAX as usize) as u8),
                line: cnode.start_position().row as u32 + 1,
                start_byte: cnode.start_byte() as u32,
                end_byte: cnode.end_byte() as u32,
            });
        } else if let Some(inode) = import_node {
            imports.extend(decompose_import(lang, inode, source));
        } else if let Some(anode) = access_node {
            // Dedup: um member/attribute/field usado como alvo de call já
            // virou RefSite::Call no braço acima (mesmo node, match
            // separado) — não duplica como Read/Write aqui. Duas checagens
            // porque cobrem casos diferentes: `is_call_function` é o node
            // em si sendo o alvo direto (0 hops); `is_swallowed_intermediate`
            // é um elo intermediário de uma cadeia composta (`svc.api` em
            // `svc.api.get()`, `this.a` em `this.a.b = 1`) cujo elo mais
            // externo termina em call ou write — ver docs das duas funções.
            if !is_call_function(anode) && !is_swallowed_intermediate(anode) {
                if let Some((recv_field, name_field)) = member_field_names(anode.kind()) {
                    if let (Some(recv), Some(nnode)) = (
                        anode.child_by_field_name(recv_field),
                        anode.child_by_field_name(name_field),
                    ) {
                        let kind = if is_write_target(anode) {
                            RefKind::Write
                        } else {
                            RefKind::Read
                        };
                        refs.push(RefSite {
                            kind,
                            name: source[nnode.byte_range()].to_string(),
                            receiver: Some(source[recv.byte_range()].to_string()),
                            arg_count: None,
                            line: nnode.start_position().row as u32 + 1,
                            start_byte: nnode.start_byte() as u32,
                            end_byte: nnode.end_byte() as u32,
                        });
                    }
                }
            }
        } else if let (Some(tnode), Some(snode)) = (impl_trait_node, impl_self_node) {
            pending_impl_heritage.push((
                source[snode.byte_range()].to_string(),
                source[tnode.byte_range()].to_string(),
            ));
        } else if let Some(snode) = scope_node {
            // Rust `impl_item` (com ou sem trait) — Class-scope que hospeda
            // os `function_item`/Method dentro dele (ver `cap_scope` em
            // `languages.rs`). Match separado do braço `impl.trait`/
            // `impl.self` acima: mesmo node pode satisfazer os dois
            // padrões da query (heritage e scope são preocupações
            // ortogonais), cada um vira seu próprio `Match` na iteração.
            scopes.push(ScopeFact {
                kind: ScopeKind::Class,
                start_byte: snode.start_byte() as u32,
                end_byte: snode.end_byte() as u32,
            });
            // Vínculo impl→tipo-alvo (SP3 Task 8, correção pós-review):
            // reaproveita o MESMO campo `type:` de `impl_item` que o braço
            // `impl.trait`/`impl.self` acima já lê para heritage — mas
            // aqui incondicionalmente (`impl S { .. }` sem trait também
            // tem campo `type:`, só não casa o padrão de heritage que
            // exige `trait:` presente). Sem query nova.
            if let Some(self_node) = snode.child_by_field_name("type") {
                impl_blocks.push(ImplBlock {
                    start_byte: snode.start_byte() as u32,
                    end_byte: snode.end_byte() as u32,
                    self_name: source[self_node.byte_range()].to_string(),
                });
            }
        } else if let (Some(dnode), Some(dname)) = (decorator_node, decorator_name_node) {
            // Side-channel SP7 T2: capture crua, sem interpretação (T3/T4
            // associam a defs por linha e interpretam rotas/tools).
            decorators.push(DecoratorCapture {
                name: source[dname.byte_range()].to_string(),
                arg: decorator_arg_node.map(|n| source[n.byte_range()].to_string()),
                receiver: decorator_receiver_node.map(|n| source[n.byte_range()].to_string()),
                line: dnode.start_position().row as u32 + 1,
                end_line: dnode.end_position().row as u32 + 1,
            });
        } else if let Some(fnode) = fetch_node {
            // Side-channel SP7 T2: fetch('literal') / fetch(`template`) —
            // string sem aspas, template COM backticks (query do oráculo).
            if let Some(url_node) = fetch_url_node.or(fetch_template_node) {
                fetch_calls.push(FetchCapture {
                    url: source[url_node.byte_range()].to_string(),
                    line: fnode.start_position().row as u32 + 1,
                });
            }
        }
    }
    for (self_name, trait_name) in pending_impl_heritage {
        if let Some(d) = defs.iter_mut().find(|d| d.name == self_name) {
            d.heritage.push(trait_name);
        }
    }
    defs.sort_by(|a, b| (a.start_line, a.name.as_str()).cmp(&(b.start_line, b.name.as_str())));
    refs.sort_by(|a, b| (a.line, a.name.as_str()).cmp(&(b.line, b.name.as_str())));
    imports.sort_by_key(|f| f.line);
    // Escopo maior primeiro em empate de início (Module sempre start_byte=0
    // e cobre o arquivo inteiro — deve vir antes de um def que também
    // comece em 0, ex.: arquivo cujo primeiro byte já é `def`/`class`).
    scopes.sort_by(|a, b| {
        a.start_byte
            .cmp(&b.start_byte)
            .then(b.end_byte.cmp(&a.end_byte))
    });
    impl_blocks.sort_by_key(|b| b.start_byte);
    decorators.sort_by_key(|d| d.line);
    fetch_calls.sort_by_key(|f| f.line);
    FileFacts {
        rel_path: rel_path.to_string(),
        lang,
        loc,
        defs,
        refs,
        imports,
        scopes,
        impl_blocks,
        decorators,
        fetch_calls,
        syntax_errors: tree.root_node().has_error(),
        jsx_call_sites,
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
                out.jsx_call_sites += f.jsx_call_sites;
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

    /// `(name, arg, receiver, line, end_line)` de um `DecoratorCapture`.
    type DecView<'a> = Vec<(&'a str, Option<&'a str>, Option<&'a str>, u32, u32)>;

    /// Projeção compacta de um `DecoratorCapture` p/ os asserts abaixo.
    fn dec_view(f: &FileFacts) -> DecView<'_> {
        f.decorators
            .iter()
            .map(|d| {
                (
                    d.name.as_str(),
                    d.arg.as_deref(),
                    d.receiver.as_deref(),
                    d.line,
                    d.end_line,
                )
            })
            .collect()
    }

    #[test]
    fn typescript_decorator_captures_side_channel() {
        // Forma do oráculo (TS): decorator de identifier-call, arg = primeira
        // string literal (sem aspas), sem receiver. @Post() sem arg → None.
        let f = facts(
            Lang::TypeScript,
            "@Controller('api')\nclass UserController {\n  @Get('users')\n  findAll() { return []; }\n\n  @Post()\n  create() { return null; }\n}\n",
        );
        assert_eq!(
            dec_view(&f),
            vec![
                ("Controller", Some("api"), None, 1, 1),
                ("Get", Some("users"), None, 3, 3),
                ("Post", None, None, 6, 6),
            ]
        );
        assert!(f.fetch_calls.is_empty());
    }

    #[test]
    fn python_decorator_captures_side_channel() {
        // Forma do oráculo (Python): decorator attribute-call com receiver
        // (@app.route). Bare decorators (@staticmethod) NÃO são capturados.
        let f = facts(
            Lang::Python,
            "@app.route('/users')\ndef users():\n    return []\n\n@mcp.tool()\ndef do_thing():\n    pass\n\n@router.get('/items')\nasync def items():\n    return []\n\n@staticmethod\ndef plain():\n    pass\n",
        );
        assert_eq!(
            dec_view(&f),
            vec![
                ("route", Some("/users"), Some("app"), 1, 1),
                ("tool", None, Some("mcp"), 5, 5),
                ("get", Some("/items"), Some("router"), 9, 9),
            ]
        );
    }

    #[test]
    fn rust_tool_attribute_captures_side_channel() {
        // Extensão aditiva SP7 (decisão 4): só `#[tool(...)]` é capturado
        // (#eq? filtra #[derive]/#[serde]/...); arg = token_tree CRU com
        // parênteses (T4 extrai description por regex). Multi-linha (forma
        // do rmcp no nosso server.rs): end_line = linha do `)]`.
        let f = facts(
            Lang::Rust,
            "#[derive(Debug)]\nstruct S;\n\n#[tool(description = \"faz x\")]\nfn my_tool() {}\n\n#[tool(\n    name = \"outra\",\n    description = \"multi\"\n)]\nfn other_tool() {}\n",
        );
        assert_eq!(
            dec_view(&f),
            vec![
                ("tool", Some("(description = \"faz x\")"), None, 4, 4),
                (
                    "tool",
                    Some("(\n    name = \"outra\",\n    description = \"multi\"\n)"),
                    None,
                    7,
                    10,
                ),
            ]
        );
    }

    #[test]
    fn ts_and_js_fetch_captures_side_channel() {
        // Só o global fetch() com string literal (sem aspas) ou template
        // (COM backticks, `normalize_fetch_url` remove depois). Wrappers
        // (myFetch) e receivers (axios.get) ficam fora (decisão 2 do SP7);
        // fetch(variável) não tem URL estática.
        let f = facts(
            Lang::TypeScript,
            "const id = 1;\nfetch('/api/users');\nfetch(`/api/items/${id}`);\nmyFetch('/nope');\naxios.get('/nope');\nfetch(dynamicUrl);\n",
        );
        assert_eq!(
            f.fetch_calls,
            vec![
                FetchCapture {
                    url: "/api/users".to_string(),
                    line: 2,
                },
                FetchCapture {
                    url: "`/api/items/${id}`".to_string(),
                    line: 3,
                },
            ]
        );
        assert!(f.decorators.is_empty());

        let g = facts(Lang::JavaScript, "fetch('/api/x');\n");
        assert_eq!(
            g.fetch_calls,
            vec![FetchCapture {
                url: "/api/x".to_string(),
                line: 1,
            }]
        );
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
    fn jsx_simples_vira_free_call_sem_receiver_nem_aridade() {
        let f = facts(
            Lang::Tsx,
            "export function ChartActions() {\n  return <FilterWrapper />;\n}\n",
        );
        let site = f
            .refs
            .iter()
            .find(|r| r.name == "FilterWrapper")
            .expect("site de FilterWrapper");
        assert_eq!(site.kind, RefKind::Call);
        assert!(site.receiver.is_none(), "JSX simples nao tem receiver");
        // Aridade desconhecida: JSX usa atributos, nao argumentos posicionais.
        assert!(site.arg_count.is_none());
    }

    #[test]
    fn jsx_member_leva_receiver() {
        let f = facts(
            Lang::Tsx,
            "export function A() {\n  return <Ns.Botao />;\n}\n",
        );
        let site = f
            .refs
            .iter()
            .find(|r| r.name == "Botao")
            .expect("site de Botao");
        assert_eq!(site.kind, RefKind::Call);
        assert_eq!(site.receiver.as_deref(), Some("Ns"));
    }

    #[test]
    fn jsx_com_fechamento_gera_um_site_so() {
        let f = facts(
            Lang::Tsx,
            "export function A() {\n  return <Baz>oi</Baz>;\n}\n",
        );
        let n = f.refs.iter().filter(|r| r.name == "Baz").count();
        assert_eq!(n, 1, "esperado 1 site para <Baz>oi</Baz>, veio {n}");
    }

    #[test]
    fn intrinsecos_nao_geram_site() {
        let f = facts(
            Lang::Tsx,
            "export function A() {\n  return <div><span>x</span></div>;\n}\n",
        );
        assert!(f.refs.iter().all(|r| r.name != "div" && r.name != "span"));
    }

    #[test]
    fn jsx_member_nao_duplica_em_read_fantasma() {
        // Trabalho extra (review da Task 5): o padrão genérico pré-existente
        // `(member_expression) @access.node` casa QUALQUER member_expression
        // do arquivo, inclusive o que agora vive dentro do campo `name:` de
        // uma tag JSX (`<Ns.Botao />`). Sem ensinar `is_call_function`/
        // `is_swallowed_intermediate` a reconhecer a tag JSX como contexto
        // call-like, esse mesmo node member_expression gera DOIS RefSite:
        // o Call correto (via @call.name/@access.node da query JSX) e um
        // Read fantasma (via @access.node do padrão genérico) — a mesma
        // informação contada 2x. Este teste prova que sumiu: exatamente 1
        // site para "Botao", e é um Call.
        let f = facts(
            Lang::Tsx,
            "export function A() {\n  return <Ns.Botao />;\n}\n",
        );
        let botao: Vec<&RefSite> = f.refs.iter().filter(|r| r.name == "Botao").collect();
        assert_eq!(
            botao.len(),
            1,
            "esperado exatamente 1 RefSite para Botao, veio {:?}",
            botao
        );
        assert_eq!(botao[0].kind, RefKind::Call);
    }

    #[test]
    fn jsx_membro_2_niveis_nao_gera_read_fantasma_nem_call() {
        // Fix round 1 (review real): `<Ns.Sub.Botao />` NÃO é hipotético —
        // `JSX_SUFFIX` só captura `@call.name`/`@access.node` pra forma
        // member de 1 nível (`object: (identifier)`), então esta tag de
        // 2 níveis não gera Call nenhum (a query nunca produz `@call.name`
        // pra ela). Mas o padrão genérico `(member_expression) @access.node`
        // de `TS_QUERY` casa os DOIS member_expression da cadeia
        // ("Ns.Sub.Botao" e "Ns.Sub" internos) como matches separados, sem
        // filtro de profundidade — sem a extensão de `is_call_function`/
        // `is_swallowed_intermediate` pra reconhecer tag JSX como
        // terminação, isso vazava dois `RefSite::Read` fantasma
        // (`Read{name:"Botao", receiver:"Ns.Sub"}` e
        // `Read{name:"Sub", receiver:"Ns"}`) — mesma família de ruído do
        // defeito de 1 nível que esta task corrigiu. O comportamento atual
        // (zero RefSite pra essa tag) é o resultado líquido pretendido: sem
        // Call (fora do escopo da query) e sem Read fantasma. Pin de teste
        // pra essa combinação não regredir em silêncio.
        let f = facts(
            Lang::Tsx,
            "export function A() {\n  return <Ns.Sub.Botao />;\n}\n",
        );
        let sites: Vec<&RefSite> = f
            .refs
            .iter()
            .filter(|r| r.name == "Botao" || r.name == "Sub")
            .collect();
        assert!(
            sites.is_empty(),
            "esperado zero RefSite para <Ns.Sub.Botao />, veio {:?}",
            sites
        );
    }

    #[test]
    fn jsx_member_javascript_gera_um_call_so() {
        // Fix round 1 (review real): o defeito do Read fantasma (pin de
        // teste em `jsx_member_nao_duplica_em_read_fantasma`, só
        // `Lang::Tsx`) também existe em `Lang::JavaScript`
        // (`.js`/`.jsx`) — `JS_QUERY_COM_JSX` usa o mesmo `JSX_SUFFIX`, e
        // `is_call_function`/`is_swallowed_intermediate`/
        // `call_site_context` não ramificam por `Lang`. Este teste fixa a
        // cobertura permanentemente (o teste equivalente usado pra
        // verificar isso durante a Task 6 era temporário e foi removido
        // antes do commit).
        let f = facts(
            Lang::JavaScript,
            "function A() {\n  return <Ns.Botao />;\n}\n",
        );
        let botao: Vec<&RefSite> = f.refs.iter().filter(|r| r.name == "Botao").collect();
        assert_eq!(
            botao.len(),
            1,
            "esperado exatamente 1 RefSite para Botao, veio {:?}",
            botao
        );
        assert_eq!(botao[0].kind, RefKind::Call);
        assert_eq!(botao[0].receiver.as_deref(), Some("Ns"));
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
        // SP3 Task 10: `new App()` agora também é um `RefSite::Call` (nome
        // "App", sem receiver) — não existia antes da extensão de
        // `new_expression` em `languages.rs`/`parse.rs`. Ordenado antes de
        // "run" na mesma linha (sort por (line, name), "App" < "run").
        assert_eq!(c, vec![("format", 3), ("App", 11), ("run", 11)]);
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
                // SP3 Task 3: `count: u32` no corpo do struct agora também
                // é um DefFact (Property) — não existia até esta task.
                ("count", NodeLabel::Property, false),
                ("tick", NodeLabel::Method, true),
                ("log", NodeLabel::Function, false),
                ("main", NodeLabel::Function, true),
            ]
        );
        // SP3 Task 3: `self.count += 1` (Write) e o `self.count` lido como
        // argumento de `log(...)` (Read) agora também aparecem em `refs`
        // (antes só existiam Call sites) — daí "count" aparecer 2x.
        // HOTFIX (fast-follow SP3 #2): `Engine { count: 0 }` (struct-literal
        // em `let mut e = Engine { count: 0 };`, linha 17) agora também é
        // capturado como `RefSite::Call{name:"Engine", receiver:None}` — não
        // existia até este hotfix (mesmo efeito colateral esperado e aceito
        // documentado pela extensão análoga de `new_expression`, Task 10).
        let c: Vec<(&str, u32)> = f.refs.iter().map(|c| (c.name.as_str(), c.line)).collect();
        assert_eq!(
            c,
            vec![
                ("count", 7),
                ("count", 8),
                ("log", 8),
                ("Engine", 17),
                ("tick", 18)
            ]
        );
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
    fn file_facts_imports_and_refs_start_empty() {
        let f = facts(Lang::Python, "def top():\n    pass\n");
        assert!(f.imports.is_empty());
        assert!(f.refs.is_empty());
        assert_eq!(f.jsx_call_sites, 0);
    }

    // --- SP3 Task 4: captura real de ScopeFact (Module/Class/Function) ---

    #[test]
    fn python_scopes_module_and_function() {
        let src = "def top():\n    pass\n";
        let f = facts(Lang::Python, src);
        let k: Vec<ScopeKind> = f.scopes.iter().map(|s| s.kind).collect();
        assert_eq!(k, vec![ScopeKind::Module, ScopeKind::Function]);
        // Module cobre o arquivo inteiro.
        assert_eq!(f.scopes[0].start_byte, 0);
        assert_eq!(f.scopes[0].end_byte, src.len() as u32);
        // Function do "top" tem o mesmo range do próprio DefFact.
        let top = &f.defs[0];
        assert_eq!(f.scopes[1].start_byte, top.start_byte);
        assert_eq!(f.scopes[1].end_byte, top.end_byte);
    }

    #[test]
    fn python_scopes_nested_class_and_method() {
        let src = "class Greeter:\n    def greet(self):\n        pass\n";
        let f = facts(Lang::Python, src);
        let k: Vec<ScopeKind> = f.scopes.iter().map(|s| s.kind).collect();
        // Module primeiro (maior span), depois Class (engloba o arquivo
        // inteiro exceto talvez trailing newline), depois Function
        // (aninhada dentro da Class) — ordenados por start_byte asc, span
        // desc em empate.
        assert_eq!(
            k,
            vec![ScopeKind::Module, ScopeKind::Class, ScopeKind::Function]
        );
        let class_scope = f.scopes[1];
        let fn_scope = f.scopes[2];
        // Function (greet) está estritamente contida na Class (Greeter).
        assert!(fn_scope.start_byte >= class_scope.start_byte);
        assert!(fn_scope.end_byte <= class_scope.end_byte);
    }

    #[test]
    fn typescript_scopes_class_with_method_and_sibling_function() {
        let src = "class Registry {\n  register(fn: () => void): void {\n    fn();\n  }\n}\n\nfunction free(): void {}\n";
        let f = facts(Lang::TypeScript, src);
        let k: Vec<ScopeKind> = f.scopes.iter().map(|s| s.kind).collect();
        assert_eq!(
            k,
            vec![
                ScopeKind::Module,
                ScopeKind::Class,
                ScopeKind::Function,
                ScopeKind::Function
            ]
        );
        let class_scope = f.scopes[1];
        let method_scope = f.scopes[2];
        let free_fn_scope = f.scopes[3];
        assert!(method_scope.start_byte >= class_scope.start_byte);
        assert!(method_scope.end_byte <= class_scope.end_byte);
        // A função livre (`free`) NÃO está contida na Class.
        assert!(
            free_fn_scope.start_byte >= class_scope.end_byte
                || free_fn_scope.end_byte <= class_scope.start_byte
        );
    }

    #[test]
    fn rust_scopes_impl_block_hosts_method_with_or_without_trait() {
        // impl SEM trait (`impl Engine`) também precisa virar Class-scope
        // (não só `impl Trait for S`) — é o caso comum de método inerente.
        let src = "struct Engine {\n    count: u32,\n}\n\nimpl Engine {\n    fn tick(&mut self) {\n        self.count += 1;\n    }\n}\n";
        let f = facts(Lang::Rust, src);
        let k: Vec<ScopeKind> = f.scopes.iter().map(|s| s.kind).collect();
        // Module, Class (struct Engine — sem métodos dentro), Class (impl
        // Engine, hospeda tick), Function (tick, aninhada no impl).
        assert_eq!(
            k,
            vec![
                ScopeKind::Module,
                ScopeKind::Class,
                ScopeKind::Class,
                ScopeKind::Function
            ]
        );
        let impl_scope = f.scopes[2];
        let tick_scope = f.scopes[3];
        assert!(tick_scope.start_byte >= impl_scope.start_byte);
        assert!(tick_scope.end_byte <= impl_scope.end_byte);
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
                // SP3 Task 3: Property novo, sem campo `parameters` → None.
                ("count", None),
                ("tick", Some(1)),
                ("log", Some(1)),
                ("main", Some(0)),
            ]
        );
    }

    // --- SP3 Task 8 (correção pós-review): ImplBlock captura self_name
    // com e sem trait, sem query nova (reaproveita @scope.node) ---

    #[test]
    fn rust_impl_blocks_capture_self_name_with_and_without_trait() {
        let f = facts(
            Lang::Rust,
            "struct Dog;\n\nimpl Dog {\n    fn bark(&self) {}\n}\n\ntrait Greetable {\n    fn greet(&self);\n}\n\nimpl Greetable for Dog {\n    fn greet(&self) {}\n}\n",
        );
        let names: Vec<&str> = f.impl_blocks.iter().map(|b| b.self_name.as_str()).collect();
        assert_eq!(names, vec!["Dog", "Dog"]);
        let bark = f.defs.iter().find(|d| d.name == "bark").unwrap();
        let greet = f.defs.iter().find(|d| d.name == "greet").unwrap();
        assert!(
            f.impl_blocks[0].start_byte <= bark.start_byte
                && bark.end_byte <= f.impl_blocks[0].end_byte
        );
        assert!(
            f.impl_blocks[1].start_byte <= greet.start_byte
                && greet.end_byte <= f.impl_blocks[1].end_byte
        );
    }

    #[test]
    fn non_rust_languages_never_populate_impl_blocks() {
        let f = facts(
            Lang::Python,
            "class Dog:\n    def bark(self):\n        pass\n",
        );
        assert!(f.impl_blocks.is_empty());
    }

    // heritage_not_yet_captured_stays_empty (SP3 Task 1) foi substituído
    // pelos testes de heritage reais da Task 3 (ver seção correspondente
    // abaixo) — o comentário original já avisava que a captura real viria
    // nesta task.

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

    // --- SP3 Task 3: receivers, ACCESSES sites, property defs, heranças ---

    /// (kind, name, receiver, arg_count, line) — forma achatada de um
    /// `RefSite` usada nos asserts de vetores da Task 3 (menos ruído visual
    /// que comparar `RefSite` completo campo a campo).
    type RefTuple<'a> = (RefKind, &'a str, Option<&'a str>, Option<u8>, u32);

    fn ref_tuple(r: &RefSite) -> RefTuple<'_> {
        (
            r.kind,
            r.name.as_str(),
            r.receiver.as_deref(),
            r.arg_count,
            r.line,
        )
    }

    #[test]
    fn python_call_receivers_and_arity() {
        let f = facts(
            Lang::Python,
            "def f(a, b):\n    return a + b\n\nclass Greeter:\n    def greet(self):\n        obj.m()\n        self.helper()\n        models.User()\n        f(1, 2)\n        f()\n",
        );
        let refs: Vec<_> = f.refs.iter().map(ref_tuple).collect();
        assert_eq!(
            refs,
            vec![
                (RefKind::Call, "m", Some("obj"), Some(0), 6),
                (RefKind::Call, "helper", Some("self"), Some(0), 7),
                (RefKind::Call, "User", Some("models"), Some(0), 8),
                (RefKind::Call, "f", None, Some(2), 9),
                (RefKind::Call, "f", None, Some(0), 10),
            ]
        );
        // Dedup: nenhum dos calls com receiver também vira Read do receiver.
        assert!(f.refs.iter().all(|r| r.kind == RefKind::Call));
    }

    #[test]
    fn python_call_receiver_is_not_also_read() {
        // Vetor explícito de dedup: obj.m() (Call) e obj.other (Read) usam o
        // mesmo receiver "obj" — o Call NÃO deve gerar um Read extra de "m".
        let f = facts(
            Lang::Python,
            "def use():\n    obj.m()\n    return obj.other\n",
        );
        let refs: Vec<(RefKind, &str, Option<&str>)> = f
            .refs
            .iter()
            .map(|r| (r.kind, r.name.as_str(), r.receiver.as_deref()))
            .collect();
        assert_eq!(
            refs,
            vec![
                (RefKind::Call, "m", Some("obj")),
                (RefKind::Read, "other", Some("obj")),
            ]
        );
    }

    #[test]
    fn python_access_sites_read_write() {
        let f = facts(
            Lang::Python,
            "class Greeter:\n    def __init__(self):\n        self.total = 0\n\n    def add(self, x):\n        self.total += x\n        return self.total\n",
        );
        let refs: Vec<(RefKind, &str, Option<&str>, u32)> = f
            .refs
            .iter()
            .map(|r| (r.kind, r.name.as_str(), r.receiver.as_deref(), r.line))
            .collect();
        assert_eq!(
            refs,
            vec![
                (RefKind::Write, "total", Some("self"), 3),
                (RefKind::Write, "total", Some("self"), 6),
                (RefKind::Read, "total", Some("self"), 7),
            ]
        );
        // __init__ continua Method (paridade com o oráculo), não Constructor.
        let init = f.defs.iter().find(|d| d.name == "__init__").unwrap();
        assert_eq!(init.label, NodeLabel::Method);
    }

    #[test]
    fn python_class_attribute_is_property() {
        let f = facts(
            Lang::Python,
            "class Greeter:\n    total = 0\n\n    def method(self):\n        local = 1\n        return local\n",
        );
        let d: Vec<(&str, NodeLabel)> = f.defs.iter().map(|d| (d.name.as_str(), d.label)).collect();
        assert_eq!(
            d,
            vec![
                ("Greeter", NodeLabel::Class),
                ("total", NodeLabel::Property),
                ("method", NodeLabel::Method),
            ]
        );
        // Atribuição local dentro do método não é Property nem ACCESSES
        // (identificador solto, sem receiver — fora de escopo por ora).
        assert!(f.refs.is_empty());
    }

    #[test]
    fn python_heritage_multiple_bases() {
        let f = facts(
            Lang::Python,
            "class A:\n    pass\n\nclass B(A):\n    pass\n\nclass C(A, B):\n    pass\n",
        );
        let h: Vec<(&str, &[String])> = f
            .defs
            .iter()
            .map(|d| (d.name.as_str(), d.heritage.as_slice()))
            .collect();
        assert_eq!(
            h,
            vec![
                ("A", &[] as &[String]),
                ("B", &["A".to_string()] as &[String]),
                ("C", &["A".to_string(), "B".to_string()] as &[String]),
            ]
        );
    }

    #[test]
    fn typescript_call_receivers_and_arity() {
        let f = facts(
            Lang::TypeScript,
            "class Registry {\n  run(): void {\n    this.run();\n    svc.api.get();\n  }\n}\n\nfunction f(a: number, b: number): number {\n  return a + b;\n}\n\nfunction g(): void {\n  f(1, 2);\n  f();\n}\n",
        );
        let calls: Vec<RefTuple<'_>> = f
            .refs
            .iter()
            .filter(|r| r.kind == RefKind::Call)
            .map(ref_tuple)
            .collect();
        assert_eq!(
            calls,
            vec![
                (RefKind::Call, "run", Some("this"), Some(0), 3),
                (RefKind::Call, "get", Some("svc.api"), Some(0), 4),
                (RefKind::Call, "f", None, Some(2), 13),
                (RefKind::Call, "f", None, Some(0), 14),
            ]
        );
    }

    // --- SP3 Task 10: `new X()` TS/JS — extensão de captura de
    // `new_expression`, confirmada empiricamente via `to_sexp()` real antes
    // de implementar (ver `languages.rs`): `constructor:` simples (um
    // `identifier`) vira um `RefSite::Call` comum, SEM receiver (a "forma
    // construtora" é resolução em `resolve::free_calls`, Task 10, não um
    // receiver de verdade) mas COM aridade real (via o campo `arguments` do
    // próprio `new_expression`, mesma extração de free call).

    #[test]
    fn typescript_new_expression_is_receiverless_call_with_arity() {
        let f = facts(
            Lang::TypeScript,
            "class Foo {}\n\nfunction make() {\n  new Foo(1, 2);\n  new Foo();\n}\n",
        );
        let calls: Vec<RefTuple<'_>> = f
            .refs
            .iter()
            .filter(|r| r.kind == RefKind::Call)
            .map(ref_tuple)
            .collect();
        assert_eq!(
            calls,
            vec![
                (RefKind::Call, "Foo", None, Some(2), 4),
                (RefKind::Call, "Foo", None, Some(0), 5),
            ]
        );
    }

    #[test]
    fn javascript_new_expression_is_receiverless_call_with_arity() {
        let f = facts(
            Lang::JavaScript,
            "class Foo {}\n\nfunction make() {\n  new Foo(1, 2);\n}\n",
        );
        let calls: Vec<RefTuple<'_>> = f
            .refs
            .iter()
            .filter(|r| r.kind == RefKind::Call)
            .map(ref_tuple)
            .collect();
        assert_eq!(calls, vec![(RefKind::Call, "Foo", None, Some(2), 4)]);
    }

    #[test]
    fn typescript_new_expression_with_compound_constructor_not_captured() {
        // `new ns.Bar()` — `constructor:` é um `member_expression`, não um
        // `identifier` simples; a query aditiva desta task SÓ casa o caso
        // simples (mesmo YAGNI dos casos 1/5 de `receiver_calls.rs`) — sem
        // `RefSite::Call` para "Bar". Nota (achado de investigação, não
        // regressão desta task): o `member_expression) @access.node`
        // pré-existente ainda casa `ns.Bar` incondicionalmente (não
        // reconhece `new_expression` como terminação de cadeia), então um
        // `RefSite::Read{name:"Bar", receiver:"ns"}` fantasma já era (e
        // continua sendo) emitido — comportamento herdado, fora do escopo
        // desta task consertar (ver docstring de `is_swallowed_intermediate`).
        let f = facts(Lang::TypeScript, "new ns.Bar();\n");
        assert!(!f.refs.iter().any(|r| r.kind == RefKind::Call));
    }

    #[test]
    fn typescript_compound_receiver_no_intermediate_leak() {
        // Achado de revisão real (não hipotético): um dedup ingênuo que só
        // olha o pai DIRETO do node não reconhece o `member_expression`
        // interno `svc.api` (em `svc.api.get()`) como parte da cadeia que
        // desemboca no Call `get()` — ele vaza como
        // RefSite::Read{name:"api", receiver:"svc"} fantasma, já que a
        // mesma informação já está, em texto cru, no `receiver:
        // Some("svc.api")` do próprio Call (duplicar seria contar o mesmo
        // fato 2x). `is_swallowed_intermediate` (ver `parse.rs`) sobe a
        // cadeia pra reconhecer esse caso. Este teste afirma a LISTA
        // COMPLETA de `refs` (sem `.filter(kind == Call)`, ao contrário de
        // `typescript_call_receivers_and_arity` acima) exatamente pra
        // deixar um eventual vazamento visível na suíte, não escondido.
        let f = facts(Lang::TypeScript, "function g() {\n  svc.api.get();\n}\n");
        let refs: Vec<(RefKind, &str, Option<&str>)> = f
            .refs
            .iter()
            .map(|r| (r.kind, r.name.as_str(), r.receiver.as_deref()))
            .collect();
        assert_eq!(refs, vec![(RefKind::Call, "get", Some("svc.api"))]);
    }

    #[test]
    fn typescript_chained_write_no_intermediate_leak() {
        // Mesma classe de achado do teste acima, mas para write encadeado:
        // sem `is_swallowed_intermediate`, o `member_expression` interno
        // `this.a` (em `this.a.b = 1`) vazaria como
        // RefSite::Read{name:"a", receiver:"this"} fantasma.
        let f = facts(Lang::TypeScript, "function g() {\n  this.a.b = 1;\n}\n");
        let refs: Vec<(RefKind, &str, Option<&str>)> = f
            .refs
            .iter()
            .map(|r| (r.kind, r.name.as_str(), r.receiver.as_deref()))
            .collect();
        assert_eq!(refs, vec![(RefKind::Write, "b", Some("this.a"))]);
    }

    #[test]
    fn typescript_access_sites_read_write() {
        let f = facts(
            Lang::TypeScript,
            "class Counter {\n  m(): number {\n    this.count = 1;\n    return this.count;\n  }\n}\n",
        );
        let refs: Vec<(RefKind, &str, Option<&str>, u32)> = f
            .refs
            .iter()
            .map(|r| (r.kind, r.name.as_str(), r.receiver.as_deref(), r.line))
            .collect();
        assert_eq!(
            refs,
            vec![
                (RefKind::Write, "count", Some("this"), 3),
                (RefKind::Read, "count", Some("this"), 4),
            ]
        );
    }

    #[test]
    fn typescript_property_and_constructor() {
        let f = facts(
            Lang::TypeScript,
            "class Widget {\n  count: number;\n\n  constructor() {\n    this.count = 0;\n  }\n}\n",
        );
        let d: Vec<(&str, NodeLabel, Option<u8>)> = f
            .defs
            .iter()
            .map(|d| (d.name.as_str(), d.label, d.arg_count))
            .collect();
        assert_eq!(
            d,
            vec![
                ("Widget", NodeLabel::Class, None),
                ("count", NodeLabel::Property, None),
                ("constructor", NodeLabel::Constructor, Some(0)),
            ]
        );
        let writes: Vec<(RefKind, &str, Option<&str>)> = f
            .refs
            .iter()
            .map(|r| (r.kind, r.name.as_str(), r.receiver.as_deref()))
            .collect();
        assert_eq!(writes, vec![(RefKind::Write, "count", Some("this"))]);
    }

    #[test]
    fn javascript_class_field_is_property() {
        // Achado de revisão: a query nova de Property em JS (`field_definition
        // property: (property_identifier)`) não tinha nenhum teste de
        // extração real — só a checagem genérica de que a query compila
        // (`all_bundles_compile_and_resolve_captures`). JS usa um node kind
        // DIFERENTE do TS pra campo de classe (`field_definition`/campo
        // `property`, vs. `public_field_definition`/campo `name` do TS —
        // confirmado via `to_sexp()` real antes de escrever a query, ver
        // relatório) — por isso precisa do próprio teste, não basta o de TS.
        let f = facts(
            Lang::JavaScript,
            "class Widget {\n  count = 0;\n\n  constructor() {\n    this.count = 1;\n  }\n}\n",
        );
        let d: Vec<(&str, NodeLabel)> = f.defs.iter().map(|d| (d.name.as_str(), d.label)).collect();
        assert_eq!(
            d,
            vec![
                ("Widget", NodeLabel::Class),
                ("count", NodeLabel::Property),
                ("constructor", NodeLabel::Constructor),
            ]
        );
        let writes: Vec<(RefKind, &str, Option<&str>)> = f
            .refs
            .iter()
            .map(|r| (r.kind, r.name.as_str(), r.receiver.as_deref()))
            .collect();
        assert_eq!(writes, vec![(RefKind::Write, "count", Some("this"))]);
    }

    #[test]
    fn typescript_heritage_extends_before_implements() {
        let f = facts(Lang::TypeScript, "class B extends A implements I, J {\n}\n");
        assert_eq!(
            f.defs[0].heritage,
            vec!["A".to_string(), "I".to_string(), "J".to_string()]
        );
    }

    #[test]
    fn rust_call_receivers_and_arity() {
        let f = facts(
            Lang::Rust,
            "struct Cfg;\n\nimpl Cfg {\n    fn load(&self) {}\n}\n\nstruct Api;\n\nimpl Api {\n    fn new() -> Api {\n        Api\n    }\n}\n\nfn f(a: u32, b: u32) -> u32 {\n    a + b\n}\n\nfn g() {\n    let cfg = Cfg;\n    cfg.load();\n    Api::new();\n    f(1, 2);\n    f();\n}\n",
        );
        let calls: Vec<RefTuple<'_>> = f
            .refs
            .iter()
            .filter(|r| r.kind == RefKind::Call)
            .map(ref_tuple)
            .collect();
        assert_eq!(
            calls,
            vec![
                (RefKind::Call, "load", Some("cfg"), Some(0), 21),
                (RefKind::Call, "new", Some("Api"), Some(0), 22),
                (RefKind::Call, "f", None, Some(2), 23),
                (RefKind::Call, "f", None, Some(0), 24),
            ]
        );
    }

    // --- HOTFIX (fast-follow SP3 #2): `struct_expression` Rust (`Point { x:
    // 1, y: 2 }`) como call site implícito — mirror exato do padrão
    // `new_expression` da Task 10 (ver `typescript_new_expression_is_
    // receiverless_call_with_arity` acima e docstring de `languages.rs`).
    // Confirmado empiricamente via `to_sexp()` real (probe descartável,
    // revertido antes deste commit): `Point { x: 1, y: 2 }` ⇒
    // `struct_expression name: (type_identifier) body: (field_initializer_
    // list ...)` — SEM campo `arguments` (structs usam `field_initializer_
    // list`, não posicional), então `arg_count` fica `None` (aridade
    // desconhecida, não elimina candidatos — mesma convenção já usada em
    // todo o pipeline). Sem receiver (é uma "forma construtora", igual
    // `new_expression`) — a resolução de fato ("Point" aponta pro Struct)
    // acontece em `resolve::free_calls::try_scope_chain`, sem NENHUMA
    // mudança nesse arquivo (ver teste de integração em `free_calls.rs`).

    #[test]
    fn rust_struct_expression_is_receiverless_call_no_arity() {
        let f = facts(
            Lang::Rust,
            "struct Point {\n    x: i32,\n    y: i32,\n}\n\nfn make() {\n    Point { x: 1, y: 2 };\n}\n",
        );
        let calls: Vec<RefTuple<'_>> = f
            .refs
            .iter()
            .filter(|r| r.kind == RefKind::Call)
            .map(ref_tuple)
            .collect();
        assert_eq!(calls, vec![(RefKind::Call, "Point", None, None, 7)]);
    }

    #[test]
    fn rust_struct_expression_assigned_to_variable_is_call() {
        let f = facts(
            Lang::Rust,
            "struct Point {\n    x: i32,\n    y: i32,\n}\n\nfn make() {\n    let p = Point { x: 1, y: 2 };\n}\n",
        );
        let calls: Vec<RefTuple<'_>> = f
            .refs
            .iter()
            .filter(|r| r.kind == RefKind::Call)
            .map(ref_tuple)
            .collect();
        assert_eq!(calls, vec![(RefKind::Call, "Point", None, None, 7)]);
    }

    #[test]
    fn rust_empty_struct_expression_is_call() {
        let f = facts(
            Lang::Rust,
            "struct Empty;\n\nfn make() {\n    Empty {};\n}\n",
        );
        let calls: Vec<RefTuple<'_>> = f
            .refs
            .iter()
            .filter(|r| r.kind == RefKind::Call)
            .map(ref_tuple)
            .collect();
        assert_eq!(calls, vec![(RefKind::Call, "Empty", None, None, 4)]);
    }

    #[test]
    fn rust_access_sites_and_property_def() {
        let f = facts(
            Lang::Rust,
            "struct Engine {\n    count: u32,\n}\n\nimpl Engine {\n    fn tick(&mut self) {\n        self.count = 1;\n        self.count += 1;\n        let _x = self.count;\n    }\n}\n",
        );
        let d: Vec<(&str, NodeLabel)> = f.defs.iter().map(|d| (d.name.as_str(), d.label)).collect();
        assert_eq!(
            d,
            vec![
                ("Engine", NodeLabel::Struct),
                ("count", NodeLabel::Property),
                ("tick", NodeLabel::Method),
            ]
        );
        let refs: Vec<(RefKind, &str, Option<&str>, u32)> = f
            .refs
            .iter()
            .map(|r| (r.kind, r.name.as_str(), r.receiver.as_deref(), r.line))
            .collect();
        assert_eq!(
            refs,
            vec![
                (RefKind::Write, "count", Some("self"), 7),
                (RefKind::Write, "count", Some("self"), 8),
                (RefKind::Read, "count", Some("self"), 9),
            ]
        );
    }

    #[test]
    fn rust_heritage_from_impl_trait_for() {
        // Achado de revisão real (Task 4): a versão anterior deste teste
        // punha o método `m` num impl INERENTE separado (`impl S { fn
        // m(&self) {} }`), deixando `impl Trait for S {}` vazio — ou seja,
        // nunca comprovava, rodando o parser de verdade, que o MESMO node
        // `impl_item` que carrega heritage (`impl.trait`/`impl.self`,
        // Task 3) também casa `@scope.node` (Task 4) quando tem um método
        // dentro. Este fixture põe `m` DENTRO do `impl Trait for S` —
        // único jeito de provar que os dois padrões da query convivem no
        // mesmo node sem um suprimir o outro.
        let src = "trait Trait {}\n\nstruct S;\n\nimpl Trait for S {\n    fn m(&self) {}\n}\n";
        let f = facts(Lang::Rust, src);
        let s = f.defs.iter().find(|d| d.name == "S").unwrap();
        assert_eq!(s.heritage, vec!["Trait".to_string()]);
        let trait_def = f.defs.iter().find(|d| d.name == "Trait").unwrap();
        assert_eq!(trait_def.heritage, Vec::<String>::new());

        // `impl Trait for S { ... }` também precisa gerar um Class-scope
        // cobrindo `m` — o caso sem trait já é provado por
        // `rust_scopes_impl_block_hosts_method_with_or_without_trait`;
        // faltava o caso COM trait.
        let m = f.defs.iter().find(|d| d.name == "m").unwrap();
        let enclosing = f
            .scopes
            .iter()
            .find(|sc| {
                sc.kind == ScopeKind::Class
                    && sc.start_byte <= m.start_byte
                    && m.end_byte <= sc.end_byte
            })
            .unwrap_or_else(|| {
                panic!(
                    "esperava Class-scope cobrindo o método m; scopes={:?}",
                    f.scopes
                )
            });
        let span = &src[enclosing.start_byte as usize..enclosing.end_byte as usize];
        assert!(span.starts_with("impl Trait for S"), "span era {span:?}");
        assert!(span.contains("fn m"), "span era {span:?}");
    }
}
