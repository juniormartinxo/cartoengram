# SP6 — Communities (Leiden) + Processes (M5): Design

**Status:** aprovado (brainstorming + spec, 2026-07-11) · **Data:** 2026-07-11 · **Plano:** [docs/superpowers/plans/2026-07-11-sp6-communities-processes.md](../plans/2026-07-11-sp6-communities-processes.md)
**Contexto macro:** [docs/specs/001-spec-v1.md](../../specs/001-spec-v1.md) (M5) · **Antecessor:** SP5 aceita + hotfix de resolução (grafo 65% mais completo — CALLS 40,5k no GitNexus)
**Sucessores:** SP-Routes/Tools (adiado por decisão de brainstorming); enrichment LLM (fora da v1).

## 1. Objetivo

O `analyze` passa a detectar **communities** (áreas funcionais, algoritmo Leiden) e
**processes** (execution flows de entry points a terminais) e a persisti-los nas tabelas
que existem vazias desde o SP2 — destravando em cascata: `query` com agrupamento por
processos, participação em processes no `context`, `affected_processes` no `impact` e no
`detect_changes`, os 4 resources que faltam (`clusters`/`processes`/`cluster/{x}`/
`process/{x}`) e o prompt `generate_map`. Critério M5 (spec 001): O2 (stress, 5 repos) e
O3 (velocidade) re-medidos e reportados com as camadas novas ligadas.

## 2. Decisões de brainstorming (2026-07-11)

| Questão | Decisão |
|---|---|
| Algoritmo | **Porte fiel do Leiden vendorizado do oráculo** (graphology-communities-leiden, 747 linhas CJS) com o MESMO RNG (mulberry32, seed 0xc0de) e mesmos parâmetros — não é só paridade: Louvain pode gerar comunidades internamente DESCONEXAS (defeito estrutural corrigido pelo Leiden — Traag et al. 2019), exatamente na topologia hub/ponte de call graphs. O porte idêntico dá validação determinística nó-a-nó contra o oráculo |
| Routes/Tools | **Adiados para SP próprio** (10 extractors por framework no oráculo — ciclo inteiro à parte). Tabelas Route/Tool continuam vazias, documentadas |
| Payload do `query` | **Aditivo**: mantém `symbols[]` (contrato SP5) e ADICIONA `processes[]` agrupados no mesmo payload — sem breaking |
| Enrichment | **Só heurístico** (como o oráculo SEM LLM): `heuristicLabel` por pasta dominante/prefixo comum; `keywords`/`description`/`enrichedBy` vazios |

Decisões técnicas derivadas:

- **Persistência por canal paralelo** (mesmo padrão comprovado do `CodeEmbedding` na SP5): `PersistContext` ganha as rows de Community/Process/memberships/steps — o `Node`/`Edge` core do grafo NÃO muda (as colunas específicas — cohesion, processType, step… — não cabem no Node fixo, e `step` não existe no Edge).
- **Novo crate `cartoengram-insight`** (leiden + communities + processes + scoring), dependendo só de `cartoengram-graph` — testável isolado; a CLI orquestra `analyze → insight::detect → persist`.
- **Default ON no analyze** (paridade com o oráculo; o Leiden em ~40k arestas roda em segundos). Sem flag na v1; report ganha contagens e tempos.

## 3. Escopo

**Entra:** crate `cartoengram-insight`; porte do Leiden (com teste de equivalência contra o
vendored REAL via `node`, disponível na máquina); detecção de communities (parâmetros do
oráculo, incl. large-mode) e processes (entry-point scoring + BFS + dedup do oráculo);
persistência (writers CSV + COPY das 4 famílias de rows, `step` real no CodeRelation);
report do analyze; superfícies destravadas no MCP (query aditivo, context participation,
affected_processes ×2, 4 resources, prompt `generate_map`, atualização do schema resource
e das descrições que diziam "até M5"); `cartoengram query` reflete os processes no `--json`;
aceitação com O2/O3 re-medidos.

**Não entra (handoff):** Routes/Tools (SP próprio); enrichment LLM; incremental de
communities (recompute total a cada analyze — como o rebuild é a nossa filosofia, é o
caminho natural); `task_context`/`goal` re-ranking (segue registrado); ENTRY_POINT_OF como
aresta (o oráculo grava `entryPointId`/`terminalId` como colunas do Process — seguimos igual).

## 4. Arquitetura

```
crates/insight/  cartoengram-insight
  src/lib.rs        API: detect(&KnowledgeGraph) -> InsightResult
  src/leiden.rs     porte fiel do vendored (index.cjs + utils.cjs):
                    UndirectedLeidenIndex, fases move/refine/aggregate,
                    rng mulberry32 injetável (seed 0xc0de em produção)
  src/communities.rs grafo de clustering (CALLS/EXTENDS/IMPLEMENTS entre
                    Function/Class/Method/Interface conectados; large>10k:
                    conf≥0.5, grau≥2, resolution 2.0, maxIter 3; senão 1.0/∞),
                    singletons descartados, heuristicLabel (pasta dominante →
                    prefixo comum → "Area N"), cohesion (fração interna, amostra 50)
  src/processes.rs  entry-point scoring (ratio callees/(callers+1), exported,
                    padrões handle*/on*/*Controller etc., test files excluídos,
                    top 200) → BFS (depth 10, branching 4, CALLS conf≥0.5,
                    minSteps 3, cap 12 traces/entry) → dedup subset + por par
                    entry/terminal → top 75 por comprimento → processType
                    intra/cross pelas communities tocadas
```

- `InsightResult { communities: Vec<CommunityRow>, memberships: Vec<(String, String)>,
  processes: Vec<ProcessRow>, steps: Vec<StepRow>, stats }` — rows com as colunas EXATAS
  do DDL SP2 (Community: id/label/heuristicLabel/keywords[]/description/enrichedBy/
  cohesion/symbolCount; Process: id/label/heuristicLabel/processType/stepCount/
  communities[]/entryPointId/terminalId).
- **store**: `PersistContext.insight: Option<InsightRows>`; writers CSV (Community.csv,
  Process.csv, e as arestas MEMBER_OF/STEP_IN_PROCESS como pares de CodeRelation com
  `step` preenchido nos steps) no MESMO tmp/COPY/swap. Pares novos no produto FROM/TO:
  `símbolo→Community (MEMBER_OF)` e `símbolo→Process (STEP_IN_PROCESS)` — conferir se o
  produto do SP2 já os inclui (Community/Process→símbolos existe; a direção correta do
  oráculo é símbolo→Community/Process — validar contra o schema dele e ajustar os pares).
- **cli**: `analyze` chama `insight::detect` pós-resolução (default ON); report:
  `insight { communities, processes, modularity, entry_points }` + `insight_ms`.
- **mcp**: engine/queries ganham o mapa uid→processes (carregado com o resto);
  `query` agrega `processes[]` (processos cujos steps intersectam os hits, rank pela
  soma dos scores RRF dos hits contidos, top 5, com `matchedSymbols`); `context` ganha
  `processes[]` (participação com step); `impact`/`detect_changes` ganham
  `affected_processes` (processos tocados pelos símbolos de d1..N / mudados); resources
  novos espelham o formato YAML do oráculo (§7 da spec SP4).

## 5. Porte do Leiden — contrato de fidelidade

- Fonte: `~/apps/community/GitNexus/gitnexus/vendor/leiden/{index.cjs,utils.cjs}` — porte
  estrutura a estrutura (mesmos nomes de fase; RNG mulberry32 idêntico bit a bit; mesma
  ordem de iteração de nós/arestas — a ordem de inserção no grafo de clustering precisa
  replicar a do oráculo: nós em ordem de iteração do grafo, arestas dedup por par).
- **Teste de equivalência** (o coração da validação): harness que serializa o grafo de
  clustering (JSON), roda o vendored via `node` (presente na máquina — o gitnexus roda
  nela) e compara a PARTIÇÃO (mapa nó→community, mesmo seed) com o porte Rust. Corre em
  3 grafos: fixture sintética pequena, fixture de resolução, e o grafo real do GitNexus
  (este último na aceitação). Sem `node` no PATH → teste `ignored` com aviso (não falha
  o workspace em máquinas sem node).
- Determinismo interno: duas execuções Rust no mesmo grafo → partição idêntica.

## 6. Contratos novos nas tools (aditivos)

| Tool | Acréscimo |
|---|---|
| `query` | `processes[]: {id, label, processType, stepCount, matchedSymbols[uids], score}` (top 5 por soma de scores RRF dos hits contidos); symbols[] intacto |
| `context` | `processes[]: {id, label, processType, step}` (participação do símbolo) |
| `impact` | `affected_processes[]: {id, label, processType, atDepth}` (processos com algum step no byDepth) — deixa de ser omitido |
| `detect_changes` | `affected_processes[]` idem (processos tocados pelos changed_symbols) |
| Resources | `cartoengram://repo/{n}/clusters`, `.../processes`, `.../cluster/{name}`, `.../process/{name}` — formato YAML do oráculo (top 20/50, heuristicLabel/cohesion/symbolCount; trace passo a passo no detail) |
| Prompts | `generate_map` (adaptação do oráculo: context → clusters → processes → top 5 process details → mermaid + ARCHITECTURE.md) |
| Schema resource | Community/Process saem de "EMPTY até M5" → documentados como populados; Route/Tool permanecem vazios (SP próprio) |

Nomes/lookup: `cluster/{name}` e `process/{name}` resolvem por `heuristicLabel` (case-insensitive; ambíguo → lista candidatos), igual ao oráculo.

## 7. Testes e critérios de aceitação

- **Unit (insight)**: leiden em grafos mínimos com partição conferida (2 cliques + ponte);
  determinismo (2 runs idênticos); heuristicLabel (pasta dominante, skip genéricas,
  prefixo comum, fallback); cohesion; entry-point scoring (ratio/exported/padrões/test
  files); BFS de traces (depth/branching/ciclos/minSteps); dedups (subset e endpoint).
- **Equivalência**: partição Rust == vendored via node (fixtures; `ignored` sem node).
- **Integração (store/cli)**: persist com insight rows → Cypher confirma Community/
  Process/MEMBER_OF/STEP_IN_PROCESS com `step` real; report do analyze.
- **Integração (mcp)**: fixture com processos detectáveis (cadeia ≥3 steps) → query com
  `processes[]`, context com participação, impact/detect_changes com affected_processes,
  4 resources novos, prompt.
- **Aceitação SP6**: (1) GitNexus real — communities/processes gerados; equivalência da
  partição com o vendored no grafo REAL; comparação das contagens/labels top-10 com o
  índice `.gitnexus` do oráculo; (2) O2: 5 repos de stress sem crash com insight ON,
  RSS reportado; (3) O3: overhead do insight no analyze (alvo: analyze total continua
  ≪ gitnexus); (4) query/context/impact com processos via protocolo MCP real; (5) doc
  de resultados PASS/FAIL.

## 8. Riscos

| Risco | Mitigação |
|---|---|
| Porte do Leiden divergir sutilmente (ordem de iteração, floats) | Teste de equivalência contra o vendored REAL com mesmo seed é o Task 1 (fail-fast); comparação em 3 grafos incl. o real |
| Ordem de inserção do grafo de clustering ≠ oráculo → partição diferente mesmo com Leiden correto | Especificada no §5; o teste de equivalência serializa O NOSSO grafo e alimenta o vendored com ele (isola o algoritmo da construção) — a comparação com o `.gitnexus` real (construção deles) é secundária/qualitativa |
| Explosão de STEP_IN_PROCESS rows (75 proc × ≤10 steps = ≤750, trivial) | Sem risco real; contagens no report |
| `step` no CSV de CodeRelation muda o writer compartilhado | Writer novo dedicado para os pares de insight (não toca o caminho existente) |
| Node ausente na máquina de CI futura | Teste de equivalência `ignored` com aviso; determinismo interno cobre regressões |
| Overhead do insight no analyze quebra O3 | Medido na aceitação; large-mode do oráculo já limita (conf≥0.5, grau≥2, maxIter 3) |
