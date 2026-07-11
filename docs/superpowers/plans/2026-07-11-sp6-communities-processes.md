# SP6 — Communities (Leiden) + Processes (M5): Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `analyze` detecta communities (Leiden, porte fiel do vendored do oráculo com RNG idêntico) e processes (entry-point scoring + BFS + dedup do oráculo), persiste nas tabelas vazias desde o SP2, e destrava a cascata nas tools MCP (query com `processes[]` aditivo, context participation, `affected_processes`, 4 resources, `generate_map`). Critério M5: O2/O3 re-medidos com insight ON + equivalência de partição com o vendored real.

**Architecture:** 8º crate `cartoengram-insight` (dep só de `cartoengram-graph`): porte do Leiden em 2 camadas (estruturas: SparseMap/SparseQueueSet/mulberry32/UndirectedLouvainIndex ~500 linhas úteis; algoritmo: undirectedLeiden+Addenda ~750 linhas) + communities.rs + processes.rs. Persistência por canal paralelo (`PersistContext.insight`, padrão CodeEmbedding), com `step` REAL no CodeRelation e pares novos símbolo→Community/Process no DDL. CLI: fase default ON pós-resolução. MCP: mapa uid→processes carregado por repo (cache derrubado no reopen — mecanismo existente).

**Fontes do porte (locais, verificadas):**
- `~/apps/community/GitNexus/gitnexus/vendor/leiden/index.cjs` (355) + `utils.cjs` (392)
- `~/apps/community/GitNexus/gitnexus/node_modules/graphology-indices/louvain.js` (só a classe `UndirectedLouvainIndex`)
- `mnemonist/sparse-map` + `sparse-queue-set` (estruturas pequenas) e `pandemonium/random-index` (`createRandomIndex` = `Math.floor(rng()*n)`)
- Parâmetros/heurísticas: `community-processor.ts` (464), `process-processor.ts` (466), `entry-point-scoring.ts` (239)

**Spec:** `docs/superpowers/specs/2026-07-11-sp6-communities-processes-design.md`

## Global Constraints

- **Fidelidade do porte é contrato**: mesma ordem de iteração de nós/arestas, mesmo RNG (mulberry32 seed 0xc0de, bit a bit — u32 wrapping + `Math.imul` = `i32::wrapping_mul`), floats `f64`, mesmos parâmetros (resolution/maxIterations/large-mode conf≥0.5 grau≥2/singletons<2/top 200 entries/depth 10/branching 4/minSteps 3/top 75/conf trace ≥0.5). Divergência consciente só com registro.
- **Teste de equivalência via node é o juiz**: harness serializa o grafo de clustering em JSON → script node roda o vendored REAL com o mesmo seed → compara partição nó-a-nó com o porte. Sem `node` no PATH → skip com `eprintln!` (nunca falha por ambiente); o determinismo interno (2 runs Rust idênticos) roda sempre.
- Direção das arestas (verificada no oráculo): **MEMBER_OF símbolo→Community** (reason `leiden-algorithm`, confidence 1.0); **STEP_IN_PROCESS símbolo→Process** com `step` 1-indexed (conferir reason exato no `pipeline-phases/processes.ts` na execução e usar o mesmo). DDL: ADICIONAR pares símbolo→Community/Process (os pares invertidos existentes ficam — inofensivos e evitam churn).
- Payload do query é ADITIVO (symbols[] intacto — testes SP5 não podem quebrar salvo acréscimos).
- TDD binding: RED verbatim via tee; builds/testes longos em background.
- Commits frequentes, convencionais, em português, **sempre `--no-gpg-sign`**.

---

### Task 1: crate insight — estruturas-base do porte (RED/GREEN unit)

**Files:** raiz `Cargo.toml` (member+dep), `crates/insight/Cargo.toml` (deps: anyhow, serde, serde_json, cartoengram-graph; dev: tempfile), `src/lib.rs`, `src/structures.rs` (SparseMap, SparseQueueSet, mulberry32+createRandomIndex), `src/louvain_index.rs` (UndirectedLouvainIndex: build a partir de lista de adjacência, isolate/move/computeNodeDegree/zoomOut/modularity/delta/fastDelta/bounds/project/collect/assign — SÓ a variante undirected, pesos 1.0).

**Interfaces:** `pub(crate) struct Mulberry32(u32)` com `next_f64()`; `SparseMap`/`SparseQueueSet` com a semântica exata do mnemonist (dense/sparse arrays, sem hashing); `UndirectedLouvainIndex::new(node_count, edges: &[(u32,u32)])` espelhando a construção do graphology (ordem de inserção preservada = ordem dos nossos vetores).

- [ ] Testes unit: mulberry32 contra 5 valores extraídos do JS real (rodar `node -e` uma vez e FIXAR os valores no teste); SparseMap/QueueSet semântica; LouvainIndex num grafo de 6 nós com modularity/delta conferidos à mão E contra o JS (`node -e` com o graphology real). RED → implementar → GREEN → commit.

### Task 2: porte do Leiden + harness de equivalência (FAIL-FAST do ciclo)

**Files:** `src/leiden.rs` (undirectedLeiden + UndirectedLeidenAddenda + tieBreaker, porte estrutura a estrutura), `tests/equivalence.rs` + `tests/vendored_runner.mjs` (script node: lê grafo JSON do stdin, roda o vendored com seed 0xc0de, imprime partição JSON).

**Interfaces:** `pub fn leiden(nodes: usize, edges: &[(u32,u32)], opts: LeidenOpts) -> LeidenResult { communities: Vec<u32>, count: usize, modularity: f64 }`; `LeidenOpts { resolution: f64, max_iterations: usize /*0=∞*/, seed: u32 }`.

- [ ] RED: equivalência em 2 fixtures (2 cliques + ponte; grafo aleatório determinístico de ~200 nós) contra o vendored via node — captura da divergência inicial. Iterar o porte até partição IDÊNTICA + modularity (tolerância 1e-9). Determinismo interno. GREEN → commit. **Se a equivalência exata se provar inalcançável em até ~3 iterações de debug, PARAR e reportar ao usuário com o diff** (não aceitar "quase igual" silenciosamente).

### Task 3: communities.rs (grafo de clustering + labels + cohesion)

**Files:** `src/communities.rs`, `src/lib.rs` (tipos `CommunityRow`/`InsightResult` parciais).

**Interfaces (espelho do community-processor.ts):** grafo de clustering = símbolos {Function, Class, Method, Interface} conectados por {CALLS, EXTENDS, IMPLEMENTS} (dedup por par, sem self-loop); large-mode >10k símbolos: conf≥0.5 (u8≥50) e grau≥2, resolution 2.0/maxIter 3 (senão 1.0/0); singletons descartados; `heuristicLabel` (pasta dominante skip {src,lib,core,utils,common,shared,helpers} → prefixo comum >2 chars → `"Area {n}"`); `cohesion` (fração de vizinhos internos, amostra 50); ordena por symbolCount desc; ids `comm_{n}`.

- [ ] Testes unit com grafo sintético (labels/cohesion/singleton/large-mode gates). RED → impl → GREEN → commit.

### Task 4: processes.rs (scoring + BFS + dedups)

**Files:** `src/processes.rs`, `src/entry_scoring.rs`.

**Interfaces (espelho do process-processor.ts + entry-point-scoring.ts):** score = ratio callees/(callers+1) × boosts (exported; padrões universais handle*/on*/process*/run*/main/*Controller/*Handler — portar a lista do arquivo; penalidade p/ util/helper/get*/set*), test files excluídos (padrões do `isTestFile`), top 200; BFS forward (CALLS conf≥0.5, depth 10, branching 4, cap 12 traces/entry, ciclos evitados, minSteps 3); dedup subset (join "->" contains) + endpoint (par entry/terminal, mais longo); top 75 por comprimento; `processType` intra/cross pelas communities; label `"Entry → Terminal"` capitalizado; ids `proc_{idx}_{sanitized}`; steps 1-indexed.

- [ ] Testes unit (scoring/padrões/testfile; traces com ciclo/branching/depth; dedups; processType). RED → impl → GREEN → commit.

### Task 5: store + CLI — persistência com step real e fase default ON

**Files:** `crates/store/src/schema.rs` (pares símbolo→Community/Process), `src/csv.rs` (writers Community.csv/Process.csv + rel CSVs de MEMBER_OF/STEP_IN_PROCESS com step preenchido), `src/lbug_store.rs` (`PersistContext.insight: Option<InsightRows>` + COPYs), `src/lib.rs` (tipos), atualizar construtores existentes (`insight: None` — 6 pontos, mecânico); `crates/cli` (dep insight, fase pós-analyze default ON, report `insight {communities, processes, modularity, entry_points}` + `insight_ms` texto/JSON).

- [ ] Testes: persist com insight rows → Cypher confirma `(s)-[:CodeRelation {type:'MEMBER_OF'}]->(c:Community)` com heuristicLabel/cohesion e `(s)-[r {type:'STEP_IN_PROCESS'}]->(p:Process)` com `r.step` REAL e colunas do Process; CLI na fixtura → report com contagens (a fixture tem cadeia greet→top→helper = 3 steps ✓ processo detectável). Goldens/contagens ajustados com justificativa. RED → impl → GREEN → commit.

### Task 6: MCP — cascata destravada

**Files:** `crates/mcp/src/repos.rs` (mapa uid→[{process meta, step}] carregado por repo, cache na geração do handle), `tools/query.rs` (+`processes[]` top 5 por soma de scores RRF dos hits contidos, com matchedSymbols), `tools/context.rs` (+`processes[]` participação), `tools/impact.rs`+`detect_changes.rs` (+`affected_processes`), `resources.rs` (4 novos + schema/context/setup atualizados — remover "EMPTY até M5" de Community/Process, manter p/ Route/Tool), `server.rs` (prompt `generate_map`, descrições atualizadas), testes (tools_basic/graph/impact + resources: fixture com processo real; reopen derruba o mapa).

- [ ] Contratos da spec §6 são o teste. RED → impl → GREEN (suite workspace inteira) → commit.

### Task 7: Aceitação SP6

- [ ] Build release; `analyze` no GitNexus real → contagens de communities/processes, modularity, `insight_ms` (O3: overhead reportado; analyze total ainda ≪ gitnexus).
- [ ] **Equivalência no grafo REAL**: serializar o grafo de clustering do GitNexus → vendored via node → partição idêntica ao porte (o teste-juiz em escala real).
- [ ] Comparação qualitativa com o `.gitnexus` do oráculo (contagens, top-10 labels lado a lado — construções dos grafos diferem, então qualitativa).
- [ ] O2: 5 repos de stress (GitNexus/zellij/d3/echarts/claude-code) com insight ON — zero crash, RSS/tempos tabelados vs baseline SP3.
- [ ] Protocolo MCP real: query com processes[], context participation, impact/detect_changes com affected_processes, 4 resources, generate_map.
- [ ] Doc de resultados PASS/FAIL + atualização de paridade-gitnexus.md (resources 8/10, células de process) e pontos-abertos + memória. Commit.

---

## Self-Review

1. **Spec coverage:** §2 decisões → Tasks 2 (porte+equivalência), 6 (query aditivo), 3 (heurístico only); §4 arquitetura → Tasks 1-5; §5 fidelidade → Global Constraints + Task 2; §6 contratos → Task 6; §7 testes/aceitação → cada task + Task 7; §8 riscos → Task 2 (fail-fast com cláusula de parada), Task 5 (writer dedicado), Task 7 (O2/O3).
2. **Placeholder scan:** reason do STEP_IN_PROCESS conferido na execução (Task 5, instrução explícita); valores do mulberry32/graphology fixados a partir do JS real no Task 1 (não inventados); pares DDL verificados (direção confirmada nesta investigação: símbolo→Community no oráculo, nosso DDL só tinha a inversa).
3. **Type consistency:** `LeidenResult` (T2) → communities.rs (T3); `CommunityRow`/`ProcessRow`/`StepRow`/`InsightResult` (T3/T4) → store (T5) → CLI (T5) → MCP (T6); `PersistContext.insight` atualiza 6 construtores (mecânico, listado).
4. **Riscos top:** porte divergir → Task 2 é fail-fast com cláusula de parada explícita; explosão de escopo do UndirectedLouvainIndex (~500 linhas além do estimado no brainstorming) — já dimensionado nos Tasks 1-2 (por isso são DOIS tasks).
