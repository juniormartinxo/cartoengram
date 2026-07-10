# SP4 — Servidor MCP: Aceitação

**Data:** 2026-07-10 · **Commit:** 178145e (+ este doc) · **Máquina:** WSL2 (Linux 6.6.87.2), mesma dos SPs anteriores
**Spec:** [2026-07-10-sp4-mcp-design.md](2026-07-10-sp4-mcp-design.md) · **Plano:** [2026-07-10-sp4-mcp.md](../plans/2026-07-10-sp4-mcp.md)

## Veredicto: **PASS (5/5 critérios)**

| # | Critério | Resultado |
|---|---|---|
| 1 | 7/7 tools funcionais via protocolo MCP real contra o índice do GitNexus | **PASS** |
| 2 | Staleness demonstrada (índice atrás do HEAD → hint acionável) | **PASS** |
| 3 | Reopen-on-swap ao vivo (`analyze` por baixo do servidor aberto) | **PASS** |
| 4 | RSS do servidor ≪ 1 GB | **PASS** (170 MB em serviço; 300 MB pico pós-reopen) |
| 5 | M3/O4: query/context/impact funcionais a partir de um agente | **PASS** (ver método) |

**Método (honestidade):** as chamadas foram executadas por um agente (Claude) dirigindo o
protocolo JSON-RPC/stdio de ponta a ponta contra o binário release (`driver sp4_acceptance.py`,
initialize→initialized→tools/resources reais) — o mesmo caminho de fio que um cliente MCP usa.
A validação complementar "de dentro de uma sessão Claude Code interativa" fica a cargo do
usuário com o registro abaixo (1 minuto):

```json
// .mcp.json no diretório de trabalho
{ "mcpServers": { "cartoengram": {
    "command": "/home/junior/apps/jm/cartoengram/target/release/cartoengram",
    "args": ["mcp"] } } }
```

## Corpus e números

Índice fresco do GitNexus real (oráculo): **2.371 files, 13.593 nodes, 37.236 edges**;
`analyze` completo (com persist) em **4,2 s** wall, RSS 383 MB — consistente com o SP-Bench.
Registry global real: 31 repositórios; resolução por cwd escolheu o GitNexus corretamente.

### As 7 tools (chamadas reais, protocolo MCP)

| Tool | Chamada | Resultado | Latência |
|---|---|---|---|
| `list_repos` | `{}` | 31 repos, GitNexus com stats/lastCommit corretos, paginação | 1,1 ms |
| `query` | `search_query: "checkStaleness"` | 2 hits, `matchType: exact`, nota de degradação presente | 47 ms |
| `context` | `uid: Function:...git-staleness.ts:checkStaleness@23` | resolvido; refs categorizadas (ver achado 1) | 14 ms |
| `impact` | mesmo uid, `direction: upstream, maxDepth: 3` | risk LOW, byDepthCounts consistente (ver achado 1) | 17 ms |
| `trace` | par CALLS real descoberto via cypher (`getFreePort` → `createServer`) | `found: true`, 2 hops, edges alinhados | 8 ms |
| `cypher` | `MATCH (n:Method) RETURN COUNT(*)` | 1.998 Methods, `{markdown, row_count}` | 3–12 ms |
| `detect_changes` | `{}` (unstaged REAIS do worktree do usuário) | 3 arquivos (.gitignore, AGENTS.md, CLAUDE.md), 0 símbolos (arquivos não parseáveis — correto), staleness fresh, risk LOW | 75 ms |

Handshake: `initialize` 6,4 ms, `serverInfo.name = cartoengram`, instructions presentes.
Resources: `repo/GitNexus/context` (stats + sem staleness em índice fresco) 205 ms —
dominado pelos subprocessos git (`rev-parse`); `schema` estático validado por teste anti-drift.

### Staleness (demo com repo descartável, registry isolado)

Índice no commit c1, HEAD avançado para c2 →

```
staleness: "index at d1709f5 but HEAD is 667b328 (1 commits behind) — run `cartoengram analyze`"
```

no resource `context` E no payload do `detect_changes` (`isStale: true, commitsBehind: 1`).

### Reopen-on-swap (ao vivo, índice real)

Com o servidor aberto: `cartoengram analyze` no GitNexus em paralelo (4,2 s, atomic swap) →
próxima chamada respondeu com o índice NOVO (`indexedAt` 14:54:28Z → 14:54:42Z) e o `query`
pós-swap retornou resultados idênticos (249 ms nessa primeira chamada — inclui a reabertura
do DB; chamadas seguintes voltam à latência normal). Zero erro, zero lock file.

### Shutdown e pureza do canal

EOF no stdin → exit 0 (também coberto pelo teste caixa-preta `mcp_cli`, que valida que TODA
linha do stdout parseia como JSON-RPC). ~300 testes do workspace verdes no commit da aceitação.

## Achados e observações (não bloqueiam o M3)

1. **`checkStaleness` sem callers CALLS no grafo** — `context`/`impact` reportaram 0 chamadas
   entrantes, mas o GitNexus real chama essa função via o re-export nomeado
   `src/mcp/staleness.ts` (`export { checkStaleness } from '../core/git-staleness.js'`).
   O MCP expõe fielmente o grafo; a lacuna é da resolução (re-export nomeado além do caminho
   coberto pelo hotfix de wildcard-reexport do SP3). **Candidato a fast-follow do ingest.**
2. **HAS_METHOD/HAS_PROPERTY não são emitidos pelo ingest** (descoberto nesta SP: nenhum
   emissor em `crates/ingest/src`; existem só no DDL/enum). O schema resource documenta
   honestamente ("declared_but_not_emitted_yet"); a travessia do `trace` já os inclui para
   quando existirem. **Candidato a fast-follow do ingest** (Class→Method estrutural é barato).
3. RSS de pico 300 MB inclui a janela do reopen (handle antigo + novo coexistem
   transitoriamente). Dentro do orçamento com folga; fechar-antes-de-abrir/LRU segue como
   otimização futura registrada no plano §9.
4. Demo de staleness: repo descartável sem `.gitignore` commitou o próprio `.cartoengram/`
   (a cortesia do SP2 só faz append quando `.gitignore` já existe — comportamento documentado,
   cosmético no demo).
5. Latência do resource `context` (~205 ms) é dominada por 2 subprocessos git; aceitável para
   um resource lido esporadicamente.

## Débitos herdados que a SP4 registra (para o roadmap)

- `query` lexical (M4 troca por híbrida BM25+vector, mesmo nome de tool).
- Sem processes/communities → campos omitidos e resources correspondentes inexistentes (M5).
- `cypher` sem `params` (prepared statements) — extensão futura.
- `includeTests`/`worktree`/`branch`/`@group` — fora da v1 (documentado nas descrições).
