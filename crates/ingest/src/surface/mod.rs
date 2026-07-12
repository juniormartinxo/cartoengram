//! Superfície de API do repo (SP7): Route/Tool + HANDLES_ROUTE/HANDLES_TOOL/
//! FETCHES — porte dos extractors do oráculo (`route-extractors/*`,
//! `pipeline-phases/{routes,tools}.ts`). Como no insight (SP6), os tipos
//! viajam por canal paralelo do KnowledgeGraph: Route/Tool têm propriedades
//! (method, handlerSymbolId, description) que o `Node` compacto não comporta.

mod expo;
mod nextjs;
mod route_path;

pub use expo::{expo_app_paths, expo_file_to_route_url};
pub use nextjs::{nextjs_file_to_route_url, normalize_fetch_url};
pub use route_path::{normalize_extracted_route_path, normalize_route_method, route_node_key};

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
