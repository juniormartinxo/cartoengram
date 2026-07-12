//! Rows da superfície de API (SP7): Route/Tool + HANDLES_ROUTE/HANDLES_TOOL/
//! FETCHES/ENTRY_POINT_OF — canal paralelo do persist (mesmo padrão do
//! InsightRows do SP6). Os tipos são independentes do crate ingest (o CLI
//! converte SurfaceResult/EntryPointRow para cá); as confidences são fixas
//! por tipo de aresta (HANDLES_* 1.0, FETCHES 0.9, ENTRY_POINT_OF 0.85) e
//! os reasons vêm prontos do chamador (source da rota, `tool-definition`,
//! `fetch-url-match[|fetches:N]`, `*-handler-entry-point`).

/// Um Route node: id = identidade `(method, url)` (route_node_key do
/// oráculo — `GET /x` e `POST /x` são DOIS nodes), name = URL.
#[derive(Debug, Clone)]
pub struct RouteNodeRow {
    pub id: String,
    pub url: String,
    pub file_path: String,
    /// Verbo (GET/...), `"*"` (method-agnostic) ou None (filesystem).
    pub method: Option<String>,
    /// uid do símbolo handler quando resolvido.
    pub handler_symbol_id: Option<String>,
}

/// Um Tool node: id = nome (dedup global por nome, como o oráculo).
#[derive(Debug, Clone)]
pub struct ToolNodeRow {
    pub name: String,
    pub file_path: String,
    /// Truncada a 200 chars (cap do oráculo).
    pub description: String,
}

/// Aresta de superfície: uid de origem → id de destino, reason pronto.
#[derive(Debug, Clone)]
pub struct SurfaceEdgeRow {
    pub from_uid: String,
    pub to_id: String,
    pub reason: String,
}

#[derive(Debug, Default)]
pub struct SurfaceRows {
    pub routes: Vec<RouteNodeRow>,
    pub tools: Vec<ToolNodeRow>,
    /// File → Route, conf 1.0, reason = fonte da detecção.
    pub handles_route: Vec<SurfaceEdgeRow>,
    /// Símbolo handler ou File → Tool, conf 1.0, reason `tool-definition`.
    pub handles_tool: Vec<SurfaceEdgeRow>,
    /// File → Route, conf 0.9, reason `fetch-url-match` (+`|fetches:N`).
    pub fetches: Vec<SurfaceEdgeRow>,
    /// Route → Process, conf 0.85, reason `route-handler-entry-point`.
    pub entry_points_route: Vec<SurfaceEdgeRow>,
    /// Tool → Process, conf 0.85, reason `tool-handler-entry-point`.
    pub entry_points_tool: Vec<SurfaceEdgeRow>,
}

impl SurfaceRows {
    pub fn is_empty(&self) -> bool {
        self.routes.is_empty() && self.tools.is_empty()
    }
}
