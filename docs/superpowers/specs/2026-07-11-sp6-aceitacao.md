# SP6 — Aceitação: Communities (Leiden) + Processes (M5)

Data: 2026-07-11 · Branch: main · Binário: release
Critérios: spec `2026-07-11-sp6-communities-processes-design.md` §7 e plano Task 7.

## Veredito geral: PASS (7/7 critérios)

| # | Critério | Resultado |
|---|---|---|
| 1 | Equivalência do Leiden com o vendored (fixtures) | PASS (exata, 3 grafos) |
| 2 | **Equivalência no grafo REAL do GitNexus** | **PASS (exata, 6.718 nós)** |
| 3 | GitNexus real: communities/processes gerados | PASS (934 comm / 300 proc) |
| 4 | Comparação qualitativa com o `.gitnexus` do oráculo | PASS (labels batem; granularidade difere, causa entendida) |
| 5 | O2: 5 repos de stress com insight ON | PASS (zero crash) |
| 6 | O3: overhead do insight no analyze | PASS (≤38 ms em todos) |
| 7 | Protocolo MCP real (stdio) | PASS (todos os contratos §6) |

## 1-2. Equivalência com o vendored

O teste-juiz (`crates/insight/tests/equivalence.rs`) roda o vendored REAL
(`vendor/leiden/index.cjs` do GitNexus) via node com o MESMO grafo e seed
(0xc0de) e compara a partição nó a nó:

- Fixtures (2×K4+ponte, random-200, random-150 resolution 2.0): partição
  IDÊNTICA, count idêntico, modularity com |Δ| < 1e-9.
- **Escala real** (`equivalence_on_the_real_gitnexus_graph`, `--ignored`):
  o grafo de clustering do GitNexus inteiro — **6.718 membros, 8.158
  arestas, resolution 1.0** (9.081 símbolos clusteráveis < limiar 10k de
  large-mode) — produz partição IDÊNTICA à do vendored. O risco nº 1 do
  ciclo (porte divergir em escala) está eliminado.
- Determinismo interno: 2 execuções Rust → partições idênticas.

Para viabilizar o teste em escala real, a construção do grafo de clustering
foi extraída como `insight::clustering_graph()` (mesma lógica, agora
compartilhada entre `detect_communities` e o teste).

## 3. GitNexus real (repo `gitnexus/`, ~463k LOC)

```
insight: communities=934 processes=300 entry_points=200 modularity=0.7768 insight_ms=29
db: insight_nodes_copied=1234 (934 Community + 300 Process) insight_edges_copied=6997
```

### Correção de fidelidade encontrada NA aceitação: cap dinâmico de processes

A primeira rodada deu 75 processes vs 300 do oráculo. Causa: o porte usava o
DEFAULT do `process-processor.ts` (`maxProcesses: 75`), mas o caller real
(`pipeline-phases/processes.ts:56`) SEMPRE passa um cap dinâmico:

```js
Math.max(20, Math.min(300, Math.round(symbolCount / 10)))  // symbolCount = nós != File
```

Corrigido em `insight::processes::max_processes()` (Folder conta, fiel ao
`forEachNode` do caller; cap global de traces = maxProcesses*2 acompanha).
Pós-fix: GitNexus → cap 300, atingido — igual ao índice do oráculo.

## 4. Comparação qualitativa com o `.gitnexus` do oráculo

Bases DIFERENTES por construção (qualitativa, como previsto na spec): o
oráculo indexou a RAIZ `~/apps/community/GitNexus` (19.047 nodes, inclui
web/ e camadas PDG) — nós indexamos `GitNexus/gitnexus` (12.529 nodes).

| | oráculo | cartoengram |
|---|---|---|
| communities | 1.743 | 934 |
| processes | 300 (cap) | 300 (cap) |
| top labels | Visitors, Cpp, Cli, Ingestion, Storage, Configs, Lbug, Impact-pdg, Typescript, Taint… | Configs, Visitors(×7), Typescript, Taint, Server, Storage, Impact-pdg… |
| maior cluster | 901 símbolos | 53 símbolos |

- **Labels**: a heurística de rótulos produz OS MESMOS nomes dominantes
  (Visitors, Configs, Typescript, Taint, Storage, Impact-pdg) — pasta
  dominante/prefixo comum portados fielmente.
- **Granularidade**: nossos clusters são menores e mais fragmentados (ex.:
  "Visitors" aparece 7× no top 20). Causa: o grafo de clustering do oráculo
  é mais DENSO (resolução de CALLS mais agressiva em TS + corpus maior),
  então o Leiden — idêntico, como provado pela equivalência — funde áreas
  maiores. O caminho de melhoria é a resolução de CALLS do ingest (débitos
  já rastreados em pontos-abertos §1.x), não o clustering.

## 5. O2 — stress (5 repos, insight ON, zero crash)

| repo | comm | proc | entries | modularity | insight_ms | total_ms | RSS pico |
|---|---|---|---|---|---|---|---|
| GitNexus | 934 | 300 | 200 | 0,7768 | 29 | 4.496 | 507 MiB* |
| zellij | 555 | 251 | 200 | 0,8044 | 22 | 3.897 | 500 MiB* |
| d3 | 7 | 3 | 17 | 0,7917 | 0 | 1.387 | 341 MiB |
| echarts | 535 | 300 | 200 | 0,7840 | 11 | 3.122 | 416 MiB |
| claude-code | 909 | 300 | 200 | 0,5888 | 38 | 4.122 | 508 MiB |

\* **RSS acima do baseline não é do insight**: medição controlada (cópia
limpa do GitNexus) deu fresh = 470 MiB e re-analyze = 573 MiB. O delta
(+103 MiB) vem da fase de EMBEDDINGS do SP5, que em re-analyze abre um
`ReadHandle` sobre o índice antigo (buffer pool de 224 MiB) para preservar
vetores por contentHash — comportamento pré-SP6, agora visível porque a
aceitação re-analisou índices existentes. Registrado em pontos-abertos.

- d3 é pequeno demais para large-mode e quase não tem cadeias ≥3 CALLS
  resolvidas (grafo de clustering esparso) → 7/3 é o comportamento
  esperado, não um bug.

## 6. O3 — overhead do insight

`insight_ms` ≤ 38 ms em TODOS os repos (0,6-0,9% do analyze total). O
analyze completo do GitNexus (4,5 s) segue ordens de magnitude abaixo do
gitnexus (minutos). PASS com folga.

## 7. Protocolo MCP real (stdio, índice real do GitNexus)

Sequência JSON-RPC manual contra `cartoengram mcp`:

- `query {"search_query": "sanitize mermaid"}` → `processes[]` com 5 itens,
  rankeados por soma de scores RRF, com `matchedSymbols` (4 hits no top 1).
- `context {"name": "sanitizeMermaidDiagram"}` → `processes[]` com 3
  participações, cada uma com `step` real (ex.: step 5 de
  "Run → EscapeMermaidLabel").
- `impact {"target": "escapeMermaidLabel", direction: upstream}` →
  `affected_processes` com 3 itens e `atDepth` correto (1 e 2).
- `detect_changes` → `affected_processes` presente (validado in-process em
  `tools_insight.rs`; o payload real depende do working tree).
- Resources: `clusters` (top 20, cohesion %), `processes` (top 20),
  `process/Run → EscapeMermaidLabel` (trace passo a passo 1-8; lookup
  aceitou espaços/Unicode e é case-insensitive), `cluster/{name}` idem.
- Prompt `generate_map` listado e com o fluxo context → clusters →
  processes → traces → mermaid → ARCHITECTURE.md.

## Divergências conscientes (registradas no código)

1. Memberships de singletons não são emitidos (COPY do lbug rejeitaria
   arestas para Community inexistente) — comentário em `communities.rs`.
2. Sem framework-detection e sem padrões por linguagem no entry scoring
   (multiplicadores 1.0) — `entry_scoring.rs`.
3. `maxIterations` do oráculo é NO-OP no vendored e foi replicado como tal.

## Suite

`cargo test --workspace`: 40 binários de teste, zero falhas (inclui os 7
testes de contrato do MCP em `tools_insight.rs` e o golden do CLI com a
fase default ON).
