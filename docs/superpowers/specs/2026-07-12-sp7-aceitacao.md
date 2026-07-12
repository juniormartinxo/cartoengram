# SP7 — Aceitação: Routes + Tools (superfície de API, fecha o núcleo do M5)

Data: 2026-07-12 · Branch: main · Binário: release
Critérios: spec `2026-07-11-sp7-routes-tools-design.md` §7 e plano
`2026-07-11-sp7-routes-tools.md` Task 8.

## Veredito geral: PASS (5/5 critérios)

| # | Critério | Resultado |
|---|---|---|
| 1 | GitNexus real: contagens Route/Tool/FETCHES/ENTRY_POINT_OF + `tool_map` comparado nominalmente com o índice `.gitnexus` do oráculo | PASS (20 vs 17 nomes — divergência explicada, não é bug de porte) |
| 2 | Dogfooding: `#[tool]` Rust detecta as tools do próprio cartoengram | PASS (9/9 exatas, incluindo `route_map`/`tool_map`) |
| 3 | O2: 5 repos de stress com surface ON | PASS (zero crash, RSS 225-462 MiB, orçamento <500 MiB mantido) |
| 4 | Protocolo MCP real: `route_map`/`tool_map` contra índice real | PASS (shapes, filtros, consumers, processes, mensagens de zero-match) |
| 5 | Suite completa | PASS (`cargo test --workspace --release`, zero falhas) |

## 1. GitNexus real (`gitnexus/`, subpackage ~463k LOC)

```
surface: routes=27 tools=20 fetch_edges=12 surface_ms=6-7
db: surface_nodes_copied=47 (27 Route + 20 Tool) surface_edges_copied=59
```

### Comparação NOMINAL de tools via `tool_map`/cypher (protocolo MCP real)

Cartoengram (índice fresco do `gitnexus/`, isolado em `CARTOENGRAM_HOME`
de scratchpad) via `cypher {"statement": "MATCH (n:Tool) RETURN n.name
ORDER BY n.name"}`:

```
api_impact, check, context, cypher, detect_changes, explain, explicit_tool,
get_weather, group_list, group_sync, impact, list_repos, pdg_query, query,
rename, route_map, search_docs, shape_check, tool_map, trace   (20)
```

Índice pré-construído do próprio oráculo (`.gitnexus` na raiz do monorepo,
`node gitnexus/dist/cli/index.js cypher --repo GitNexus "MATCH (n:Tool)
RETURN n.name ORDER BY n.name"`):

```
api_impact, check, context, cypher, detect_changes, explain, group_list,
group_sync, impact, list_repos, pdg_query, query, rename, route_map,
shape_check, tool_map, trace   (17)
```

**Diferença: `explicit_tool`, `get_weather`, `search_docs` (3 nomes).**

Investigação: os 3 nomes vêm de decorators `@mcp.tool()` REAIS em
`gitnexus/test/fixtures/lang-resolution/python-mcp-tools/server.py`. O
próprio teste de integração do oráculo,
`gitnexus/test/integration/resolvers/python-mcp-tools.test.ts`, AFIRMA
explicitamente que a pipeline TypeScript do oráculo deve produzir
exatamente esses 3 Tool nodes a partir desse fixture (`toHaveLength(3)`,
nomes `get_weather`/`search_docs`/`explicit_tool`). A fase `tools.ts` do
oráculo não tem filtro de path para `test`/`fixtures` no caminho de
detecção por decorator (só o caminho de heurística TS-regex tem esse
filtro) — comportamento que cartoengram porta fielmente em
`decorator_tool_defs()` (sem exclusão de path, igual ao oráculo).

**Conclusão: não é divergência de porte.** É o índice `.gitnexus`
pré-construído do oráculo que está desatualizado em relação ao estado
atual do checkout — se o oráculo reindexasse a si mesmo agora, encontraria
os mesmos 20 (o próprio test suite dele exige isso). Cartoengram está
correto; a comparação nominal com um índice desatualizado do oráculo é o único
motivo da diferença. Registrado aqui para não ser reaberto como bug em
ciclos futuros.

### Rotas amostradas (shape real via `route_map`)

```json
{"id": "/admin", "method": "*", "filePath": "test/.../urls.py", "consumers": [], "processes": []}
{"id": "/api/gdpr/export", "method": null, "filePath": "test/.../route.ts",
 "consumers": [{"filePath": "test/.../GdprExport.tsx", "name": "GdprExport.tsx"}], "processes": []}
```

`method: "*"` = rota Django agnóstica de método (function view);
`method: null` = rota filesystem (Next.js). `processes: []` nessas duas
amostras é esperado: são rotas de arquivos de FIXTURE de teste do oráculo,
sem cadeia de chamada real que alimente um Process do cap dinâmico de 300
(compete por espaço com 12.529 símbolos do repo inteiro). O critério de
ENTRY_POINT_OF real foi validado end-to-end na integração (T7,
`tools_surface.rs`, fixture própria com cadeia de 3 hops).

## 2. Dogfooding — cartoengram analisa a si mesmo

```
surface: routes=0 tools=9 fetch_edges=0 surface_ms=0
```

`tool_map`/cypher confirma os 9 nomes exatos, todos com
`filePath`=`crates/mcp/src/server.rs` (uma única superfície `#[tool]`
anotada via rmcp):

```
context, cypher, detect_changes, impact, list_repos, query, route_map, tool_map, trace
```

9 = as 7 tools núcleo (O4) + `route_map`/`tool_map` adicionadas neste
SP. `routes=0` é o resultado correto: cartoengram não expõe rotas HTTP
(CLI + MCP stdio apenas), então nenhuma rota deveria ser detectada — zero
falso-positivo.

## 3. O2 — stress (5 repos, surface ON, zero crash)

Mesmos 5 repos da aceitação SP6, cada um com `CARTOENGRAM_HOME` isolado
(índice fresco, sem re-analyze):

| repo | routes | tools | fetch_edges | surface_ms | RSS pico |
|---|---:|---:|---:|---:|---:|
| gitnexus | 27 | 20 | 12 | 6-7 | 424 MiB |
| zellij | 0 | 0 | 0 | 0 | 393 MiB |
| d3 | 0 | 0 | 0 | 0 | 226 MiB |
| echarts | 0 | 0 | 0 | 0 | 323 MiB |
| claude-code | 0 | 0 | 0 | 2 | 462 MiB |

- Zero crash em todos os 5.
- `surface_ms` desprezível em todos (0-7 ms; overhead não mensurável no
  total de segundos do `analyze`).
- Só `gitnexus` tem rotas/tools reais (é o único repo com padrões
  Next.js/FastAPI/decorator MCP no corpus) — os outros 4 são
  CLI/systems/lib sem superfície de API, então 0/0/0 é o resultado
  correto, não uma lacuna de detecção.
- RSS: todos abaixo do orçamento de 500 MiB, com folga (226-462 MiB).
  `claude-code` é o mais próximo do teto (462 MiB), consistente com a
  observação já registrada na aceitação SP6 (§5, RSS de repos maiores
  fica perto do budget mesmo sem surface) — não é regressão introduzida
  pela camada surface.

## 4. Protocolo MCP real (stdio, índice real do GitNexus)

Sequência JSON-RPC manual contra `cartoengram mcp` (repo `gitnexus`,
índice real de 12.529 nós):

- `route_map {}` → `{routes: [...], total: 27}`; shapes corretos para
  rota Django `method: "*"` e rota Next.js `method: null` com
  `consumers[]`.
- `route_map {"route": "/hello"}` (fixture com match único) → colapsa
  para objeto plano, sem wrapper `{routes, total}` — contrato §6
  confirmado (também coberto por `tools_surface.rs` T7).
- `route_map {"route": "/nao-existe"}` → `{total: 0, message: "..."}`
  mensagem acionável citando o filtro.
- `tool_map {}` → `{tools: [...], total: 20}`; tools detectadas por
  decorator (`explicit_tool`/`get_weather`/`search_docs`) trazem
  `handler` = símbolo exato da aresta HANDLES_TOOL; tools detectadas
  pela heurística TS-regex (as 17 do próprio `tools.ts`) trazem
  `handler: null` com `filePath: "src/mcp/tools.ts"` (fallback correto —
  o oráculo não emite handler individual nesse caminho, e cartoengram
  porta essa limitação fielmente).
- `tool_map {"tool": "inexistente"}` → mensagem acionável, `total: 0`.

## 5. Suite

`cargo test --workspace --release`: todos os binários de teste passam
(42 binários, incluindo os 2 novos de SP7 — `store/tests/surface.rs` e
`mcp/tests/tools_surface.rs` — e as correções anti-drift nos testes
pré-existentes que assumiam Route/Tool vazios).

## Divergências conscientes (documentadas no código/spec)

1. **NestJS `@Controller('x')` prefix NÃO é aplicado** — o oráculo não
   inclui `Controller` em `ROUTE_DECORATOR_NAMES`; porte fiel (§5 da
   spec vence a ilustração do exemplo). `decorators.rs`.
2. **Quirk do dot-probe FastAPI** (falso-negativo por `indexOf` na
   string do match, não no nome capturado) — portado bug-por-bug.
   `fastapi.rs`.
3. **`tool_map` sem `handler` para tools detectadas por heurística
   TS-regex** — o oráculo também não resolve handler individual nesse
   caminho (só decorator-based tem handler exato). `tool_map.rs`.
4. **Sem middleware/response shapes/`accessedKeys`** — fora de escopo
   v1, documentado na descrição da tool `route_map` (degradação
   explícita, spec §2 decisão 1-2).

## Débitos registrados para o futuro

Ver atualização em `pontos-abertos-pos-sp5.md` §3 e `paridade-gitnexus.md`.
Resumo: `shape_check`/`api_impact` (fora do v1), fetch wrappers/templates/
Expo-nav auto-detectados, middleware chains, PHP/Laravel/Spring/Blade não
parseados.
