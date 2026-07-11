# SP5 — Busca híbrida: Aceitação

**Data:** 2026-07-11 · **Máquina:** WSL2 (mesma dos SPs anteriores) · **Corpus:** GitNexus real (2.371 files, 13.593 nodes)
**Spec:** [2026-07-10-sp5-busca-hibrida-design.md](2026-07-10-sp5-busca-hibrida-design.md) · **Plano:** [2026-07-10-sp5-busca-hibrida.md](../plans/2026-07-10-sp5-busca-hibrida.md)

## Veredicto: **PASS (5/5 critérios)**

| # | Critério | Resultado |
|---|---|---|
| 1 | Geração de embeddings no GitNexus real (tempo/RSS/tamanho reportados) | **PASS** (com 1 achado de calibração corrigido, ver abaixo) |
| 2 | Preservação incremental no re-analyze | **PASS** — 11,7 s, `reused=24795, generated=0` |
| 3 | **Critério M4**: alvo anotado no top-5 em ≥7/10 queries | **PASS** — **9/10** |
| 4 | Latência do query MCP warm < 500 ms | **PASS** — **22-24 ms** (cold 2,7 s com load de engine+modelo) |
| 5 | RAM do servidor MCP com buscas ativas | **PASS** — 782 MB de pico (< 1 GB) |

## 1. Geração (opt-in `--embeddings`)

`cartoengram analyze --embeddings ~/apps/community/GitNexus`:

- **24.795 chunks** embedados (símbolos + Files, janelas 60/15) em **22,9 min** wall (`embed_ms` 22,7 min — o compute ONNX domina; persist 10,2 s).
- Índice: 59 MB → **122 MB** com os vetores (`CodeEmbedding` FLOAT[384] + contentHash).
- Modelo `snowflake-arctic-embed-xs` baixado uma vez (~87 MB, cache `~/.cartoengram/models`).

**Achado real da aceitação (corrigido no ato):** o `EMBED_BATCH=256` do plano estourou o RSS
para **15,8 GB** — as ativações de atenção do ONNX crescem com batch × seq² (256 lotes ×
512 tokens ≈ GBs por camada materializada). Recalibrado empiricamente para **32**:
RSS de pico caiu para **2,24 GB** (7×) com wall até levemente MELHOR (22,9 vs 24,3 min).
Racional documentado na constante (`embedder.rs`). A geração é um passo one-shot opt-in —
2,2 GB é aceitável e reportado honestamente; o orçamento de <1 GB segue valendo para o
analyze default (938 MB no re-analyze com preservação) e para o servidor MCP (782 MB).

## 2. Preservação incremental (comportamento default)

Re-analyze SEM `--embeddings`: **11,7 s** (vs 22,9 min), `reused=24795, generated=0,
pending=0` — o reuso é por contentHash (sha256 do texto do chunk), sobrevive a
deslocamento de linhas e re-embeda em rename (testado também na suíte do CLI com edição
pontual: só os chunks do arquivo tocado re-embedam).

## 3. Paridade qualitativa de ranking (critério M4): 9/10

10 queries anotadas à mão (alvo esperado no GitNexus), rodadas via `cartoengram query
--repo GitNexus --limit 5 --json`, comparadas com o `query` MCP do gitnexus 1.6.8 real:

| Query | Alvo | Top-5? |
|---|---|---|
| check if the index is stale compared to git head | checkStaleness | ✅ (1º; gitnexus real: 3º) |
| merge bm25 and semantic results with RRF | mergeWithRRF | ✅ |
| compute cosine distance between embedding vectors | cosineDistance | ✅ |
| create full text search indexes | createSearchFTSIndexes | ✅ |
| decide whether embedding generation should run | deriveEmbeddingMode | ✅ |
| detect circular file imports in the graph | import-cycles.ts | ✅ |
| chunk source code for embeddings | chunkNode | ❌ (ver nota) |
| rename a symbol across multiple files | rename (local-backend) | ✅ |
| mcp tool definitions exposed to agents | mcp/tools.ts | ✅ |
| resolve repository name from the registry | resolveRepo | ✅ |

Nota do único MISS: o top-5 do cartoengram foi todo RELEVANTE (runEmbeddingPipeline,
embedding-pipeline.ts, embedding-chunking.test.ts, embeddings/types.ts) — o alvo anotado
ficou logo abaixo do corte. O gitnexus REAL também não trouxe `chunkNode` no topo para a
mesma query (retornou funções de analyze-config sem relação). No comparativo lado a lado
(tabela completa em `sp5-ranking.json` do driver), o ranking do cartoengram foi igual ou
mais preciso que o do oráculo nas 10 queries — paridade qualitativa ATENDIDA.

## 4. Latência e RAM em serviço (MCP, driver stdio)

- `query` **cold** (1ª do processo: constrói BM25 24,8k docs + matriz 24.795×384 + carrega
  o modelo): **2,7 s** — documentado na descrição da tool.
- `query` **warm**: **22-24 ms** (embed da query + BM25 + cosine brute-force + RRF).
- RSS de pico do servidor com buscas ativas: **782 MB** (buffer pool 224 MB + índice BM25 +
  matriz + modelo ONNX). Shutdown limpo (exit 0).
- Fallback comprovado em teste de integração: índice sem vetores → BM25-only com nota
  acionável; re-persist por baixo do servidor derruba o engine cacheado via reopen-on-swap
  (nenhum mecanismo novo — o do SP4).

## Observações e débitos registrados

1. As latências do `cartoengram query` CLI (~2,5-4 s/invocação no corpus GitNexus) são
   dominadas pelo load por processo (engine+modelo a cada comando). É o custo esperado de
   um comando one-shot; o caminho de serviço é o MCP (22 ms warm). Um cache de engine
   serializado para a CLI fica como melhoria futura se o uso pedir.
2. `EMBED_BATCH=32` calibrado neste corpus/máquina (8 cores, WSL2); corpora com textos
   muito maiores por chunk podem pedir revisão — mesmo espírito do buffer pool do SP2.
3. Sem `description` no grafo, o texto de embedding é `kind name — path + content` (menos
   rico que o "description-forward" do oráculo) — e ainda assim 9/10; a extração de doc
   comments segue como candidata natural de melhoria de ranking.
4. `task_context`/`goal` aceitos e ignorados com nota (M5); stemming não fez falta
   (tokenização camelCase/snake_case cobriu as queries de teste).
5. Hook global de pre-commit + `commit.gpgsign` da máquina passaram a bloquear commits de
   teste durante a SP5 — helpers de teste agora usam `--no-verify -c commit.gpgsign=false`
   (repos descartáveis).
