//! Superfície de API do repo (SP7): Route/Tool + HANDLES_ROUTE/HANDLES_TOOL/
//! FETCHES — porte dos extractors do oráculo (`route-extractors/*`,
//! `pipeline-phases/{routes,tools}.ts`). Como no insight (SP6), os tipos
//! viajam por canal paralelo do KnowledgeGraph: Route/Tool têm propriedades
//! (method, handlerSymbolId, description) que o `Node` compacto não comporta.

mod decorators;
mod django;
mod expo;
mod fastapi;
mod fetches;
mod nextjs;
mod route_path;
mod tools_defs;

pub use decorators::{DecoratorRoute, ROUTE_DECORATOR_NAMES, add_decorator_routes, decorator_routes};
pub use django::{DjangoRoute, FileReader, discover_django_root_urls, extract_django_routes};
pub use expo::{expo_app_paths, expo_file_to_route_url};
pub use fastapi::{
    FastapiBindings, RouterConstructorPrefix, RouterImport, RouterInclude, RouterModuleAlias,
    apply_fastapi_prefixes, extract_fastapi_router_bindings,
};
pub use fetches::{process_fetch_routes, route_matches};
pub use nextjs::{nextjs_file_to_route_url, normalize_fetch_url};
pub use route_path::{normalize_extracted_route_path, normalize_route_method, route_node_key};
pub use tools_defs::{HandlerDef, decorator_tool_defs, detect_tools, ts_heuristic_tool_defs};

use crate::pipeline::SurfaceArtifacts;
use cartoengram_graph::{KnowledgeGraph, NodeLabel};
use hashbrown::HashMap;

/// Uma rota detectada. Identidade = `route_node_key(method, url)` (#2289 do
/// oráculo): `GET /x` e `POST /x` são DOIS nodes; rota duplicada (mesma
/// identidade) é descartada com contador.
#[derive(Debug, Clone)]
pub struct RouteRow {
    /// URL com barra inicial, prefixo já juntado (é o `name` do Route node).
    pub url: String,
    /// Arquivo do handler.
    pub file_path: String,
    /// Verbo canônico (GET/POST/...), `"*"` para method-agnostic (Django
    /// function views) ou None para filesystem routes (Next.js/Expo).
    pub method: Option<String>,
    /// uid do símbolo handler, quando o parse o resolve.
    pub handler_symbol_id: Option<String>,
    /// Fonte da detecção — vira o reason do HANDLES_ROUTE
    /// (`nextjs-filesystem-route`/`expo-filesystem-route`/`framework-route`/
    /// `decorator-<nome>`).
    pub source: String,
}

impl RouteRow {
    /// Identidade da rota no registry e no Route node.
    pub fn key(&self) -> String {
        route_node_key(self.method.as_deref(), &self.url)
    }
}

/// Uma tool MCP/RPC detectada (dedup global por NOME, como no oráculo).
#[derive(Debug, Clone)]
pub struct ToolRow {
    pub name: String,
    pub file_path: String,
    /// Descrição truncada a 200 chars (cap da heurística TS do oráculo).
    pub description: String,
    /// uid do símbolo handler quando resolvido; senão a aresta sai do File.
    pub handler_uid: Option<String>,
}

/// Aresta HANDLES_ROUTE ou HANDLES_TOOL (conf 1.0 em ambas).
#[derive(Debug, Clone)]
pub struct HandleEdge {
    /// uid da origem: File (path) ou símbolo handler (tools).
    pub from_uid: String,
    /// Chave do destino: `route_node_key` da rota ou nome da Tool.
    pub to_key: String,
    /// reason exato do oráculo: source da rota | `tool-definition`.
    pub reason: String,
}

/// Aresta FETCHES (File→Route, conf 0.9, reason `fetch-url-match` +
/// `|fetches:N` quando o arquivo consome a rota N>1 vezes).
#[derive(Debug, Clone)]
pub struct FetchEdge {
    /// Arquivo consumidor.
    pub file_path: String,
    /// `route_node_key` da rota consumida.
    pub route_key: String,
    /// Nº de chamadas do arquivo à URL (vira `fetchCount` no route_map).
    pub fetch_count: u32,
}

/// Resultado da detecção de superfície — canal paralelo até o persist.
#[derive(Debug, Clone, Default)]
pub struct SurfaceResult {
    pub routes: Vec<RouteRow>,
    pub tools: Vec<ToolRow>,
    pub handles_route: Vec<HandleEdge>,
    pub handles_tool: Vec<HandleEdge>,
    pub fetches: Vec<FetchEdge>,
    /// Rotas duplicadas (mesma identidade method+url) descartadas.
    pub duplicate_routes: u32,
}

impl SurfaceResult {
    pub fn is_empty(&self) -> bool {
        self.routes.is_empty() && self.tools.is_empty()
    }
}

/// Registry de rotas keyed pela identidade `(method, url)` — porte do
/// `routeRegistry`/`addRoute` do oráculo (routes.ts): first-writer-wins;
/// duplicata de identidade em `add` conta em `duplicate_routes` (rotas
/// framework/decorator), enquanto o caminho filesystem checa/insere SEM
/// contar (comportamento do loop de filesystem routes do oráculo).
#[derive(Debug, Default)]
pub struct RouteRegistry {
    rows: Vec<RouteRow>,
    keys: hashbrown::HashSet<String>,
    pub duplicate_routes: u32,
}

impl RouteRegistry {
    /// `routeRegistry.has(key)` — a chave de filesystem routes é a própria
    /// URL (method None ⇒ `route_node_key` degrada p/ URL).
    pub fn contains_key(&self, key: &str) -> bool {
        self.keys.contains(key)
    }

    /// `addRoute` do oráculo: duplicata de identidade descartada e CONTADA.
    pub fn add(&mut self, row: RouteRow) {
        if !self.keys.insert(row.key()) {
            self.duplicate_routes += 1;
            return;
        }
        self.rows.push(row);
    }

    /// Inserção do caminho filesystem: descarte silencioso (o oráculo só
    /// pula, sem contador). Retorna se inseriu.
    pub fn add_filesystem(&mut self, row: RouteRow) -> bool {
        if !self.keys.insert(row.key()) {
            return false;
        }
        self.rows.push(row);
        true
    }

    pub fn rows(&self) -> &[RouteRow] {
        &self.rows
    }

    pub fn into_rows(self) -> Vec<RouteRow> {
        self.rows
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// Orquestra a detecção de superfície na ORDEM do oráculo (routes phase +
/// tools phase): filesystem (expo→nextjs, dedup silencioso) → Django
/// (framework routes) → decorators (com prefix joining do FastAPI) →
/// HANDLES_ROUTE → tools (dedup global) → HANDLES_TOOL → fetches.
/// `read` resolve conteúdo repo-relativo (Django/FastAPI/heurística TS).
pub fn detect_surface(
    artifacts: &SurfaceArtifacts,
    graph: &KnowledgeGraph,
    read: FileReader,
) -> SurfaceResult {
    let mut registry = RouteRegistry::default();

    // 1. Filesystem routes (routes.ts:195-222): expo (se o path pertence a
    //    um root Expo) → nextjs, dedup silencioso; se a URL Expo já existe
    //    o path ainda tenta o caminho Next.js (fluxo exato do oráculo).
    let expo_paths = expo_app_paths(&artifacts.all_paths);
    for p in &artifacts.all_paths {
        if expo_paths.contains(p) {
            if let Some(url) = expo_file_to_route_url(p) {
                let inserted = registry.add_filesystem(RouteRow {
                    url,
                    file_path: p.clone(),
                    method: None,
                    handler_symbol_id: None,
                    source: "expo-filesystem-route".to_string(),
                });
                if inserted {
                    continue;
                }
            }
        }
        if let Some(url) = nextjs_file_to_route_url(p) {
            registry.add_filesystem(RouteRow {
                url,
                file_path: p.clone(),
                method: None,
                handler_symbol_id: None,
                source: "nextjs-filesystem-route".to_string(),
            });
        }
    }

    // 2. Django (framework routes, `if (!route.routePath) continue`).
    for root in discover_django_root_urls(&artifacts.all_paths, read) {
        let Some(content) = read(&root) else { continue };
        for r in extract_django_routes(&root, &content, read) {
            let Some(route_path) = r.route_path.filter(|p| !p.is_empty()) else {
                continue;
            };
            let url = normalize_extracted_route_path(&route_path, r.prefix.as_deref());
            registry.add(RouteRow {
                url,
                file_path: r.file_path,
                method: normalize_route_method(Some(&r.http_method)),
                handler_symbol_id: None,
                source: "framework-route".to_string(),
            });
        }
    }

    // 3. Decorators (TS/Python) com prefix joining do FastAPI.
    let mut droutes = decorator_routes(&artifacts.files);
    if !droutes.is_empty() {
        let mut bindings = FastapiBindings::default();
        for p in &artifacts.all_paths {
            if p.ends_with(".py") {
                if let Some(content) = read(p) {
                    extract_fastapi_router_bindings(p, &content, &mut bindings);
                }
            }
        }
        apply_fastapi_prefixes(&mut droutes, &bindings);
    }
    add_decorator_routes(&mut registry, &droutes);

    // 4. HANDLES_ROUTE (um por entrada do registry, reason = source).
    let handles_route: Vec<HandleEdge> = registry
        .rows()
        .iter()
        .map(|r| HandleEdge {
            from_uid: format!("File:{}", r.file_path),
            to_key: r.key(),
            reason: r.source.clone(),
        })
        .collect();

    // 5. Tools (decorators/attributes + heurística TS, dedup global). Os
    //    defs por arquivo (associação por linha + handler uid) saem do
    //    grafo — só para os arquivos que têm decorator `tool`.
    let tool_files: hashbrown::HashSet<&str> = artifacts
        .files
        .iter()
        .filter(|f| f.decorators.iter().any(|d| d.name == "tool"))
        .map(|f| f.rel_path.as_str())
        .collect();
    let mut defs_map: HashMap<String, Vec<HandlerDef>> = HashMap::new();
    if !tool_files.is_empty() {
        let strings = graph.strings();
        for node in graph.nodes() {
            if node.label == NodeLabel::File {
                continue;
            }
            let file = strings.get(node.file);
            if !tool_files.contains(file) {
                continue;
            }
            defs_map
                .entry(file.to_string())
                .or_default()
                .push(HandlerDef {
                    name: strings.get(node.name).to_string(),
                    uid: strings.get(node.uid).to_string(),
                    start_line: node.start_line,
                });
        }
        for defs in defs_map.values_mut() {
            defs.sort_by_key(|d| d.start_line);
        }
    }
    let defs_of_file =
        |path: &str| -> Vec<HandlerDef> { defs_map.get(path).cloned().unwrap_or_default() };
    let tools = detect_tools(&artifacts.files, &defs_of_file, &artifacts.all_paths, read);
    let handles_tool: Vec<HandleEdge> = tools
        .iter()
        .map(|t| HandleEdge {
            from_uid: t
                .handler_uid
                .clone()
                .unwrap_or_else(|| format!("File:{}", t.file_path)),
            to_key: t.name.clone(),
            reason: "tool-definition".to_string(),
        })
        .collect();

    // 6. FETCHES (gate do oráculo: só com registry E fetch calls).
    let mut fetches = Vec::new();
    if !registry.is_empty() {
        let fetch_calls: Vec<(String, String)> = artifacts
            .files
            .iter()
            .flat_map(|f| {
                f.fetch_calls
                    .iter()
                    .map(|c| (f.rel_path.clone(), c.url.clone()))
            })
            .collect();
        if !fetch_calls.is_empty() {
            // url → keys na ORDEM de inserção do registry (o matching para
            // na primeira URL — a ordem é observável).
            let mut url_order: Vec<&str> = Vec::new();
            let mut keys_by_url: HashMap<&str, Vec<String>> = HashMap::new();
            for r in registry.rows() {
                let entry = keys_by_url.entry(r.url.as_str()).or_insert_with(|| {
                    url_order.push(r.url.as_str());
                    Vec::new()
                });
                entry.push(r.key());
            }
            let route_urls: Vec<(String, Vec<String>)> = url_order
                .into_iter()
                .map(|u| (u.to_string(), keys_by_url.remove(u).unwrap_or_default()))
                .collect();
            fetches = process_fetch_routes(&fetch_calls, &route_urls);
        }
    }

    let duplicate_routes = registry.duplicate_routes;
    SurfaceResult {
        routes: registry.into_rows(),
        tools,
        handles_route,
        handles_tool,
        fetches,
        duplicate_routes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::Lang;
    use crate::parse::{DecoratorCapture, FetchCapture};
    use crate::pipeline::FileSurface;

    fn artifacts() -> SurfaceArtifacts {
        SurfaceArtifacts {
            all_paths: vec![
                "app/api/users/route.ts".to_string(),
                "src/consumer.ts".to_string(),
                "backend_app.py".to_string(),
                "src/mcp/tools.ts".to_string(),
            ],
            files: vec![
                FileSurface {
                    rel_path: "src/consumer.ts".to_string(),
                    lang: Lang::TypeScript,
                    decorators: Vec::new(),
                    fetch_calls: vec![
                        FetchCapture {
                            url: "/api/users?page=1".to_string(),
                            line: 3,
                        },
                        FetchCapture {
                            url: "/hello".to_string(),
                            line: 9,
                        },
                    ],
                },
                FileSurface {
                    rel_path: "backend_app.py".to_string(),
                    lang: Lang::Python,
                    decorators: vec![DecoratorCapture {
                        name: "route".to_string(),
                        arg: Some("/hello".to_string()),
                        receiver: Some("app".to_string()),
                        line: 3,
                        end_line: 3,
                    }],
                    fetch_calls: Vec::new(),
                },
            ],
        }
    }

    #[test]
    fn detect_surface_orchestrates_all_sources_in_oracle_order() {
        let artifacts = artifacts();
        let graph = KnowledgeGraph::new();
        let tools_ts =
            "export const TOOLS = [{ name: 'query_codebase', description: 'Busca', inputSchema: {} }];";
        let read = move |p: &str| -> Option<String> {
            (p == "src/mcp/tools.ts").then(|| tools_ts.to_string())
        };

        let result = detect_surface(&artifacts, &graph, &read);

        // Rotas: filesystem primeiro, decorator depois (ordem do oráculo).
        let routes: Vec<(&str, Option<&str>, &str, &str)> = result
            .routes
            .iter()
            .map(|r| {
                (
                    r.url.as_str(),
                    r.method.as_deref(),
                    r.source.as_str(),
                    r.file_path.as_str(),
                )
            })
            .collect();
        assert_eq!(
            routes,
            vec![
                (
                    "/api/users",
                    None,
                    "nextjs-filesystem-route",
                    "app/api/users/route.ts",
                ),
                ("/hello", Some("GET"), "decorator-route", "backend_app.py"),
            ]
        );
        assert_eq!(result.duplicate_routes, 0);

        // HANDLES_ROUTE: File → key, reason = source.
        let hr: Vec<(&str, &str, &str)> = result
            .handles_route
            .iter()
            .map(|e| (e.from_uid.as_str(), e.to_key.as_str(), e.reason.as_str()))
            .collect();
        assert_eq!(
            hr,
            vec![
                (
                    "File:app/api/users/route.ts",
                    "/api/users",
                    "nextjs-filesystem-route",
                ),
                ("File:backend_app.py", "GET /hello", "decorator-route"),
            ]
        );

        // Tools via heurística TS (aresta sai do File — sem handler).
        assert_eq!(result.tools.len(), 1);
        assert_eq!(result.tools[0].name, "query_codebase");
        assert_eq!(
            result
                .handles_tool
                .iter()
                .map(|e| (e.from_uid.as_str(), e.to_key.as_str(), e.reason.as_str()))
                .collect::<Vec<_>>(),
            vec![("File:src/mcp/tools.ts", "query_codebase", "tool-definition")]
        );

        // FETCHES: as duas chamadas casam (users + hello) → fetches:2 nas
        // arestas do arquivo.
        let fe: Vec<(&str, &str, u32)> = result
            .fetches
            .iter()
            .map(|e| (e.file_path.as_str(), e.route_key.as_str(), e.fetch_count))
            .collect();
        assert_eq!(
            fe,
            vec![
                ("src/consumer.ts", "/api/users", 2),
                ("src/consumer.ts", "GET /hello", 2),
            ]
        );
    }
}
