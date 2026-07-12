//! Porte de `route-extractors/django.ts` (walk de `urlpatterns` com
//! resolução de `include()` cross-file) e `django-root-discovery.ts`
//! (manage.py → DJANGO_SETTINGS_MODULE → settings → ROOT_URLCONF → urls.py,
//! um root por projeto — monorepo-safe) do oráculo.
//!
//! Django roda como pass whole-repo na thread principal (não por arquivo):
//! `read` resolve qualquer path repo-relativo sob demanda.

use hashbrown::HashSet;
use regex::Regex;
use std::sync::LazyLock;
use tree_sitter::{Node, Parser};

use crate::languages::Lang;

/// Leitor de arquivo repo-relativo (None = não existe).
pub type FileReader<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Porte de `ExtractedRoute` restrito aos campos que o registry consome
/// (controllerName/methodName ficam de fora: Django nunca resolve handler —
/// `methodName` é sempre null no oráculo, e templates/rotas nomeadas são
/// escopo Laravel).
#[derive(Debug, Clone, PartialEq)]
pub struct DjangoRoute {
    pub file_path: String,
    /// None quando o 1º argumento não é string estática (ex.: `path('', …)`
    /// — string vazia NÃO tem `string_content` no tree-sitter e vira None,
    /// quirk real do oráculo; o registry descarta rotas sem path).
    pub route_path: Option<String>,
    /// `"*"` (function view method-agnóstica) ou verbo inferido do NOME da
    /// view (`views.get_data` → GET).
    pub http_method: String,
    /// Prefixo acumulado dos `include()` (ex.: `api/`).
    pub prefix: Option<String>,
    /// Row 0-based do call node (fiel ao oráculo, que não soma lineOffset
    /// neste caminho). Não persiste — só diagnóstico.
    pub line: u32,
}

const DJANGO_ROUTE_FUNCTIONS: [&str; 3] = ["path", "re_path", "url"];
const DJANGO_INCLUDE_FUNCTION: &str = "include";
const MAX_INCLUDE_DEPTH: u32 = 8;
const URLPATTERNS_WRAPPER_FUNCTIONS: [&str; 3] = [
    "format_suffix_patterns",
    "staticfiles_urlpatterns",
    "i18n_patterns",
];

static SETTINGS_MODULE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"DJANGO_SETTINGS_MODULE\s*['"]?[,= ]\s*['"]([^'"]+)['"]"#).unwrap()
});
static STAR_IMPORT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^from\s+(\.?[A-Za-z0-9_.]+)\s+import\s+\*").unwrap());
static VIEW_METHOD_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.(get|post|put|patch|delete|head|options)(_|$)").unwrap());

fn children(node: Node<'_>) -> Vec<Node<'_>> {
    (0..node.child_count()).filter_map(|i| node.child(i)).collect()
}

fn node_text<'s>(node: Node<'_>, source: &'s str) -> &'s str {
    &source[node.byte_range()]
}

/// Porte de `extractStringContent`: texto do primeiro filho
/// `string_content`; None quando ausente (string vazia!).
fn extract_string_content(node: Node<'_>, source: &str) -> Option<String> {
    for c in children(node) {
        if c.kind() == "string_content" {
            return Some(node_text(c, source).to_string());
        }
    }
    if node.kind() == "string_content" {
        return Some(node_text(node, source).to_string());
    }
    None
}

/// Porte de `extractStringArg`: primeira string (retorna MESMO se o
/// conteúdo for None — early return do oráculo) ou concatenação binária.
fn extract_string_arg(args: Option<Node<'_>>, source: &str) -> Option<String> {
    let args = args?;
    for child in children(args) {
        match child.kind() {
            "(" | ")" | "," => continue,
            "string" => return extract_string_content(child, source),
            "binary_operator" => {
                let mut concat = String::new();
                for part in children(child) {
                    if part.kind() == "string" {
                        if let Some(s) = extract_string_content(part, source) {
                            concat.push_str(&s);
                        }
                    }
                }
                if !concat.is_empty() {
                    return Some(concat);
                }
            }
            _ => {}
        }
    }
    None
}

/// Nome da view (2º argumento posicional) p/ inferência de método —
/// `viewCall` (call) e formas não reconhecidas viram None.
fn view_name(args: Option<Node<'_>>, source: &str) -> Option<String> {
    let args = args?;
    let positional: Vec<Node<'_>> = children(args)
        .into_iter()
        .filter(|c| !matches!(c.kind(), "(" | ")" | ","))
        .collect();
    let view = positional.get(1)?;
    match view.kind() {
        "attribute" | "identifier" => Some(node_text(*view, source).to_string()),
        "string" => extract_string_content(*view, source),
        _ => None,
    }
}

fn infer_http_method(view: Option<&str>) -> String {
    let Some(v) = view else {
        return "*".to_string();
    };
    let lower = v.to_lowercase();
    match VIEW_METHOD_RE.captures(&lower) {
        Some(c) => c[1].to_uppercase(),
        None => "*".to_string(),
    }
}

fn get_call_func_name<'s>(node: Node<'_>, source: &'s str) -> Option<&'s str> {
    if let Some(f) = node.child_by_field_name("function") {
        return Some(node_text(f, source));
    }
    children(node)
        .into_iter()
        .find(|c| c.kind() == "identifier")
        .map(|c| node_text(c, source))
}

/// Porte de `collectUrlpatternContainers`.
fn collect_urlpattern_containers<'t>(node: Node<'t>, source: &str, out: &mut Vec<Node<'t>>) {
    match node.kind() {
        "list" | "tuple" => out.push(node),
        "binary_operator" => {
            for child in children(node) {
                collect_urlpattern_containers(child, source, out);
            }
        }
        "call" => {
            let Some(fn_name) = get_call_func_name(node, source) else {
                return;
            };
            if URLPATTERNS_WRAPPER_FUNCTIONS.contains(&fn_name) {
                if let Some(args) = node.child_by_field_name("arguments") {
                    for child in children(args) {
                        collect_urlpattern_containers(child, source, out);
                    }
                }
            }
        }
        _ => {}
    }
}

fn collect_assignments<'t>(node: Node<'t>, out: &mut Vec<Node<'t>>) {
    if matches!(node.kind(), "assignment" | "augmented_assignment") {
        out.push(node);
    }
    for child in children(node) {
        collect_assignments(child, out);
    }
}

fn find_urlpatterns_lists<'t>(root: Node<'t>, source: &str) -> Vec<Node<'t>> {
    let mut assignments = Vec::new();
    collect_assignments(root, &mut assignments);
    let mut lists = Vec::new();
    for node in assignments {
        let left = node.child_by_field_name("left").or_else(|| node.child(0));
        let Some(left) = left else { continue };
        if left.kind() != "identifier" || node_text(left, source) != "urlpatterns" {
            continue;
        }
        let right = node.child_by_field_name("right").or_else(|| node.child(2));
        let Some(right) = right else { continue };
        collect_urlpattern_containers(right, source, &mut lists);
    }
    lists
}

fn make_prefix(parent: Option<&str>, child: Option<&str>) -> Option<String> {
    let child = child.filter(|s| !s.is_empty());
    let parent = parent.filter(|s| !s.is_empty());
    match (parent, child) {
        (p, None) => p.map(str::to_string),
        (None, Some(c)) => Some(c.to_string()),
        (Some(p), Some(c)) => {
            let joined = format!("{p}/{c}");
            let mut collapsed = String::with_capacity(joined.len());
            for ch in joined.chars() {
                if ch == '/' && collapsed.ends_with('/') {
                    continue;
                }
                collapsed.push(ch);
            }
            Some(collapsed)
        }
    }
}

/// Chave do guard de recursão: (arquivo, prefixo acumulado) — None e ""
/// colapsam na mesma chave.
fn include_visit_key(file_path: &str, prefix: Option<&str>) -> String {
    format!("{file_path}\u{0}{}", prefix.unwrap_or(""))
}

fn module_path_to_file_path(module_path: &str) -> String {
    module_path.replace('.', "/")
}

/// Diretório-ancestral mais próximo com `manage.py` (sys.path do Django).
fn find_django_project_root(start_file_path: &str, read: FileReader) -> Option<String> {
    let mut dir = match start_file_path.rfind('/') {
        Some(i) => &start_file_path[..i],
        None => "",
    };
    loop {
        let candidate = if dir.is_empty() {
            "manage.py".to_string()
        } else {
            format!("{dir}/manage.py")
        };
        if read(&candidate).is_some() {
            return Some(dir.to_string());
        }
        if dir.is_empty() {
            return None;
        }
        dir = match dir.rfind('/') {
            Some(i) => &dir[..i],
            None => "",
        };
    }
}

/// Porte de `resolveIncludedFile` — estratégias 0-4 na mesma ordem.
fn resolve_included_file(
    module_path: &str,
    current_file_path: &str,
    read: FileReader,
    project_root: Option<&str>,
) -> Option<(String, String)> {
    let base_path = module_path_to_file_path(module_path);
    let mut candidates: Vec<String> = Vec::new();

    if let Some(root) = project_root {
        let anchored = if root.is_empty() {
            base_path.clone()
        } else {
            format!("{root}/{base_path}")
        };
        candidates.push(format!("{anchored}.py"));
        candidates.push(format!("{anchored}/__init__.py"));
    }

    candidates.push(format!("{base_path}.py"));
    candidates.push(format!("{base_path}/__init__.py"));

    if let Some(i) = current_file_path.rfind('/') {
        let dir = &current_file_path[..=i];
        candidates.push(format!("{dir}{base_path}.py"));
        candidates.push(format!("{dir}{base_path}/__init__.py"));
    }

    let mut parent_dir = match current_file_path.rfind('/') {
        Some(i) => &current_file_path[..i],
        None => "",
    };
    while !parent_dir.is_empty() {
        candidates.push(format!("{parent_dir}/{base_path}.py"));
        candidates.push(format!("{parent_dir}/{base_path}/__init__.py"));
        match parent_dir.rfind('/') {
            Some(i) => parent_dir = &parent_dir[..i],
            None => break,
        }
    }

    let segments: Vec<&str> = base_path.split('/').collect();
    if segments.len() > 1 {
        let last = segments[segments.len() - 1];
        candidates.push(format!("{last}.py"));
        candidates.push(format!("{last}/__init__.py"));
    }

    for candidate in candidates {
        if let Some(content) = read(&candidate) {
            return Some((candidate, content));
        }
    }
    None
}

fn get_include_module_path(call: Node<'_>, source: &str) -> Option<String> {
    if get_call_func_name(call, source) != Some(DJANGO_INCLUDE_FUNCTION) {
        return None;
    }
    let args = call.child_by_field_name("arguments")?;
    if let Some(module) = extract_string_arg(Some(args), source) {
        return Some(module);
    }
    for child in children(args) {
        if matches!(child.kind(), "(" | ")" | ",") {
            continue;
        }
        if matches!(child.kind(), "tuple" | "parenthesized_expression") {
            for inner in children(child) {
                if matches!(inner.kind(), "(" | ")" | ",") {
                    continue;
                }
                if inner.kind() == "string" {
                    return extract_string_content(inner, source);
                }
            }
        }
    }
    None
}

struct DjangoWalker<'r> {
    read: FileReader<'r>,
    project_root: Option<String>,
    visited: HashSet<String>,
    routes: Vec<DjangoRoute>,
    parser: Parser,
}

impl DjangoWalker<'_> {
    /// Parseia o conteúdo e anda as listas `urlpatterns` do arquivo — a
    /// recursão no ponto do include preserva a ordem LIFO do oráculo
    /// (filhos do include processados ANTES dos irmãos seguintes).
    fn walk_file(&mut self, file_path: &str, content: &str, prefix: Option<&str>, depth: u32) {
        let Some(tree) = self.parser.parse(content.as_bytes(), None) else {
            return;
        };
        let lists = find_urlpatterns_lists(tree.root_node(), content);
        for list in lists {
            self.walk_node(list, content, prefix, file_path, depth);
        }
    }

    fn resolve_and_walk(
        &mut self,
        module_path: &str,
        current_file: &str,
        prefix: Option<&str>,
        depth: u32,
    ) {
        let Some((resolved_path, resolved_content)) = resolve_included_file(
            module_path,
            current_file,
            self.read,
            self.project_root.as_deref(),
        ) else {
            return;
        };
        let key = include_visit_key(&resolved_path, prefix);
        if self.visited.contains(&key) {
            return;
        }
        self.visited.insert(key);
        self.walk_file(&resolved_path, &resolved_content, prefix, depth + 1);
    }

    fn walk_node(
        &mut self,
        node: Node<'_>,
        source: &str,
        prefix: Option<&str>,
        current_file: &str,
        depth: u32,
    ) {
        match node.kind() {
            "list" => {
                for child in children(node) {
                    if matches!(child.kind(), "[" | "]" | ",") {
                        continue;
                    }
                    self.walk_node(child, source, prefix, current_file, depth);
                }
            }
            "call" => {
                let Some(func_name) = get_call_func_name(node, source) else {
                    for child in children(node) {
                        if matches!(child.kind(), "call" | "list") {
                            self.walk_node(child, source, prefix, current_file, depth);
                        }
                    }
                    return;
                };

                if DJANGO_ROUTE_FUNCTIONS.contains(&func_name) {
                    let args = node.child_by_field_name("arguments");
                    let mut has_include_child = false;
                    if let Some(args_node) = args {
                        for child in children(args_node) {
                            if child.kind() == "call"
                                && get_call_func_name(child, source)
                                    == Some(DJANGO_INCLUDE_FUNCTION)
                            {
                                has_include_child = true;
                                let module = get_include_module_path(child, source)
                                    .filter(|_| depth < MAX_INCLUDE_DEPTH);
                                if let Some(module) = module {
                                    let child_prefix = make_prefix(
                                        prefix,
                                        extract_string_arg(Some(args_node), source).as_deref(),
                                    );
                                    self.resolve_and_walk(
                                        &module,
                                        current_file,
                                        child_prefix.as_deref(),
                                        depth,
                                    );
                                }
                            }
                        }
                    }
                    if !has_include_child {
                        let route_path = extract_string_arg(args, source);
                        let view = view_name(args, source);
                        self.routes.push(DjangoRoute {
                            file_path: current_file.to_string(),
                            route_path,
                            http_method: infer_http_method(view.as_deref()),
                            prefix: prefix.map(str::to_string),
                            line: node.start_position().row as u32,
                        });
                    }
                    return;
                }

                if func_name == DJANGO_INCLUDE_FUNCTION && depth < MAX_INCLUDE_DEPTH {
                    if let Some(module) = get_include_module_path(node, source) {
                        self.resolve_and_walk(&module, current_file, prefix, depth);
                    }
                    return;
                }

                for child in children(node) {
                    if matches!(child.kind(), "call" | "list") {
                        self.walk_node(child, source, prefix, current_file, depth);
                    }
                }
            }
            _ => {
                for child in children(node) {
                    if matches!(child.kind(), "(" | ")" | ",") {
                        continue;
                    }
                    if matches!(child.kind(), "call" | "list") {
                        self.walk_node(child, source, prefix, current_file, depth);
                    }
                }
            }
        }
    }
}

/// Extrai as rotas a partir de um root urls.py: walk das listas
/// `urlpatterns` com resolução de `include()` (profundidade ≤8, guard por
/// (arquivo, prefixo acumulado) — diamante emite pelos dois mounts, ciclo
/// real termina).
pub fn extract_django_routes(file_path: &str, content: &str, read: FileReader) -> Vec<DjangoRoute> {
    let mut parser = Parser::new();
    if parser
        .set_language(&Lang::Python.bundle().language)
        .is_err()
    {
        return Vec::new();
    }
    let mut walker = DjangoWalker {
        read,
        project_root: find_django_project_root(file_path, read),
        visited: HashSet::new(),
        routes: Vec::new(),
        parser,
    };
    walker
        .visited
        .insert(include_visit_key(file_path, None));
    walker.walk_file(file_path, content, None, 0);
    walker.routes
}

// ---- descoberta de roots (porte de django-root-discovery.ts) ----

fn extract_python_string_assignment(content: &str, var_name: &str) -> Option<String> {
    let re = Regex::new(&format!(
        r#"(?m)^{var_name}\s*=\s*['"]([^'"]+)['"]"#
    ))
    .ok()?;
    re.captures(content).map(|c| c[1].to_string())
}

fn django_module_to_file_paths(module_path: &str) -> [String; 2] {
    let base = module_path_to_file_path(module_path);
    [format!("{base}.py"), format!("{base}/__init__.py")]
}

/// Porte de `resolveRelativeImport`.
fn resolve_relative_import(current_module_path: &str, import_path: &str) -> Option<String> {
    if !import_path.starts_with('.') {
        return None;
    }
    let mut dir = match current_module_path.rfind('/') {
        Some(i) => &current_module_path[..i],
        None => "",
    };
    let mut rel = import_path;
    while rel.starts_with('.') {
        if rel.starts_with("..") {
            dir = match dir.rfind('/') {
                Some(i) => &dir[..i],
                None => "",
            };
            rel = &rel[2..];
        } else {
            rel = &rel[1..];
            break;
        }
    }
    Some(if dir.is_empty() {
        rel.to_string()
    } else {
        format!("{dir}/{rel}")
    })
}

/// Porte de `resolveDjangoProjectRoot` — um projeto (um manage.py).
fn resolve_django_project_root(
    manage_py_path: &str,
    manage_content: &str,
    read: FileReader,
) -> Option<String> {
    let project_dir = match manage_py_path.rfind('/') {
        Some(i) => &manage_py_path[..i],
        None => "",
    };
    let bases: Vec<String> = if project_dir.is_empty() {
        vec![String::new()]
    } else {
        vec![format!("{project_dir}/"), String::new()]
    };

    let settings_module = SETTINGS_MODULE_RE
        .captures(manage_content)
        .map(|c| c[1].to_string())?;
    let settings_slash = module_path_to_file_path(&settings_module);

    let mut settings_content: Option<String> = None;
    let mut resolved_settings_path: Option<String> = None;
    'outer: for base in &bases {
        for sp in django_module_to_file_paths(&settings_module) {
            if let Some(c) = read(&format!("{base}{sp}")) {
                settings_content = Some(c);
                resolved_settings_path = Some(format!("{base}{settings_slash}"));
                break 'outer;
            }
        }
    }
    let settings_content = settings_content?;
    let resolved_settings_path = resolved_settings_path?;

    let mut root_url_conf = extract_python_string_assignment(&settings_content, "ROOT_URLCONF");
    if root_url_conf.is_none() {
        for cap in STAR_IMPORT_RE.captures_iter(&settings_content) {
            let imp = &cap[1];
            let base_module = if imp.starts_with('.') {
                resolve_relative_import(&resolved_settings_path, imp)
            } else {
                Some(imp.to_string())
            };
            let Some(base_module) = base_module else {
                continue;
            };
            let base_slash = base_module.replace('.', "/");
            let candidate_bases: Vec<String> = if imp.starts_with('.') {
                vec![String::new()]
            } else {
                bases.clone()
            };
            let mut base_paths = Vec::new();
            for cb in &candidate_bases {
                base_paths.push(format!("{cb}{base_slash}.py"));
                base_paths.push(format!("{cb}{base_slash}/__init__.py"));
            }
            for bp in base_paths {
                if let Some(bc) = read(&bp) {
                    root_url_conf = extract_python_string_assignment(&bc, "ROOT_URLCONF");
                    if root_url_conf.is_some() {
                        break;
                    }
                }
            }
            if root_url_conf.is_some() {
                break;
            }
        }
    }

    let root_url_conf = root_url_conf?;
    let url_paths = django_module_to_file_paths(&root_url_conf);
    for base in &bases {
        for up in &url_paths {
            let candidate = format!("{base}{up}");
            if read(&candidate).is_some() {
                return Some(candidate);
            }
        }
    }

    if let Some(i) = resolved_settings_path.rfind('/') {
        let settings_dir = &resolved_settings_path[..=i];
        for up in &url_paths {
            let candidate = format!("{settings_dir}{up}");
            if read(&candidate).is_some() {
                return Some(candidate);
            }
        }
    }

    None
}

/// Descobre o(s) root urls.py: para CADA manage.py do file set, segue
/// DJANGO_SETTINGS_MODULE → settings (com star-imports) → ROOT_URLCONF.
pub fn discover_django_root_urls(all_paths: &[String], read: FileReader) -> Vec<String> {
    let mut roots = Vec::new();
    let mut seen = HashSet::new();
    for path in all_paths {
        if path != "manage.py" && !path.ends_with("/manage.py") {
            continue;
        }
        let Some(manage_content) = read(path) else {
            continue;
        };
        if let Some(root) = resolve_django_project_root(path, &manage_content, read) {
            if seen.insert(root.clone()) {
                roots.push(root);
            }
        }
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;
    use hashbrown::HashMap;

    fn fixture() -> HashMap<&'static str, &'static str> {
        HashMap::from_iter([
            (
                "manage.py",
                "import os\nos.environ.setdefault('DJANGO_SETTINGS_MODULE', 'proj.settings')\n",
            ),
            ("proj/settings.py", "from .base import *\nDEBUG = True\n"),
            ("proj/base.py", "ROOT_URLCONF = 'proj.urls'\n"),
            (
                "proj/urls.py",
                "from django.urls import path, re_path, include\nfrom . import views\n\nurlpatterns = [\n    path('users/', views.user_list, name='users'),\n    path('users/<int:pk>/', views.user_detail),\n    re_path(r'^legacy/$', views.legacy_view),\n    path('api/', include('api.urls')),\n    path('data/', views.get_data),\n    path('v1/', include('shared.urls')),\n    path('v2/', include('shared.urls')),\n]\n",
            ),
            (
                "api/urls.py",
                "from django.urls import path\nfrom . import views\n\nurlpatterns = [\n    path('items/', views.item_list),\n    path('', views.api_root),\n]\n",
            ),
            (
                "shared/urls.py",
                "from django.urls import path\nfrom . import views\n\nurlpatterns = [\n    path('ping/', views.ping),\n]\n",
            ),
            (
                "backend/manage.py",
                "import os\nos.environ.setdefault(\"DJANGO_SETTINGS_MODULE\", \"core.settings\")\n",
            ),
            ("backend/core/settings.py", "ROOT_URLCONF = \"core.urls\"\n"),
            (
                "backend/core/urls.py",
                "from django.urls import path\nfrom app import views\n\nurlpatterns = [\n    path('health/', views.health),\n]\n",
            ),
        ])
    }

    fn route(
        file: &str,
        path: Option<&str>,
        method: &str,
        prefix: Option<&str>,
        line: u32,
    ) -> DjangoRoute {
        DjangoRoute {
            file_path: file.to_string(),
            route_path: path.map(str::to_string),
            http_method: method.to_string(),
            prefix: prefix.map(str::to_string),
            line,
        }
    }

    // Valores de referência extraídos DO ORÁCULO (dist compilado de
    // django.ts + django-root-discovery.ts, tree-sitter real) via node,
    // SP7 T4 — inclui: star-import de settings, monorepo (2 manage.py),
    // include com prefixo, diamante v1/v2, path('') → None (quirk),
    // inferência GET de views.get_data, lineNumber 0-based.

    #[test]
    fn discovery_matches_oracle() {
        let files = fixture();
        let mut paths: Vec<String> = files.keys().map(|p| p.to_string()).collect();
        paths.sort(); // ordem determinística de entrada
        let read = |p: &str| files.get(p).map(|c| c.to_string());
        let mut roots = discover_django_root_urls(&paths, &read);
        roots.sort();
        assert_eq!(roots, vec!["backend/core/urls.py", "proj/urls.py"]);
    }

    #[test]
    fn extraction_matches_oracle() {
        let files = fixture();
        let read = |p: &str| files.get(p).map(|c| c.to_string());
        let routes = extract_django_routes("proj/urls.py", files["proj/urls.py"], &read);
        assert_eq!(
            routes,
            vec![
                route("proj/urls.py", Some("users/"), "*", None, 4),
                route("proj/urls.py", Some("users/<int:pk>/"), "*", None, 5),
                route("proj/urls.py", Some("^legacy/$"), "*", None, 6),
                route("api/urls.py", Some("items/"), "*", Some("api/"), 4),
                route("api/urls.py", None, "*", Some("api/"), 5),
                route("proj/urls.py", Some("data/"), "GET", None, 8),
                route("shared/urls.py", Some("ping/"), "*", Some("v1/"), 4),
                route("shared/urls.py", Some("ping/"), "*", Some("v2/"), 4),
            ]
        );

        let backend =
            extract_django_routes("backend/core/urls.py", files["backend/core/urls.py"], &read);
        assert_eq!(
            backend,
            vec![route("backend/core/urls.py", Some("health/"), "*", None, 4)]
        );
    }

    #[test]
    fn self_include_cycle_terminates() {
        let files: HashMap<&str, &str> = HashMap::from_iter([(
            "urls.py",
            "from django.urls import path, include\nurlpatterns = [\n    path('a/', views.a),\n    path('', include('urls')),\n]\n",
        )]);
        let read = |p: &str| files.get(p).map(|c| c.to_string());
        let routes = extract_django_routes("urls.py", files["urls.py"], &read);
        // O ciclo (mesmo arquivo, mesmo prefixo — '' e None colapsam na
        // mesma chave) termina; só a rota direta é emitida.
        assert_eq!(routes, vec![route("urls.py", Some("a/"), "*", None, 2)]);
    }
}
