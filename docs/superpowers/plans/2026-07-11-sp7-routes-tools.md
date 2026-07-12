# SP7 — Routes + Tools: Plano de execução

Spec: `../specs/2026-07-11-sp7-routes-tools-design.md` (aprovada 2026-07-11).

## Global Constraints

- **Fidelidade a literais**: porte função a função dos extractors do
  oráculo; nenhuma avaliação de expressão. Divergências conscientes só as
  da spec §5 (sem shapes/middleware/wrappers/templates; `#[tool]` Rust
  aditivo).
- **Goldens do ingest byte-idênticos**: as captures novas do parse são
  side-channel; `nodes.jsonl`/`edges.jsonl` da fixture NÃO mudam nos
  Tasks 1-5 (tripwire da spec §8.1). Route/Tool NÃO entram no
  KnowledgeGraph — canal paralelo (padrão SP6).
- **Regra lbug**: nunca `r.type IN [...]` em WHERE (pattern inline).
- Commits `--no-gpg-sign`; testes git com `-c commit.gpgsign=false
  --no-verify`.
- TDD por task: RED → impl → GREEN → commit.

### Task 1: normalizações + filesystem routes (nextjs/expo/route-path)

**Files:** `crates/ingest/src/surface/mod.rs` (tipos `SurfaceResult`/
`RouteRow`/`ToolRow`/`HandleEdge`/`FetchEdge` + `route_node_key`),
`surface/nextjs.rs` (porte de `nextjsFileToRouteURL` + `normalizeFetchURL`),
`surface/expo.rs` (porte de `expoFileToRouteURL` + desambiguação de
app/ roots: `_layout.*` ⇒ Expo, `page.*` ⇒ Next.js, monorepo-safe),
`surface/route_path.rs` (porte de `normalizeExtractedRoutePath`/
`normalizeRouteMethod`/`routeNodeKey`), `lib.rs` (mod).

- [ ] Valores de referência extraídos DO ORÁCULO via node -e (como no SP6
  T1): tabela de paths→URLs para app router (`app/x/[id]/page.tsx` →
  `/x/:id`), pages router, route.ts, Expo (grupos `(tabs)` etc.), e as
  normalizações. Testes unit por caso. RED → impl → GREEN → commit.

### Task 2: captures side-channel no parse (decorators/attributes/fetch)

**Files:** `crates/ingest/src/languages.rs` (queries novas: decorator TS
com nome/arg-literal/receiver; decorator Python idem; `attribute_item`
Rust com `tool` + `description = "..."`; call `fetch('literal')` JS/TS),
`parse.rs` (artefatos `Vec<DecoratorCapture>`/`Vec<FetchCapture>` no
FileResult, agregados no ParseOutput), `pipeline.rs` (fio até o analyze).

- [ ] Testes: fixtures mínimas por linguagem provam as captures (nome,
  arg, receiver, linha); goldens `nodes.jsonl`/`edges.jsonl` da fixture
  BYTE-IDÊNTICOS (teste existente de determinismo cobre; adicionar assert
  explícito se preciso). RED → impl → GREEN → commit.

### Task 3: decorators TS/Python + FastAPI include_router

**Files:** `surface/decorators.rs` (ROUTE_DECORATOR_NAMES {Get, Post,
Put, Delete, Patch, Route} + prefixo de @Controller p/ TS; @app.get/
@router.get/@flask-style p/ Python; httpMethod normalization do oráculo),
`surface/fastapi.rs` (porte de `fastapi-router-bindings.ts`: joining de
prefix via `include_router(router, prefix="...")` com literais).

- [ ] Testes: NestJS controller com/sem prefixo; FastAPI app+router com
  include_router (prefix joining) e sem; Flask @app.route; métodos
  normalizados; dedup por (method,url) com contador. RED → impl → GREEN
  → commit.

### Task 4: Django + Tools (TS/Python/Rust)

**Files:** `surface/django.rs` (porte de `django.ts` +
`django-root-discovery.ts`: descoberta de urls.py roots, `path()`/
`re_path()` literais, method `*` para function views),
`surface/tools_defs.rs` (tool defs TS do parse + heurística do oráculo:
arquivos `*tool*` com `inputSchema`, regex `name:`/`description:` cap 200
chars; decorator `@mcp.tool`/`@app.tool`/`@server.tool` Python; attribute
`#[tool(description = ...)]` Rust — nome = fn, handler símbolo quando
resolvido; dedup global por nome).

- [ ] Testes: urls.py com path/re_path/include; tools TS por heurística
  (com/sem inputSchema perto); @mcp.tool Python; #[tool] Rust contra
  fixture espelhando o server.rs do próprio cartoengram. RED → impl →
  GREEN → commit.

### Task 5: fetches + orquestração detect_surface + ENTRY_POINT_OF

**Files:** `surface/fetches.rs` (porte do caminho LITERAL de
`processNextjsFetchRoutes`: `routeMatches` URL-only, FETCHES conf 0.9
reason `fetch-url-match` + `|fetches:N`, conexão a TODOS os Route nodes
da URL), `surface/mod.rs` (`detect_surface()` orquestra 1-5 na ordem do
oráculo: filesystem → framework/decorator com dedup → tools → fetches),
`crates/insight/src/lib.rs`+`processes.rs` (detect ganha `&SurfaceResult`
e emite ENTRY_POINT_OF two-tier: handlerSymbolId exato → fallback
per-file, conf 0.85, reasons do oráculo).

- [ ] Testes: orquestração ponta a ponta na fixture (routes+tools+fetch);
  two-tier do ENTRY_POINT_OF (exato vence fallback; sem handler → bucket
  por arquivo). RED → impl → GREEN → commit.

### Task 6: store + CLI

**Files:** `crates/store/src/schema.rs` (DDL: Route ganha
`method STRING, handlerSymbolId STRING`; REL_PAIRS += (File,Route),
(File,Tool), (Route,Process), (Tool,Process)), `src/surface.rs` (tipos
`SurfaceRows`), `src/csv.rs` (writers Route.csv/Tool.csv + rel CSVs das
4 arestas com step vazio), `src/lbug_store.rs` (`PersistContext.surface`
+ COPYs no mesmo swap + contadores), construtores `surface: None`
(mecânico — CUIDADO: Edit por construtor, NUNCA replace cego de
`fail_before_swap:` — lição do SP6 T5 que corrompeu string de bail!),
`crates/cli/src/main.rs` (fase surface default ON antes do insight;
report `surface {routes, tools, fetch_edges}` + `surface_ms`
texto/JSON; insight recebe o surface).

- [ ] Testes: persist com SurfaceRows → Cypher confirma Route
  (method/handlerSymbolId), Tool (description), HANDLES_ROUTE/
  HANDLES_TOOL/FETCHES/ENTRY_POINT_OF com confidences/reasons exatos;
  CLI na fixture → report com contagens. Teste anti-drift do schema
  resource ajustado. RED → impl → GREEN → commit.

### Task 7: MCP route_map/tool_map + cascata

**Files:** `crates/mcp/src/tools/route_map.rs` (shape da spec §6:
1 match → objeto único, 2+ → {routes, total}; consumers com fetchCount;
processes via ENTRY_POINT_OF; filtro substring; SEM shapes/middleware —
description documenta), `tools/tool_map.rs`, `server.rs` (registro + 
descriptions; cypher description atualizada), `resources.rs` (Route/Tool
saem de EMPTY no schema; relationships_emitted_today += 4; context/setup),
testes de integração (fixture com route+tool+processo real; erros
acionáveis; common/mod.rs indexa com surface).

- [ ] Contratos da spec §6 são o teste. RED → impl → GREEN (suite
  workspace inteira) → commit.

### Task 8: Aceitação SP7

- [ ] Build release; analyze no GitNexus real → contagens de
  Route/Tool/FETCHES/ENTRY_POINT_OF; `tool_map` acha as tools MCP do
  próprio gitnexus — comparação NOMINAL (nomes lado a lado) com o índice
  `.gitnexus` do oráculo.
- [ ] Dogfooding: analyze no cartoengram → `#[tool]` Rust detecta as
  nossas tools (query/context/impact/trace/cypher/detect_changes/
  list_repos).
- [ ] O2: 5 repos de stress com surface ON — zero crash, `surface_ms` e
  RSS tabelados (orçamento <500 MiB mantido).
- [ ] Protocolo MCP real: route_map/tool_map contra índice real.
- [ ] Doc de resultados PASS/FAIL + paridade-gitnexus.md (tools 9/17,
  resources/schema, células Route/Tool) + pontos-abertos (débitos:
  wrappers/templates/shapes/middleware) + memória. Commit.

## Self-Review

1. **Spec coverage:** §2 decisões → T1/T3/T4 (escopo detecção), T5
   (fetch literal), T7 (MCP), T4 (Rust tools); §4 arquitetura → T1-T6;
   §5 fidelidade → Global Constraints + valores de referência via node
   (T1); §6 contratos → T6/T7; §7 testes → cada task + T8; §8 riscos →
   T2 (goldens byte-idênticos), T8 (ground truth de tools), literais.
2. **Placeholder scan:** confidences/reasons copiados do código real do
   oráculo (FETCHES 0.9 `fetch-url-match`; ENTRY_POINT_OF 0.85; HANDLES_*
   1.0) — conferidos nesta investigação, não inventados.
3. **Type consistency:** SurfaceResult (T1) → extractors (T3-T5) →
   SurfaceRows/persist (T6) → route_map/tool_map (T7);
   `insight::detect(graph, &surface)` muda assinatura — chamadores:
   CLI (T6) e common/mod.rs dos testes mcp (T7).
4. **Riscos top:** captures do parse regredirem goldens → assert
   byte-idêntico no T2; aceitação sem corpus web → ground truth por
   TOOLS reais (gitnexus TS + cartoengram Rust) no T8.
