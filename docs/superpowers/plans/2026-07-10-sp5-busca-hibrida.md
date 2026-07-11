# SP5 — Busca híbrida (BM25 + embeddings + RRF): Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `query` (tool MCP + novo `cartoengram query`) vira busca híbrida BM25+semântica com RRF K=60; embeddings arctic-embed-xs 384D opt-in (`analyze --embeddings`), incrementais por contentHash, persistidos em `CodeEmbedding` no mesmo atomic swap. Critério M4: paridade qualitativa de ranking com o GitNexus (≥7/10 queries anotadas com alvo no top-5).

**Architecture:** 7º crate `cartoengram-search` (tokenizer code-aware, BM25 in-process, cosine brute-force, RRF, chunking+hash, wrapper fastembed) — depende de `cartoengram-store` para carregar docs/vetores via `ReadHandle`; `store` ganha a tabela `CodeEmbedding` + CSV `FLOAT[384]` + leitura em lote; CLI orquestra a fase de embeddings (preservar/gerar) e ganha `Cmd::Query` (reusa `mcp::repos::RepoManager`); MCP troca a implementação do `query` com caches por repo derrubados pelo reopen-on-swap existente.

**Tech Stack:** `fastembed` (pin exato definido no Task 1; hoje 5.17.2 — puxa `ort`, download de lib ONNX no BUILD), `sha2` (contentHash); resto herdado.

**Spec:** `docs/superpowers/specs/2026-07-10-sp5-busca-hibrida-design.md`

## Global Constraints

- **Contratos = spec §5** (texto de embedding/chunking/hash §5.1, fluxo do analyze §5.2, BM25/semantic/RRF §5.3, tool query §5.4, CLI §5.5). Divergências conscientes já registradas na spec (merge por uid; sem description) não são re-decididas aqui.
- **Modelo nos testes**: testes UNIT nunca tocam o modelo (embed fake via closure/trait). Testes de INTEGRAÇÃO que geram embeddings usam `Embedder::new(model_cache_dir())` onde `model_cache_dir()` = `${CARTOENGRAM_HOME:-~/.cartoengram}/models` — mas os testes passam esse path FIXO da máquina explicitamente (não o tempdir de `CARTOENGRAM_HOME` do teste!), para o download (~45-90 MB) acontecer UMA vez e ser reusado por toda a suíte.
- **fastembed é sync**: no MCP, embedding de query e construção de caches rodam em `spawn_blocking` (padrão SP4).
- Determinismo: BM25/RRF com desempates totais por uid; ONNX em CPU é determinístico para o mesmo texto.
- `CodeEmbedding` NÃO entra em `symbol_tables()` (não é símbolo consultável) nem nos pares FROM/TO de CodeRelation; o teste `baseline_has_31_node_tables` passa a 32 com comentário justificando.
- TDD binding: RED no momento natural, capturado VERBATIM via `tee`; GREEN depois. Builds com ort/fastembed são LONGOS na primeira vez (download de lib no build) — sempre Bash `run_in_background`, nunca declarar falha por timeout de foreground.
- stdout do servidor MCP continua sagrado (nenhum print no caminho do query híbrido; progresso de download do modelo no ANALYZE pode ir a stderr).
- Commits frequentes, mensagens convencionais em português.

---

### Task 1: Spike fastembed + FLOAT[384] — crate search + validação fail-fast dos 2 riscos

**Files:**
- Modify: `Cargo.toml` (raiz: member `crates/search`; workspace dep `cartoengram-search`)
- Create: `crates/search/Cargo.toml` (deps: anyhow, serde, serde_json, sha2, fastembed pinado, cartoengram-store workspace; dev: tempfile, lbug workspace? — lbug via cartoengram-store nos testes)
- Create: `crates/search/src/lib.rs` (stub com mods comentados)
- Create: `crates/search/tests/spike.rs`

**Interfaces:**
- Produces: dep `fastembed` pinada e compilando; conhecimento validado e REGISTRADO: (a) API real do fastembed 5.x (`TextEmbedding::try_new`, `InitOptions` com `model_name`/`cache_dir`, `EmbeddingModel::SnowflakeArcticEmbedXS`, `.embed(batch, None)`, e COMO embedar QUERY — se `query_embed` existe ou se o prefixo de query do arctic é manual: registrar a forma exata); (b) dims == 384; (c) sanidade semântica (par similar < par distinto em distância); (d) sintaxe de `FLOAT[384]` em DDL + COPY CSV + SELECT roundtrip no lbug (formato do campo array no CSV — ex.: `"[0.1,0.2,...]"` — e como o Value volta na leitura: `Value::List`/`Array` de `Float`); (e) tempo de primeiro build e tamanho do binário (registrar no relatório).

- [ ] **Step 1: Manifests** — member + `cargo add fastembed -p cartoengram-search` e trocar por pin exato `=X.Y.Z` (registrar). `sha2 = "0.10"` no workspace deps.
- [ ] **Step 2: Testes-spike (falhando por crate/dep)** — `tests/spike.rs`:

```rust
//! Spike fail-fast (spec §8): fastembed/arctic-embed-xs + FLOAT[384] no lbug.

fn model_cache() -> std::path::PathBuf {
    // cache FIXO da máquina (Global Constraint): download 1x p/ toda a suíte
    let home = std::env::var_os("HOME").unwrap();
    std::path::PathBuf::from(home).join(".cartoengram/models")
}

#[test]
fn fastembed_arctic_xs_dims_and_sanity() {
    use fastembed::{EmbeddingModel, InitOptions, TextEmbedding};
    let mut m = TextEmbedding::try_new(
        InitOptions::new(EmbeddingModel::SnowflakeArcticEmbedXS)
            .with_cache_dir(model_cache()),
    )
    .unwrap();
    let v = m
        .embed(vec!["parse git diff hunks", "map diff to symbols", "chocolate cake recipe"], None)
        .unwrap();
    assert_eq!(v[0].len(), 384);
    let cos = |a: &[f32], b: &[f32]| {
        let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
        let na: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
        let nb: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
        dot / (na * nb)
    };
    assert!(
        cos(&v[0], &v[1]) > cos(&v[0], &v[2]),
        "par similar deveria vencer par distinto"
    );
    // QUERY embedding: validar a forma exata (query_embed / prefixo manual) e
    // registrar no relatório — ajustar este teste à API real.
}

#[test]
fn lbug_float_array_copy_roundtrip() {
    use lbug::{Connection, Database, SystemConfig};
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("e.csv");
    // formato do array no CSV: validar aspas/colchetes (propósito do spike)
    std::fs::write(&csv, "\"e1\",\"n1\",\"[0.25,0.5,0.75]\"\n").unwrap();
    let db = Database::new(dir.path().join("toy"), SystemConfig::default()).unwrap();
    let conn = Connection::new(&db).unwrap();
    conn.query("CREATE NODE TABLE E (id STRING, nodeId STRING, embedding FLOAT[3], PRIMARY KEY (id))").unwrap();
    conn.query(&format!("COPY E FROM '{}'", csv.display())).unwrap();
    let result = conn.query("MATCH (e:E) RETURN e.embedding").unwrap();
    let row = result.into_iter().next().unwrap();
    let s = format!("{:?}", row[0]);
    assert!(s.contains("0.25") && s.contains("0.75"), "{s}");
}
```

(dev-deps do search incluem `lbug = { workspace = true }`? — lbug não está em workspace.deps; adicionar `lbug = "=0.18.0"` como dev-dep direto do search para o spike, OU mover o teste de roundtrip para `crates/store/tests/` no Task 3 — escolher no RED o que compilar mais simples e registrar.)

- [ ] **Step 3: RED** — background: `cargo test -p cartoengram-search --test spike 2>&1 | tee /tmp/sp5-task1-red.txt | tail -20` (primeira execução baixa ort no build e o modelo no run — DEMORA; timeout generoso).
- [ ] **Step 4: GREEN + registro** — assinaturas reais, pin, forma do query-embed, formato CSV do array, tempo de build, delta de tamanho do binário.
- [ ] **Step 5: Commit** — `feat(search): spike fastembed/arctic-embed-xs + FLOAT[384] no lbug validados`

---

### Task 2: search core puro — tokenize + bm25 + rrf

**Files:**
- Create: `crates/search/src/tokenize.rs`, `src/bm25.rs`, `src/rrf.rs`
- Modify: `crates/search/src/lib.rs` (mods + re-exports)

**Interfaces:**
- `tokenize(text: &str) -> Vec<String>` — split em não-alfanumérico, split camelCase (`fooBar`→`foo`,`bar`) e snake_case, lowercase, termos com 2..=64 chars.
- `Bm25Index::build(docs: impl Iterator<Item = (String /*uid*/, String /*text*/)>) -> Bm25Index` (k1=1.2, b=0.75; índice invertido + doc_len + avgdl); `fn search(&self, query: &str, limit: usize) -> Vec<(String, f64)>` ordenado (score desc, uid asc); `fn doc_count(&self)`.
- `rrf_merge(bm25: &[(String, f64)], semantic: &[(String, f64 /*distance*/)], limit: usize) -> Vec<RrfHit>` — `RrfHit { uid, score, sources: Vec<&'static str>, bm25_rank: Option<usize>, semantic_distance: Option<f64> }`; `score = Σ 1/(60+rank)`; ordena (score desc, uid asc).

- [ ] **Step 1: Testes (falhando)** — unit nos módulos: tokenizer (camelCase/snake_case/unicode/dígitos/limites — `"parseGitDiff_hunks2"` → `["parse","git","diff","hunks2"]`…); BM25 num corpus de 4 docs com ranking conferido à mão (termo raro > termo comum; doc curto > doc longo p/ mesmo tf; determinismo de empate); RRF (só-bm25, só-semantic, interseção soma, K=60 conferido numericamente: rank 1 → 1/61).
- [ ] **Step 2: RED** — tee `/tmp/sp5-task2-red.txt`.
- [ ] **Step 3: Implementar.** **Step 4: GREEN** — tee `/tmp/sp5-task2-green.txt`.
- [ ] **Step 5: Commit** — `feat(search): tokenizer code-aware, BM25 in-process e fusão RRF`

---

### Task 3: search text.rs (chunking+hash) + semantic.rs (cosine+dedup) + store FLOAT[384]

**Files:**
- Create: `crates/search/src/text.rs`, `src/semantic.rs`
- Modify: `crates/store/src/schema.rs` (tabela `CodeEmbedding`; NÃO entra em SYMBOL_TABLES nem nos pares REL; teste 31→32 ajustado com justificativa)
- Modify: `crates/store/src/read.rs` (leitura em lote: `read_embeddings(&ReadHandle) -> Result<Vec<EmbeddingRow>>` convertendo `Value::List/Array`→`Vec<f32>`)
- Modify: `crates/store/src/lib.rs` (export `EmbeddingRow`, `slice_lines` promovida a `pub`)
- Create/Modify: testes correspondentes

**Interfaces:**
- `text.rs`: `Chunk { node_uid, chunk_index, start_line, end_line, text, content_hash }`; `pub fn chunks_for(kind: &str, name: &str, file_path: &str, start_line: u64, end_line: u64, content: &str) -> Vec<Chunk>` — cabeçalho `"{kind} {name} — {filePath}\n"` + janelas de 60 linhas/overlap 15 do content; hash = sha256 hex do TEXTO do chunk; `pub fn embedding_row_id(node_uid, chunk_index)` = `"{uid}#{idx}"`.
- `semantic.rs`: `SemanticMatrix { rows: Vec<SemanticRow> }` com `SemanticRow { node_uid, chunk_index, start_line, end_line, vector: Vec<f32> }`; `fn search(&self, query_vec: &[f32], limit: usize, max_distance: f64) -> Vec<(String /*node_uid*/, f64 /*distance*/)>` — cosine, filtro max_distance, dedup por node_uid (melhor chunk), ordena (distance asc, uid asc).
- `store`: `EmbeddingRow { id, node_id, chunk_index, start_line, end_line, vector: Vec<f32>, content_hash }` (serde); DDL `CodeEmbedding` conforme spec §4 (FLOAT[384]).

- [ ] **Step 1: Testes (falhando)** — chunking: nó de 10 linhas → 1 chunk com spans reais; 150 linhas → 3 chunks (1-60, 46-105, 91-150) com overlap 15; hash estável quando o texto não muda e sensível a rename (cabeçalho muda); cosine/max_distance/dedup com vetores sintéticos ortogonais; store: DDL executa (tabela nova), roundtrip persist→`read_embeddings` com 2 rows de FLOAT[384] fake (persist ainda não escreve embeddings — teste insere via CSV/COPY direto na DB de teste, reaproveitando o formato validado no spike).
- [ ] **Step 2: RED** → **Step 3: Implementar** → **Step 4: GREEN** (tees `/tmp/sp5-task3-*.txt`).
- [ ] **Step 5: Commit** — `feat(search,store): chunking com contentHash, matriz semântica e tabela CodeEmbedding`

---

### Task 4: store persist com embeddings + search embedder/pipeline

**Files:**
- Modify: `crates/store/src/lbug_store.rs` (`PersistContext` ganha `pub embeddings: Vec<EmbeddingRow>` — vazio = tabela vazia; rows entram nos CSVs/COPY dentro do MESMO tmp/swap), `crates/store/src/csv.rs` (writer da CodeEmbedding: vetor → `"[f1,f2,...]"` no formato validado)
- Create: `crates/search/src/embedder.rs` (wrapper fastembed: `Embedder::new(cache_dir) -> Result<Self>`, `embed_batch(&mut self, texts) -> Result<Vec<Vec<f32>>>` em lotes de 256, `embed_query(&mut self, text) -> Result<Vec<f32>>` com a forma de query registrada no Task 1)
- Create: `crates/search/src/pipeline.rs` — a parte PURA da preservação/geração:
  - `pub struct EmbedPlan { pub rows: Vec<EmbeddingRow>, pub pending: Vec<Chunk>, pub stats: EmbedStats }`
  - `pub fn plan(chunks: Vec<Chunk>, old_by_hash: &HashMap<String, Vec<f32>>) -> EmbedPlan` (reuso por hash → rows; resto → pending)
  - `pub fn generate(plan: EmbedPlan, embed: &mut dyn FnMut(&[String]) -> anyhow::Result<Vec<Vec<f32>>>) -> Result<(Vec<EmbeddingRow>, EmbedStats)>` — testável com closure fake
  - `EmbedStats { generated, reused, pending, skipped_by_cap }`

**Interfaces:** ajustar TODOS os construtores de `PersistContext` existentes (testes SP2/SP4 + CLI) com `embeddings: vec![]` — mudança mecânica listada aqui para não surpreender.

- [ ] **Step 1: Testes (falhando)** — persist com 2 EmbeddingRows fake → reabrir → `read_embeddings` devolve os 2 (roundtrip pelo caminho REAL do persist/swap); pipeline: plan/generate com closure fake (reuso total, reuso parcial, geração, contagens).
- [ ] **Step 2-4: RED → Implementar → GREEN** (tees `/tmp/sp5-task4-*.txt`).
- [ ] **Step 5: Commit** — `feat(store,search): persist de CodeEmbedding no atomic swap + pipeline incremental por hash`

---

### Task 5: HybridEngine (search) — carga via ReadHandle + busca ponta a ponta

**Files:**
- Create: `crates/search/src/engine.rs`
- Modify: `crates/search/src/lib.rs`

**Interfaces:**
- `pub struct HybridEngine { bm25: Bm25Index, matrix: SemanticMatrix, meta: HashMap<String, SymbolMeta> }` — `SymbolMeta { name, kind, file_path, start_line, end_line }`.
- `pub fn load(handle: &ReadHandle, kind_filter: Option<&str>) -> Result<HybridEngine>` — docs BM25 = symbol_tables()+File (`name+"\n"+content`), matriz = `read_embeddings` (senão vazia), meta junto. (kind_filter aplicado na carga? NÃO — engine é cacheado por repo; kind filtra NA BUSCA.)
- `pub struct HybridResult { uid, name, kind, file_path, start_line, end_line, sources, score, semantic_distance: Option<f64> }`
- `pub fn search(&self, query: &str, query_vec: Option<&[f32]>, limit: usize, kind: Option<&str>, max_distance: f64) -> Vec<HybridResult>` — BM25 + (se query_vec e matriz não-vazia) semantic → RRF → filtro kind → top-limit; `pub fn has_vectors(&self)`.

- [ ] **Step 1: Testes (falhando)** — integração com fixture persistida SEM vetores (BM25-only: `has_vectors()==false`, busca por "top" acha) e COM vetores fake injetados via persist (query_vec sintético próximo de um chunk → semantic acha, RRF une, kind filtra).
- [ ] **Step 2-4: RED → Implementar → GREEN** (tees `/tmp/sp5-task5-*.txt`).
- [ ] **Step 5: Commit** — `feat(search): HybridEngine — carga do índice e busca híbrida ponta a ponta`

---

### Task 6: CLI — analyze --embeddings (preservar/gerar/cap/report) + Cmd::Query

**Files:**
- Modify: `crates/cli/Cargo.toml` (dep `cartoengram-search`), `crates/cli/src/main.rs`
- Create: `crates/cli/tests/embeddings_cli.rs`, `crates/cli/tests/query_cli.rs`

**Interfaces (spec §5.2/§5.5):**
- `analyze` flags: `--embeddings`, `--drop-embeddings`, `--embeddings-node-limit` (default 50_000; 0 desativa). Fluxo: pós-`analyze()`: (1) se NÃO `--drop-embeddings` e índice antigo existe → `read_embeddings` do handle antigo → mapa hash→vetor; (2) `chunks_for` de todos os elegíveis (iterar graph por arquivo, 1 read por arquivo, `slice_lines`); (3) `pipeline::plan`; (4) se `--embeddings` e nodes ≤ cap → `Embedder::new(model_cache_dir())` + `generate` (progresso em stderr); senão pending fica de fora; (5) `persist` com as rows. Report texto+`--json`: `embeddings {generated, reused, pending, skipped_by_cap}`, `embed_ms`, `model` quando gerou.
- `model_cache_dir()` = `${CARTOENGRAM_HOME:-~/.cartoengram}/models` (helper no search).
- `Cmd::Query { text, --repo, --limit (10), --kind, --json }` — resolve via `mcp::repos::RepoManager` (único/cwd/--repo); `HybridEngine::load` + `embed_query` (só se `has_vectors`); max_distance 0.5 (CLI); saída texto `rank. name (kind) — filePath:startLine [sources] score` ou `--json` (payload §5.4).

- [ ] **Step 1: Testes (falhando)** — `embeddings_cli.rs` (MODELO REAL, cache fixo; background, 1º run baixa): fixture git-copiada → `analyze --embeddings` → `--json` com `generated > 0`; re-analyze SEM flag → `reused == generated_anterior && generated == 0`; editar a.py + `--embeddings` → `generated` pequeno (>0) e `reused` alto; `--drop-embeddings` → 0/0; `--embeddings-node-limit 1` → `skipped_by_cap == true/contagem` e aviso em stderr. `query_cli.rs`: query texto acha `top` na fixture embedada com `[bm25 + semantic]`; `--json` válido; sem vetores → nota BM25-only.
- [ ] **Step 2-4: RED → Implementar → GREEN** (tees `/tmp/sp5-task6-*.txt`; TODOS os testes existentes do workspace seguem verdes — construtores de PersistContext atualizados no Task 4).
- [ ] **Step 5: Commit** — `feat(cli): fase de embeddings no analyze (opt-in, incremental, cap) e comando query híbrido`

---

### Task 7: MCP — tool query híbrida + caches por repo + fallback

**Files:**
- Modify: `crates/mcp/Cargo.toml` (dep `cartoengram-search`), `crates/mcp/src/tools/query.rs` (reescrita), `crates/mcp/src/repos.rs` (caches), `crates/mcp/src/server.rs` (descrição nova da tool; nota de load do modelo)
- Modify: `crates/mcp/tests/tools_basic.rs` (asserts do novo contrato)

**Interfaces (spec §5.4):**
- `repos.rs`: `OpenRepo` ganha `engine: OnceLock<Arc<HybridEngine>>`; derrubado no reopen (já acontece — OpenRepo é substituído). `RepoManager` ganha `embedder: Mutex<Option<Embedder>>` global lazy (`fn embed_query(&self, text) -> Result<Option<Vec<f32>>>` — `None` se o engine do repo não tem vetores; load do modelo na primeira necessidade, em spawn_blocking no chamador).
- `tools/query.rs`: args `search_query, kind?, limit (10, 1..=100), include_content (false), repo?, task_context?, goal?` (dois últimos aceitos e ignorados com `note`); fluxo: resolve → engine (build lazy em spawn_blocking) → se `has_vectors` embed_query (max_distance 0.6) → `engine.search` → payload `symbols[] {uid, name, kind, filePath, startLine, endLine, sources, score, semanticDistance?, content?}` + `note` dinâmica (híbrida / BM25-only acionável). `include_content` busca content via query pontual (mesmo helper do context).
- Testes in-process: fixture embedada real (helper do common ganha `index_repo_embedded` usando o cache fixo de modelo) → query híbrida com `sources` contendo `semantic`; fixture sem vetores → nota BM25-only; `kind` filtra; pós re-persist (reopen) o cache é reconstruído (query segue correto); `task_context` presente não quebra.

- [ ] **Step 1-4: Testes (falhando) → RED → Implementar → GREEN** (tees `/tmp/sp5-task7-*.txt`; suite inteira do workspace verde).
- [ ] **Step 5: Commit** — `feat(mcp): tool query híbrida com caches por repo, fallback BM25-only e nota dinâmica`

---

### Task 8: Aceitação SP5

**Files:**
- Create: `docs/superpowers/specs/2026-07-10-sp5-aceitacao.md`

Pré-condição: Tasks 1-7 concluídos, workspace verde, `cargo build --release` (background).

- [ ] **Step 1:** `cartoengram analyze --embeddings ~/apps/community/GitNexus` — registrar: wall total, `embed_ms`, generated/reused, RSS pico, tamanho do índice antes/depois (`du .cartoengram`).
- [ ] **Step 2:** re-analyze SEM `--embeddings` — preservação comprovada (`reused` ≈ total, `generated == 0`, wall em segundos).
- [ ] **Step 3 (critério M4):** ~10 queries anotadas à mão (alvo esperado no GitNexus — ex.: "check if index is stale", "reciprocal rank fusion merge", "git diff hunk parsing", "mcp tool definitions", "embedding cache preservation"…): rodar `cartoengram query` e o `query` do gitnexus real (MCP dele) — tabela lado a lado no doc; **PASS se alvo no top-5 do cartoengram em ≥7/10**. Se <7/10: iterar tokenizer/pesos DENTRO da SP (loop previsto na spec §8) e re-medir antes de aceitar.
- [ ] **Step 4:** latência do `query` MCP: cold (com load de modelo) e warm (<500 ms exigido) via driver stdio do SP4; RAM do servidor com buscas ativas (VmHWM).
- [ ] **Step 5:** doc de resultados (números, tabela de ranking, PASS/FAIL por critério; honestidade: FAIL é FAIL) + commit `docs(sp5): resultados de aceitação`.

---

## Self-Review (executado na escrita do plano)

1. **Spec coverage:** §2 decisões → Tasks 1 (fastembed/cache), 2 (BM25 próprio), 6 (opt-in/CLI), 7 (MCP) · §4 arquitetura → Tasks 1-5 · §5.1 → Task 3 · §5.2 → Tasks 4/6 · §5.3 → Tasks 2/3/5 · §5.4 → Task 7 · §5.5 → Task 6 · §6 caches → Task 7 · §7 testes/aceitação → cada task + Task 8 · §8 riscos → Task 1 (spike duplo), Global Constraints (modelo em testes, builds background), Task 8 Step 3 (loop de ranking).
2. **Placeholder scan:** pin do fastembed e forma exata do query-embed resolvidos no Task 1 com registro obrigatório; formato CSV do FLOAT[] validado no spike e consumido nos Tasks 3/4; local do teste de roundtrip lbug (search vs store) decidido no RED do Task 1 e registrado.
3. **Type consistency:** `EmbeddingRow` (Task 3, store) consumido em 4/5/6; `Chunk`/`chunks_for` (Task 3) em 4/6; `EmbedPlan/Stats` (Task 4) em 6; `HybridEngine/HybridResult` (Task 5) em 6/7; `PersistContext.embeddings` (Task 4) atualiza TODOS os construtores existentes (SP2/SP4 tests + CLI) — mudança mecânica declarada; `slice_lines` promovida a pub no Task 3 e usada no Task 6.
4. **Colisões previstas:** teste `baseline_has_31_node_tables` → 32 (Task 3, justificado); contrato do query muda (matchType sai) — testes do SP4 em `tools_basic.rs` atualizados no Task 7, não silenciosamente; fixture embedada nos testes MCP reusa o cache fixo de modelo (sem N downloads).
