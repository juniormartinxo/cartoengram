# Handoff — retomada do SP7 (Routes + Tools)

Data do handoff: 2026-07-11 · Para: sessão nova
Instrução de retomada: **ler este arquivo, a spec e o plano; iniciar a
execução pelo Task 1.** Spec e plano JÁ ESTÃO APROVADOS pelo usuário —
não reabrir brainstorming nem pedir nova aprovação.

## Estado do repositório (tudo na main, working tree limpo)

- **SP6 aceito 7/7** (`docs/superpowers/specs/2026-07-11-sp6-aceitacao.md`):
  communities (Leiden, equivalência EXATA com o vendored no grafo real) +
  processes (cap dinâmico fiel) + cascata MCP completa.
- **Hotfix 5.7 concluído** (`2026-07-11-hotfix-rss-reanalyze-resultados.md`):
  re-analyze 573→486-496 MiB via gate `stats.embeddings` no cartoengram.json.
- Suite: `cargo test --workspace` = 40 binários, zero falhas.

## SP7 — onde paramos

- **Spec APROVADA**: `docs/superpowers/specs/2026-07-11-sp7-routes-tools-design.md`
- **Plano APROVADO**: `docs/superpowers/plans/2026-07-11-sp7-routes-tools.md`
- **Execução: NÃO iniciada.** Próximo passo = Task 1 (normalizações +
  filesystem routes nextjs/expo, com valores de referência extraídos do
  oráculo via `node -e`, como no SP6 T1).

### As 4 decisões do brainstorming (fechadas, não reabrir)

1. **Routes**: filesystem (Next.js/Expo) + decorators (NestJS-style TS,
   FastAPI/Flask Python + include_router, Django urls.py). SEM
   middleware/response-shapes. PHP/Laravel/Spring fora (não parseamos).
2. **Consumers**: fetch literal básico (`fetch('/x')` JS/TS). Wrappers/
   templates/Expo-nav = débito registrado.
3. **MCP**: tools novas `route_map` + `tool_map` + cascata resources/schema.
4. **Tools Rust**: extensão ADITIVA `#[tool(description = ...)]` do rmcp
   (dogfooding: as 7 tools do próprio cartoengram), além do fiel
   TS/JS/Python.

### Conhecimento levantado NESTA sessão (não está nos docs do oráculo)

- **A aresta de consumers é `FETCHES`** (File→Route, conf 0.9, reason
  `fetch-url-match` + `|fetches:N`): o cabeçalho de `routes.ts` do oráculo
  diz "FETCHES_FROM", mas o código real (`call-processor.ts:545` e o
  backend `local-backend.ts` linha ~6430) emite e consulta `FETCHES`.
  Seguir o código, não o comentário.
- **Rota é identidade `(method, url)`** (`routeNodeKey`): GET /x e POST /x
  = 2 nodes. `method` null em filesystem routes, `"*"` em method-agnostic
  (Django function views).
- **ENTRY_POINT_OF** (Route/Tool→Process, conf 0.85, reasons
  `route-handler-entry-point`/`tool-handler-entry-point`): two-tier —
  match exato por `handlerSymbolId` VENCE fallback por arquivo
  (`processes.ts` do oráculo, linhas ~108-200).
- **HANDLES_ROUTE**: File→Route conf 1.0, reason = source
  (`nextjs-filesystem-route`/`expo-filesystem-route`/`framework-route`/
  `decorator-<nome>`). **HANDLES_TOOL**: handler-símbolo ou File→Tool,
  conf 1.0, reason `tool-definition`.
- **Desambiguação Expo vs Next.js**: `app/` root com `_layout.*` ⇒ Expo;
  com `page.*` ⇒ Next.js; Next.js vence empate (`routes.ts` ~174-193).
- **Tools do oráculo**: dedup global por NOME; heurística TS = arquivos
  com "tool" no path (sem node_modules/test/__) contendo `inputSchema`,
  regex `name: '...' , description: '...'` cap 200 chars; Python
  `@mcp.tool`/`@app.tool`/`@server.tool` (parse-worker.ts ~1480).
- **route_map/tool_map**: shapes em `local-backend.ts`
  (`fetchRoutesWithConsumers` ~6401, `fetchLinkedFlowsBatch` ~6520) e
  descriptions em `mcp/tools.ts` ~682-720. Nosso route_map OMITE
  responseKeys/errorKeys/middleware/accessedKeys (fora do escopo).
- **Fontes a portar** (tamanhos): nextjs.ts 80, expo.ts 41, route-path.ts
  68, django.ts 481 + django-root-discovery.ts 238,
  fastapi-router-bindings.ts 330, call-processor.ts 554 (só o caminho
  literal), decorators em workers/parse-worker.ts (~1091
  ROUTE_DECORATOR_NAMES, ~1440-1480 captures).

### Armadilhas conhecidas (lições da sessão)

- **NUNCA replace cego em construtores** (lição SP6 T5: um
  `replace("fail_before_swap:")` corrompeu a string de um `bail!` e a
  declaração do struct). Editar construtor por construtor.
- **Goldens do ingest byte-idênticos** no T2 (captures side-channel não
  podem mudar nodes.jsonl/edges.jsonl) — tripwire obrigatório.
- **Regra lbug**: nunca `r.type IN [...]` em WHERE (bug do engine 0.18);
  pattern inline `{type: 'X'}`.
- Route/Tool NÃO entram no KnowledgeGraph compacto (Node não tem property
  map) — canal paralelo `SurfaceResult`/`PersistContext.surface`, padrão
  do InsightRows do SP6.
- Commits sempre `--no-gpg-sign`; testes git com
  `-c commit.gpgsign=false --no-verify`.

## Fluxo de execução

TDD por task (RED → impl → GREEN → commit), 8 tasks no plano. Na
aceitação (T8): ground truth real de TOOLS dos dois lados — as tools MCP
do gitnexus (comparar nominalmente com o índice `.gitnexus` do oráculo,
acessível via `gitnexus mcp` stdio) e as 7 do cartoengram via `#[tool]`
Rust. Ao final: doc de resultados + paridade-gitnexus.md +
pontos-abertos + memória, como nos SPs anteriores.
