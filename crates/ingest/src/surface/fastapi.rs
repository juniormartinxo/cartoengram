//! Porte de `route-extractors/fastapi-router-bindings.ts` (extração por
//! arquivo, regex sobre o CONTEÚDO) e da resolução cross-file de prefixos
//! de `pipeline-phases/parse-impl.ts:1151-1333` do oráculo.
//!
//! Chaves de módulo em dois níveis p/ evitar vazamento de prefixo entre
//! módulos homônimos (`api/users.py` vs `admin/users.py`): short key =
//! basename sem `.py`; long key = `<dir-pai>/<basename>`.

use super::decorators::DecoratorRoute;
use super::route_path::normalize_extracted_route_path;
use hashbrown::HashMap;
use regex::Regex;
use std::sync::LazyLock;

/// Um site `<host>.include_router(<routerExpr>, prefix='/x')`.
#[derive(Debug, Clone, PartialEq)]
pub struct RouterInclude {
    pub file_path: String,
    /// Texto cru do 1º argumento: `<module>.router` (Shape A) ou nome local
    /// (Shape B).
    pub router_expr: String,
    pub prefix: String,
    pub line: u32,
}

/// Um `from <module> import router [as <alias>]`.
#[derive(Debug, Clone, PartialEq)]
pub struct RouterImport {
    pub file_path: String,
    pub local_name: String,
    /// Short key (último segmento do módulo).
    pub module_key: String,
    /// Long key (`<pai>/<stem>`) — None em import single-segment/pure-dots.
    pub module_key_long: Option<String>,
}

/// Um `from <pkg> import <module>` (módulo ≠ router) — permite promover
/// includes Shape A (`<module>.router`) a long key.
#[derive(Debug, Clone, PartialEq)]
pub struct RouterModuleAlias {
    pub file_path: String,
    pub local_name: String,
    pub module_key_long: String,
}

/// Um `router = APIRouter(prefix='/x')`.
#[derive(Debug, Clone, PartialEq)]
pub struct RouterConstructorPrefix {
    pub file_path: String,
    pub prefix: String,
}

/// Coletores da extração por arquivo (o oráculo passa 4 arrays de saída).
#[derive(Debug, Default)]
pub struct FastapiBindings {
    pub includes: Vec<RouterInclude>,
    pub imports: Vec<RouterImport>,
    pub module_aliases: Vec<RouterModuleAlias>,
    pub constructor_prefixes: Vec<RouterConstructorPrefix>,
}

// Regexes portadas 1:1 (classes ASCII explícitas — o \w do JS é ASCII-only,
// diferente do \w Unicode do crate regex). O crate não suporta backreference
// (\2 de aspas do JS): a alternativa `'(...)'|"(...)"` é equivalente porque
// a classe interna [^'"] já exclui AMBAS as aspas.
static INCLUDE_ROUTER_ATTR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"\b(?:[A-Za-z_][A-Za-z0-9_.]*)\.include_router\s*\(\s*([A-Za-z_][A-Za-z0-9_]*)\.router\b[^)]*?\bprefix\s*=\s*(?:'([^'"]*)'|"([^'"]*)")"#,
    )
    .unwrap()
});
static INCLUDE_ROUTER_NAME_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"\b(?:[A-Za-z_][A-Za-z0-9_.]*)\.include_router\s*\(\s*([A-Za-z_][A-Za-z0-9_]*)\b[^)]*?\bprefix\s*=\s*(?:'([^'"]*)'|"([^'"]*)")"#,
    )
    .unwrap()
});
static FROM_IMPORT_ROUTER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*from\s+(\.+|\.*[A-Za-z_][A-Za-z0-9_.]*)\s+import\s+([^#\n]+)").unwrap()
});
static API_ROUTER_ASSIGN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\brouter\s*=\s*APIRouter\s*\(").unwrap());
static API_ROUTER_PREFIX_ARG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bprefix\s*=\s*(?:'([^'"]*)'|"([^'"]*)")"#).unwrap());
static ROUTER_ALIAS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^router(?:\s+as\s+([A-Za-z_][A-Za-z0-9_]*))?$").unwrap());
static OTHER_ALIAS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([A-Za-z_][A-Za-z0-9_]*)(?:\s+as\s+([A-Za-z_][A-Za-z0-9_]*))?$").unwrap()
});
static DOT_ROUTER_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\.\s*router").unwrap());

/// Último segmento `.`-separado de um path de módulo Python (relativo ou
/// não); dots iniciais removidos; pure-dots → "".
pub fn last_dotted_segment(text: &str) -> String {
    let stripped = text.trim_start_matches('.');
    if stripped.is_empty() {
        return String::new();
    }
    match stripped.rfind('.') {
        Some(dot) => stripped[dot + 1..].to_string(),
        None => stripped.to_string(),
    }
}

/// Últimos DOIS segmentos como path (`api.users` → `api/users`); "" quando
/// não há segmento pai (single-segment ou pure-dots).
pub fn last_two_segments_as_path(text: &str) -> String {
    let stripped = text.trim_start_matches('.');
    if stripped.is_empty() {
        return String::new();
    }
    let Some(last) = stripped.rfind('.') else {
        return String::new();
    };
    if last == 0 {
        return String::new();
    }
    let before_last = &stripped[..last];
    let stem = &stripped[last + 1..];
    let parent = match before_last.rfind('.') {
        Some(prev) => &before_last[prev + 1..],
        None => before_last,
    };
    format!("{parent}/{stem}")
}

/// Porte de `findMatchingParen`: varre a partir do `(` respeitando strings
/// (com escape) e aninhamento de ()/[]/{}; -1 do JS vira None.
fn find_matching_paren(content: &str, open_index: usize) -> Option<usize> {
    let bytes = content.as_bytes();
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut i = open_index;
    while i < bytes.len() {
        let ch = bytes[i];
        if let Some(q) = quote {
            if ch == b'\\' {
                i += 2;
                continue;
            }
            if ch == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match ch {
            b'"' | b'\'' => quote = Some(ch),
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 && ch == b')' {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Linha 1-based de um offset (JS: substring(0, idx).split('\n').length).
fn line_of(content: &str, index: usize) -> u32 {
    content[..index].matches('\n').count() as u32 + 1
}

/// Grupo de aspas: primeira alternativa (') ou segunda (") — o par que casou.
fn quoted<'a>(caps: &regex::Captures<'a>, first: usize) -> &'a str {
    caps.get(first)
        .or_else(|| caps.get(first + 1))
        .map_or("", |g| g.as_str())
}

/// Varre o conteúdo de um arquivo Python por bindings de router FastAPI
/// (porte fiel de `extractFastAPIRouterBindings`, incluindo a ORDEM de
/// emissão: imports/aliases → constructor prefixes → Shape A → Shape B, e o
/// dot-probe do Shape B via indexOf — com o falso-negativo real do oráculo
/// quando o texto do match contém o nome antes do argumento).
pub fn extract_fastapi_router_bindings(file_path: &str, content: &str, out: &mut FastapiBindings) {
    if !content.contains("include_router") && !content.contains("router") {
        return;
    }

    if content.contains(" import ") {
        for caps in FROM_IMPORT_ROUTER_RE.captures_iter(content) {
            let module_text = &caps[1];
            let import_list = &caps[2];
            let module_short = last_dotted_segment(module_text);
            if module_short.is_empty() {
                continue;
            }
            let module_long = last_two_segments_as_path(module_text);
            let cleaned = import_list.replace(['(', ')'], "");
            for raw_part in cleaned.trim().split(',') {
                let part = raw_part.trim();
                if part.is_empty() {
                    continue;
                }
                if let Some(alias) = ROUTER_ALIAS_RE.captures(part) {
                    let local_name = alias.get(1).map_or("router", |g| g.as_str());
                    out.imports.push(RouterImport {
                        file_path: file_path.to_string(),
                        local_name: local_name.to_string(),
                        module_key: module_short.clone(),
                        module_key_long: (!module_long.is_empty()).then(|| module_long.clone()),
                    });
                    continue;
                }
                let Some(other) = OTHER_ALIAS_RE.captures(part) else {
                    continue;
                };
                let imported = other.get(1).map_or("", |g| g.as_str());
                let local_name = other.get(2).map_or(imported, |g| g.as_str());
                let alias_long = last_two_segments_as_path(&format!("{module_text}.{imported}"));
                if alias_long.is_empty() {
                    continue;
                }
                out.module_aliases.push(RouterModuleAlias {
                    file_path: file_path.to_string(),
                    local_name: local_name.to_string(),
                    module_key_long: alias_long,
                });
            }
        }
    }

    if content.contains("APIRouter") && content.contains("prefix") {
        for m in API_ROUTER_ASSIGN_RE.find_iter(content) {
            let open_paren = m.end() - 1;
            let Some(close_paren) = find_matching_paren(content, open_paren) else {
                continue;
            };
            let args = &content[open_paren + 1..close_paren];
            let Some(caps) = API_ROUTER_PREFIX_ARG_RE.captures(args) else {
                continue;
            };
            out.constructor_prefixes.push(RouterConstructorPrefix {
                file_path: file_path.to_string(),
                prefix: quoted(&caps, 1).to_string(),
            });
        }
    }

    if !content.contains("include_router") {
        return;
    }

    // Shape A: `<host>.include_router(<module>.router, prefix='/x')`.
    for caps in INCLUDE_ROUTER_ATTR_RE.captures_iter(content) {
        let m0 = caps.get(0).expect("grupo 0 sempre existe");
        out.includes.push(RouterInclude {
            file_path: file_path.to_string(),
            router_expr: format!("{}.router", &caps[1]),
            prefix: quoted(&caps, 2).to_string(),
            line: line_of(content, m0.start()),
        });
    }

    // Shape B: `<host>.include_router(my_router, prefix='/x')`. O dot-probe
    // do oráculo usa `m[0].indexOf(m[1])` — quando o nome capturado ocorre
    // ANTES do argumento no texto do match (ex.: o 'e' de "include"), o
    // probe erra e o Shape A é RE-emitido como bare name. Portado com o
    // mesmo indexOf (find) p/ manter o falso-negativo.
    for caps in INCLUDE_ROUTER_NAME_RE.captures_iter(content) {
        let m0 = caps.get(0).expect("grupo 0 sempre existe");
        let name = &caps[1];
        let Some(rel_idx) = m0.as_str().find(name) else {
            continue;
        };
        let probe_start = m0.start() + rel_idx + name.len();
        let dot_probe: String = content[probe_start..].chars().take(8).collect();
        if DOT_ROUTER_RE.is_match(&dot_probe) {
            continue;
        }
        out.includes.push(RouterInclude {
            file_path: file_path.to_string(),
            router_expr: name.to_string(),
            prefix: quoted(&caps, 2).to_string(),
            line: line_of(content, m0.start()),
        });
    }
}

fn file_long_key(rel: &str) -> String {
    let no_ext = rel.strip_suffix(".py").unwrap_or(rel);
    let Some(last_slash) = no_ext.rfind('/') else {
        return String::new();
    };
    let before_last = &no_ext[..last_slash];
    let stem = &no_ext[last_slash + 1..];
    let parent = match before_last.rfind('/') {
        Some(prev) => &before_last[prev + 1..],
        None => before_last,
    };
    format!("{parent}/{stem}")
}

fn file_short_key(rel: &str) -> String {
    let file = rel.rsplit('/').next().unwrap_or(rel);
    file.strip_suffix(".py").unwrap_or(file).to_string()
}

/// `recordPrefix` do oráculo — Vec preserva a ordem de inserção do Set JS
/// (a ordem decide a sequência de duplicação e, adiante, o first-writer
/// do registry).
fn record_prefix(target: &mut HashMap<String, Vec<String>>, key: &str, prefix: &str) {
    let set = target.entry(key.to_string()).or_default();
    if !set.iter().any(|p| p == prefix) {
        set.push(prefix.to_string());
    }
}

/// Resolução cross-file (porte de parse-impl.ts:1167-1332): aplica prefixos
/// de include_router/APIRouter(prefix=) às decorator routes Python com
/// receiver `router`; long key vence short key; múltiplos prefixos DUPLICAM
/// a rota (comportamento runtime do FastAPI); constructor prefix pré-junta
/// no route_path.
pub fn apply_fastapi_prefixes(routes: &mut Vec<DecoratorRoute>, bindings: &FastapiBindings) {
    if (bindings.includes.is_empty() && bindings.constructor_prefixes.is_empty())
        || routes.is_empty()
    {
        return;
    }

    let mut imports_by_file: HashMap<&str, HashMap<&str, &RouterImport>> = HashMap::new();
    for imp in &bindings.imports {
        imports_by_file
            .entry(imp.file_path.as_str())
            .or_default()
            .insert(imp.local_name.as_str(), imp);
    }
    let mut aliases_by_file: HashMap<&str, HashMap<&str, &str>> = HashMap::new();
    for alias in &bindings.module_aliases {
        aliases_by_file
            .entry(alias.file_path.as_str())
            .or_default()
            .insert(alias.local_name.as_str(), alias.module_key_long.as_str());
    }

    let mut prefixes_by_long: HashMap<String, Vec<String>> = HashMap::new();
    let mut prefixes_by_short: HashMap<String, Vec<String>> = HashMap::new();

    for inc in &bindings.includes {
        // Shape A: `<module>.router` — promove a long key quando o mesmo
        // arquivo importou o módulo (`from <pkg> import <module>`).
        if let Some(dot_idx) = inc.router_expr.find(".router") {
            if dot_idx > 0 {
                let module_short = &inc.router_expr[..dot_idx];
                let alias_long = aliases_by_file
                    .get(inc.file_path.as_str())
                    .and_then(|m| m.get(module_short));
                match alias_long {
                    Some(long) => record_prefix(&mut prefixes_by_long, long, &inc.prefix),
                    None => record_prefix(&mut prefixes_by_short, module_short, &inc.prefix),
                }
                continue;
            }
        }

        // Shape B: nome local — resolve pelos imports do MESMO arquivo.
        let Some(local_imp) = imports_by_file
            .get(inc.file_path.as_str())
            .and_then(|m| m.get(inc.router_expr.as_str()))
        else {
            continue;
        };
        match &local_imp.module_key_long {
            Some(long) => record_prefix(&mut prefixes_by_long, long, &inc.prefix),
            None => record_prefix(&mut prefixes_by_short, &local_imp.module_key, &inc.prefix),
        }
    }

    if prefixes_by_long.is_empty()
        && prefixes_by_short.is_empty()
        && bindings.constructor_prefixes.is_empty()
    {
        return;
    }

    let mut ctor_by_long: HashMap<String, String> = HashMap::new();
    let mut ctor_by_short: HashMap<String, String> = HashMap::new();
    for ctor in &bindings.constructor_prefixes {
        let long_key = file_long_key(&ctor.file_path);
        if !long_key.is_empty() {
            ctor_by_long.insert(long_key, ctor.prefix.clone());
        } else {
            ctor_by_short.insert(file_short_key(&ctor.file_path), ctor.prefix.clone());
        }
    }

    let mut expanded: Vec<DecoratorRoute> = Vec::new();
    for dr in std::mem::take(routes) {
        if dr.receiver.as_deref() != Some("router") || !dr.file_path.ends_with(".py") {
            expanded.push(dr);
            continue;
        }
        // Long key primeiro; short key só quando NENHUM prefixo long-key
        // mira este arquivo (evita vazamento api/users ↔ admin/users).
        let long_key = file_long_key(&dr.file_path);
        let long_prefixes = if long_key.is_empty() {
            None
        } else {
            prefixes_by_long.get(&long_key)
        };
        let prefixes = match long_prefixes {
            Some(v) => Some(v),
            None => prefixes_by_short.get(&file_short_key(&dr.file_path)),
        };
        // Constructor prefix: long key preciso; short key SÓ para arquivos
        // de raiz (long_key vazio) — sem fallback (comentário do oráculo).
        let constructor_prefix = if !long_key.is_empty() {
            ctor_by_long.get(&long_key)
        } else {
            ctor_by_short.get(&file_short_key(&dr.file_path))
        };
        let route_path = match constructor_prefix {
            Some(p) => normalize_extracted_route_path(&dr.route_path, Some(p)),
            None => dr.route_path.clone(),
        };
        match prefixes {
            None => {
                let mut kept = dr;
                kept.route_path = route_path;
                expanded.push(kept);
            }
            Some(list) if list.is_empty() => {
                let mut kept = dr;
                kept.route_path = route_path;
                expanded.push(kept);
            }
            Some(list) => {
                for prefix in list {
                    let mut dup = dr.clone();
                    dup.route_path = route_path.clone();
                    dup.prefix = Some(prefix.clone());
                    expanded.push(dup);
                }
            }
        }
    }
    *routes = expanded;
}

#[cfg(test)]
mod tests {
    use super::*;

    // Valores de referência extraídos DO ORÁCULO (dist compilado de
    // fastapi-router-bindings.ts) via node, SP7 T3.

    const MAIN_PY: &str = "from fastapi import FastAPI\nfrom routers.users import router as users_router\nfrom routers import items\n\napp = FastAPI()\napp.include_router(users_router, prefix=\"/api/users\")\napp.include_router(items.router, prefix='/api/items', tags=[\"items\"])\napp.include_router(admin.router)\n";

    const USERS_PY: &str = "from fastapi import APIRouter\nrouter = APIRouter(prefix=\"/v1\")\n\n@router.get(\"/{id}\")\ndef get_user(id): ...\n";

    const MULTI_PY: &str = "from a.b import router\nfrom c.d import router as r2\napp.include_router(router, prefix=\"/x\")\napi.include_router(r2, prefix='/y')\napplication.include_router(e.router, prefix=\"/z\")\n";

    fn extract(file_path: &str, content: &str) -> FastapiBindings {
        let mut out = FastapiBindings::default();
        extract_fastapi_router_bindings(file_path, content, &mut out);
        out
    }

    fn inc(file: &str, expr: &str, prefix: &str, line: u32) -> RouterInclude {
        RouterInclude {
            file_path: file.to_string(),
            router_expr: expr.to_string(),
            prefix: prefix.to_string(),
            line,
        }
    }

    #[test]
    fn segments_match_oracle() {
        let dotted = [
            ("api.users", "users"),
            (".api.users", "users"),
            ("users", "users"),
            (".", ""),
            ("..", ""),
        ];
        for (input, expected) in dotted {
            assert_eq!(last_dotted_segment(input), expected, "input={input:?}");
        }
        let two = [
            ("api.users", "api/users"),
            (".api.users", "api/users"),
            ("users", ""),
            ("a.b.c", "b/c"),
            (".", ""),
        ];
        for (input, expected) in two {
            assert_eq!(
                last_two_segments_as_path(input),
                expected,
                "input={input:?}"
            );
        }
    }

    #[test]
    fn extraction_matches_oracle_main_py() {
        let out = extract("main.py", MAIN_PY);
        // Ordem do oráculo: Shape A inteiro antes de Shape B; include sem
        // prefix (admin.router) NÃO é capturado.
        assert_eq!(
            out.includes,
            vec![
                inc("main.py", "items.router", "/api/items", 7),
                inc("main.py", "users_router", "/api/users", 6),
            ]
        );
        assert_eq!(
            out.imports,
            vec![RouterImport {
                file_path: "main.py".to_string(),
                local_name: "users_router".to_string(),
                module_key: "users".to_string(),
                module_key_long: Some("routers/users".to_string()),
            }]
        );
        assert_eq!(
            out.module_aliases,
            vec![
                RouterModuleAlias {
                    file_path: "main.py".to_string(),
                    local_name: "FastAPI".to_string(),
                    module_key_long: "fastapi/FastAPI".to_string(),
                },
                RouterModuleAlias {
                    file_path: "main.py".to_string(),
                    local_name: "items".to_string(),
                    module_key_long: "routers/items".to_string(),
                },
            ]
        );
        assert!(out.constructor_prefixes.is_empty());
    }

    #[test]
    fn extraction_matches_oracle_users_py_and_plain() {
        let out = extract("routers/users.py", USERS_PY);
        assert!(out.includes.is_empty());
        assert!(out.imports.is_empty());
        assert_eq!(
            out.constructor_prefixes,
            vec![RouterConstructorPrefix {
                file_path: "routers/users.py".to_string(),
                prefix: "/v1".to_string(),
            }]
        );

        let plain = extract("plain.py", "def nothing(): ...\n");
        assert!(plain.includes.is_empty());
        assert!(plain.imports.is_empty());
        assert!(plain.module_aliases.is_empty());
        assert!(plain.constructor_prefixes.is_empty());
    }

    #[test]
    fn extraction_matches_oracle_multi_py_including_dot_probe_quirk() {
        // O dot-probe do Shape B usa indexOf sobre o texto do match — p/
        // `application.include_router(e.router, ...)` o primeiro 'e' está
        // em "includE", o probe erra e o bare `e` TAMBÉM é emitido
        // (falso-negativo real do oráculo, portado fielmente).
        let out = extract("multi.py", MULTI_PY);
        assert_eq!(
            out.includes,
            vec![
                inc("multi.py", "e.router", "/z", 5),
                inc("multi.py", "router", "/x", 3),
                inc("multi.py", "r2", "/y", 4),
                inc("multi.py", "e", "/z", 5),
            ]
        );
        assert_eq!(
            out.imports,
            vec![
                RouterImport {
                    file_path: "multi.py".to_string(),
                    local_name: "router".to_string(),
                    module_key: "b".to_string(),
                    module_key_long: Some("a/b".to_string()),
                },
                RouterImport {
                    file_path: "multi.py".to_string(),
                    local_name: "r2".to_string(),
                    module_key: "d".to_string(),
                    module_key_long: Some("c/d".to_string()),
                },
            ]
        );
    }

    // ---- apply_fastapi_prefixes (porte de parse-impl.ts:1167-1332) ----

    fn route(file: &str, path: &str, receiver: Option<&str>) -> DecoratorRoute {
        DecoratorRoute {
            file_path: file.to_string(),
            route_path: path.to_string(),
            http_method: "GET".to_string(),
            decorator_name: "get".to_string(),
            receiver: receiver.map(str::to_string),
            prefix: None,
            line: 1,
        }
    }

    fn views(routes: &[DecoratorRoute]) -> Vec<(&str, &str, Option<&str>)> {
        routes
            .iter()
            .map(|r| {
                (
                    r.file_path.as_str(),
                    r.route_path.as_str(),
                    r.prefix.as_deref(),
                )
            })
            .collect()
    }

    #[test]
    fn apply_joins_include_and_constructor_prefixes() {
        // main.py inclui routers/users (long key) com /api/users; o módulo
        // ainda tem APIRouter(prefix="/v1") → route_path pré-juntado.
        let mut bindings = extract("main.py", MAIN_PY);
        let users = extract("routers/users.py", USERS_PY);
        bindings.includes.extend(users.includes);
        bindings.imports.extend(users.imports);
        bindings.module_aliases.extend(users.module_aliases);
        bindings
            .constructor_prefixes
            .extend(users.constructor_prefixes);

        let mut routes = vec![
            route("routers/users.py", "/{id}", Some("router")),
            route("routers/items.py", "/", Some("router")),
            route("app_direct.py", "/direct", Some("app")),
            route("consumer.ts", "/nope", Some("router")),
        ];
        apply_fastapi_prefixes(&mut routes, &bindings);
        assert_eq!(
            views(&routes),
            vec![
                ("routers/users.py", "/v1/{id}", Some("/api/users")),
                ("routers/items.py", "/", Some("/api/items")),
                // receiver 'app' não participa; .ts não participa.
                ("app_direct.py", "/direct", None),
                ("consumer.ts", "/nope", None),
            ]
        );
        // URL final (routes.ts): prefix + ctor-joined path.
        assert_eq!(
            normalize_extracted_route_path(&routes[0].route_path, routes[0].prefix.as_deref()),
            "/api/users/v1/{id}"
        );
    }

    #[test]
    fn apply_duplicates_route_per_prefix_and_respects_long_key() {
        // users.py em DOIS pacotes: só api/users recebe os prefixos (long
        // key); admin/users fica intocado. Dois includes → rota duplicada
        // na ordem de inserção dos prefixos.
        let content_a = "from api.users import router\napp.include_router(router, prefix=\"/a\")\napp.include_router(router, prefix=\"/b\")\n";
        let bindings = extract("main.py", content_a);
        let mut routes = vec![
            route("api/users.py", "/x", Some("router")),
            route("admin/users.py", "/x", Some("router")),
        ];
        apply_fastapi_prefixes(&mut routes, &bindings);
        assert_eq!(
            views(&routes),
            vec![
                ("api/users.py", "/x", Some("/a")),
                ("api/users.py", "/x", Some("/b")),
                ("admin/users.py", "/x", None),
            ]
        );
    }

    #[test]
    fn apply_short_key_fallback_when_no_long_key() {
        // `from users import router` (single-segment → sem long key) casa
        // por short key: QUALQUER users.py herda (limite real do oráculo).
        let bindings = extract(
            "main.py",
            "from users import router\napp.include_router(router, prefix=\"/u\")\n",
        );
        let mut routes = vec![
            route("api/users.py", "/x", Some("router")),
            route("admin/users.py", "/y", Some("router")),
        ];
        apply_fastapi_prefixes(&mut routes, &bindings);
        assert_eq!(
            views(&routes),
            vec![
                ("api/users.py", "/x", Some("/u")),
                ("admin/users.py", "/y", Some("/u")),
            ]
        );
    }

    #[test]
    fn apply_gate_no_bindings_leaves_routes_untouched() {
        let bindings = FastapiBindings::default();
        let mut routes = vec![route("routers/users.py", "/x", Some("router"))];
        apply_fastapi_prefixes(&mut routes, &bindings);
        assert_eq!(views(&routes), vec![("routers/users.py", "/x", None)]);
    }
}
