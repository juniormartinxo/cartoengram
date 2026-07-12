# SP7 — Routes + Tools (fecha o M5): Design

Data: 2026-07-11 · Status: PROPOSTA (aguardando aprovação)
Oráculo: `~/apps/community/GitNexus/gitnexus/src/core/ingestion/{pipeline-phases/{routes,tools,processes}.ts, route-extractors/*, call-processor.ts, workers/parse-worker.ts}` e `src/mcp/{tools.ts, local/local-backend.ts}`.

## 1. Objetivo

Popular as duas últimas camadas do M5 — `Route` e `Tool` — com as arestas
HANDLES_ROUTE/HANDLES_TOOL/FETCHES/ENTRY_POINT_OF, e entregar as tools MCP
`route_map`/`tool_map` (9/17 tools nominais; paridade de produto onde o
valor de routes aparece para agentes).

## 2. Decisões de brainstorming (2026-07-11)

| # | Decisão | Escolha do usuário |
|---|---|---|
| 1 | Escopo de detecção de routes | **Filesystem + decorators**: Next.js/Expo (por path) + NestJS-style TS (@Get/@Post/...) + FastAPI/Flask Python (@app.get/@router.get + include_router) + Django (urls.py). SEM middleware chains e SEM response shapes (insumo de shape_check, fora da v1). PHP/Laravel/Spring fora (não parseamos PHP/Java). |
| 2 | Consumers (FETCHES) | **Fetch literal básico**: `fetch('/x')` com URL literal em JS/TS. Wrappers auto-detectados/configuráveis, templates HTML e Expo-nav ficam como débito registrado. |
| 3 | Superfície MCP | **route_map + tool_map** (tools novas, shapes do oráculo menos os campos de shapes/middleware) + resources/schema/descriptions atualizados. |
| 4 | Tools em Rust | **TS/JS/Python + Rust**: fiel ao oráculo + extensão ADITIVA para o atributo `#[tool(description = ...)]` do rmcp (dogfooding: o próprio cartoengram tem 7 tools detectáveis). Divergência aditiva registrada. |

## 3. Escopo

**Dentro:** detecção de Route (4 fontes) e Tool (4 fontes); nodes com as
colunas do oráculo (menos shapes/middleware); HANDLES_ROUTE, HANDLES_TOOL,
FETCHES, ENTRY_POINT_OF; `route_map`/`tool_map`; cascata em resources/
schema/descriptions; aceitação contra o índice `.gitnexus` do oráculo
(tools do próprio GitNexus são o caso real perfeito).

**Fora (registrado em pontos-abertos):** middleware chains, response
shapes (responseKeys/errorKeys), accessedKeys nos consumers, fetch
wrappers/templates/Expo-nav, `shape_check`/`api_impact` (fora da v1),
PHP/Laravel/Spring/Blade.

## 4. Arquitetura

Routes/Tools têm PROPRIEDADES que o `Node` compacto do KnowledgeGraph não
comporta (method, handlerSymbolId, description) — seguem o padrão de canal
paralelo consolidado no SP6 (InsightRows):

```
crates/ingest/src/surface/   (módulo novo; "surface" = superfície API do repo)
  mod.rs        detect_surface(paths, parse_artifacts, graph) -> SurfaceResult
  nextjs.rs     porte de nextjsFileToRouteURL (app router + pages router)
  expo.rs       porte de expoFileToRouteURL + desambiguação de app/ roots
                (_layout.* => Expo; page.* => Next.js — monorepo-safe)
  decorators.rs decorators TS (Get/Post/Put/Delete/Patch/Route) com
                prefixo de @Controller; Python @app.get/@router.get/
                @mcp.tool; attribute Rust #[tool(description = ...)]
  django.rs     porte de django.ts + django-root-discovery.ts (urls.py,
                path()/re_path() com literais)
  fastapi.rs    porte de fastapi-router-bindings.ts (include_router
                prefix joining, literais)
  fetches.rs    fetch('/url') literal em JS/TS + routeMatches/
                normalizeFetchURL (porte de call-processor.ts, caminho
                literal apenas)
  tools_ts.rs   tool defs TS + heurística do oráculo (arquivos *tool*
                com inputSchema, regex name/description, cap 200 chars)
```

- O parse (tree-sitter) ganha CAPTURES novas por linguagem: decorator
  (nome, arg literal, receiver) em TS/Python; attribute_item em Rust;
  call `fetch('literal')` em JS/TS. Emitidos como artefatos do parse
  (side-channel do FileResult), não como nós do grafo.
- `SurfaceResult { routes: Vec<RouteRow>, tools: Vec<ToolRow>, handles: …,
  fetches: … }` com as identidades do oráculo:
  - `routeNodeKey(method, url)` — rota é `(method, url)`, não URL (um
    GET /x + POST /x são DOIS nodes); method None para filesystem routes,
    `*` para method-agnostic (Django function views).
  - Route node: `id, name(url), filePath, method?, handlerSymbolId?`.
  - Tool node: `id, name, filePath, description` (dedup por nome).
- **store**: DDL de `Route` ganha `method`/`handlerSymbolId` e `Tool`
  mantém description (colunas mínimas do oráculo sem shapes/middleware);
  REL_PAIRS += (File,Route), (File,Tool), (Route,Process), (Tool,Process).
  `PersistContext.surface: Option<SurfaceRows>` → CSVs/COPYs no MESMO
  atomic swap (padrão SP6).
- **insight**: `detect()` ganha o `SurfaceResult` como entrada e emite
  ENTRY_POINT_OF (Route/Tool → Process, conf 0.85, reasons
  `route-handler-entry-point`/`tool-handler-entry-point`) com o two-tier
  do oráculo: match exato por handlerSymbolId → fallback por arquivo do
  entry point (bucket per-file).
- **arestas** (fidelidade exata de propriedades):
  - HANDLES_ROUTE: File→Route, conf 1.0, reason = source
    (`nextjs-filesystem-route`, `expo-filesystem-route`,
    `framework-route`, `decorator-<nome>`).
  - HANDLES_TOOL: handler-símbolo (quando resolvido) ou File → Tool,
    conf 1.0, reason `tool-definition`.
  - FETCHES: File→Route, conf 0.9, reason `fetch-url-match` (+
    `|fetches:N` quando o arquivo consome N>1 rotas — vira `fetchCount`
    no route_map; SEM `|keys:` — shapes fora do escopo). Matching
    URL-only: consumer sem verbo conecta a TODOS os Route nodes da URL.

## 5. Contrato de fidelidade

- Porte função a função dos extractors citados, restrito a LITERAIS
  (sem avaliação de expressões) — mesmas normalizações
  (`normalizeExtractedRoutePath`, `normalizeRouteMethod`,
  `normalizeFetchURL`, `routeNodeKey`, `routeMatches`).
- Dedup: rota duplicada (mesmo method+url) descartada (contador);
  tool duplicada por nome descartada.
- Divergências CONSCIENTES (registradas no código): sem shapes/
  middleware/wrappers/templates (decisões 1-2); `#[tool]` Rust é
  extensão aditiva (decisão 4); nosso HANDLES_TOOL só usa handler
  símbolo se o parse o resolver (senão File, como o oráculo).

## 6. Contratos novos no MCP (aditivos)

| Item | Contrato |
|---|---|
| `route_map` | args `{route?, repo?}`; retorna routes com `{id, url(name), method (verbo, "*" ou null), filePath, consumers: [{name, filePath, fetchCount?}], processes: [{id, label}]}`. SEM responseKeys/errorKeys/middleware (omitidos — degradação documentada na description). Filtro `route` por substring da URL. |
| `tool_map` | args `{tool?, repo?}`; retorna `{tools: [{name, description, filePath, handler?, processes: [{id, label}]}], total}`. |
| `impact`/`context` | Route/Tool alcançáveis pelas arestas novas aparecem nas categorias existentes (`other` cobre HANDLES_*/FETCHES/ENTRY_POINT_OF sem código novo; validar por teste). |
| Resources/schema | Route/Tool saem de "EMPTY"; relationships_emitted_today += HANDLES_ROUTE/HANDLES_TOOL/FETCHES/ENTRY_POINT_OF; descriptions/context/setup atualizados; `processes[]` do query/context inalterados. |
| CLI report | bloco `surface {routes, tools, fetch_edges}` + `surface_ms` (texto e JSON), fase default ON como o insight. |

## 7. Testes e critérios de aceitação

- **Unit (surface)**: cada extractor com fixtures mínimas — Next.js app/
  pages router (params `[id]` → `:id`), Expo (+desambiguação de roots),
  decorators TS com/sem @Controller prefix, FastAPI com include_router,
  Django urls.py, fetch literal + routeMatches, tools TS/Python/Rust
  (dedup por nome). RED→GREEN por extractor.
- **Integração (store)**: persist com SurfaceRows → Cypher confirma
  Route com method/handlerSymbolId, Tool com description, e as 4 arestas
  com confidences/reasons exatos.
- **Integração (insight)**: ENTRY_POINT_OF two-tier (exato por handler >
  fallback por arquivo) sobre fixture com processo real.
- **Integração (mcp)**: route_map com consumers e processes; tool_map;
  shapes de resposta; filtros; erros acionáveis.
- **Aceitação**: (1) GitNexus real — `tool_map` acha as tools MCP do
  próprio gitnexus; comparação com o índice `.gitnexus` do oráculo
  (contagens de Route/Tool, nomes das tools lado a lado); (2) cartoengram
  — `#[tool]` Rust detecta nossas 7 tools (dogfooding da extensão);
  (3) O2: 5 repos de stress sem crash, overhead `surface_ms` reportado;
  (4) protocolo MCP real; (5) doc PASS/FAIL + paridade/pontos-abertos/
  memória.

## 8. Riscos

1. **Captures de decorator no parse** são a parte mais invasiva (mexem
   nas queries tree-sitter por linguagem). Mitigação: captures novas são
   aditivas (side-channel), não tocam a emissão de símbolos existente —
   goldens do ingest devem ficar byte-idênticos.
2. **Corpus de aceitação pobre em routes** (nenhum repo do corpus é uma
   API web). Mitigação: fixtures sintéticas por framework + o caso real
   de TOOLS (gitnexus TS + cartoengram Rust), que é onde temos ground
   truth de verdade.
3. **Prefixos não-literais** (include_router com variável, @Controller
   com template) — fora do contrato (literais apenas), mesmo limite do
   oráculo na prática.
