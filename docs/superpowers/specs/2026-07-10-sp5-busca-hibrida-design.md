# SP5 — Busca híbrida (BM25 + embeddings + RRF): Design

**Status:** aprovado (brainstorming + spec, 2026-07-10) · **Data:** 2026-07-10 · **Plano:** [docs/superpowers/plans/2026-07-10-sp5-busca-hibrida.md](../plans/2026-07-10-sp5-busca-hibrida.md)
**Contexto macro:** [docs/specs/001-spec-v1.md](../../specs/001-spec-v1.md) (M4) · **Antecessor:** SP4 completo (servidor MCP, aceitação 5/5)
**Sucessores:** M5 (communities/processes) fará o `query` agrupar por processo (o payload de símbolos daqui vira o degrau intermediário documentado).

## 1. Objetivo

O `query` (tool MCP e novo comando CLI) passa de lexical para **busca híbrida**: BM25 (keyword) + busca semântica (embeddings arctic-embed-xs 384D) fundidas por **RRF (K=60)** — paridade qualitativa de ranking com o GitNexus (critério M4 da spec 001). Embeddings são **opt-in** (`analyze --embeddings`), incrementais por hash de conteúdo, persistidos no índice LadybugDB com o mesmo atomic swap.

## 2. Decisões de brainstorming (2026-07-10)

| Questão | Decisão |
|---|---|
| Engine BM25 | **Próprio em Rust, in-process** (~200 linhas): índice invertido construído no primeiro query do repo e cacheado; invalidado de graça pelo reopen-on-swap do SP4. Descartados: extensão FTS do lbug (dylib dinâmica com download em runtime quebra O6 + dores #1403/#1489 do oráculo em conexões read-only como a nossa) e tantivy (segunda fonte de verdade exigiria estender o atomic swap) |
| Modelo ONNX | **Download no 1º uso + cache persistente** via `fastembed` (que suporta `SnowflakeArcticEmbedXS` nativamente — MESMO modelo do oráculo, paridade real de vetores); cache em `~/.cartoengram/models`; sem rede → erro acionável. `--model-path` offline fica como extensão futura aditiva |
| Geração | **Opt-in `--embeddings`** (paridade com o oráculo): analyze default segue nos ~3-4s e PRESERVA vetores existentes; `--embeddings` gera/completa incrementalmente por contentHash; cap de 50k nós (`--embeddings-node-limit`, 0 desativa). Sem vetores → query responde BM25-only com nota acionável |
| Superfície | **MCP + CLI**: a tool `query` troca a implementação (mesmo nome, novo payload documentado) e nasce `cartoengram query "<texto>"` reusando a mesma lib — também é o instrumento da aceitação (comparação de ranking via shell) |

Decisões técnicas derivadas:

- **Merge RRF por `uid`** (não por filePath como o oráculo): nossa identidade de símbolo é mais precisa e o `query` retorna símbolos, não arquivos — divergência consciente registrada (sucessor independente).
- **Busca vetorial brute-force em memória** (cosine): é o que o PRÓPRIO oráculo usa em produção (`exact-search.ts`; o índice HNSW da extensão vector existe lá mas não é o caminho servido). Por construção ≤50k nós × 384D ⇒ ≤76 MB; GitNexus ~21 MB, sub-ms.
- **Sem stemming** no BM25 v1: tokenização code-aware (split camelCase/snake_case) vale mais que stemmer de prosa em identificadores; registrado como melhoria futura se a aceitação apontar gap.
- **`matchType` sai do payload do query** (era o contrato do lexical SP4); entra `sources`/`score` — breaking documentado na descrição da tool.

## 3. Escopo

**Entra:** 7º crate `cartoengram-search` (bm25, semantic, rrf, texto-de-embedding/chunking/hash, geração via fastembed); tabela `CodeEmbedding` no DDL do store + COPY de `FLOAT[384]`; fase opcional de embeddings no `analyze` (gerar/preservar/incremental + cap + report); `cartoengram query` na CLI (texto e `--json`); tool MCP `query` híbrida com fallback BM25-only; caches de busca por repo no servidor (invalidação via reopen-on-swap); aceitação de paridade qualitativa de ranking contra o GitNexus real.

**Não entra (handoff):** extensões FTS/vector do lbug; índice ANN (HNSW) — brute-force basta por construção; `description`/`methodNames`/`fieldNames` no texto de embedding (não existem no nosso grafo; texto será name+kind+path+content — divergência do "description-forward" do oráculo, documentada); processos/agrupamento no query (M5); stemming/stopwords; `--model-path` offline; re-ranking por task_context/goal (aceitos como args, ignorados com nota — paridade de schema com o oráculo sem fingir ranking que não fazemos); boost de campo no BM25 (name vs content).

## 4. Arquitetura

```
crates/search/  cartoengram-search
  src/lib.rs        API pública consumida por cli e mcp
  src/tokenize.rs   tokenizer code-aware: split não-alfanumérico + camelCase +
                    snake_case, lowercase, termos 2..64 chars (sem stemming)
  src/bm25.rs       índice invertido em memória (k1=1.2, b=0.75) + top-N
  src/semantic.rs   matriz de vetores em memória + cosine brute-force + maxDistance
  src/rrf.rs        fusão RRF K=60 por uid, sources, top-limit
  src/text.rs       texto de embedding por nó + chunking por janelas de linhas +
                    contentHash (sha256 do texto do chunk)
  src/embedder.rs   fastembed (pin exato): init com cache_dir, embed em lotes,
                    query_embed p/ a query (prefixo de query do modelo)
```

- **fastembed** com pin exato (versão fixada no plano após `cargo add`; hoje 5.17.2) — puxa `ort` (ONNX Runtime; download de lib no BUILD, não em runtime — mesmo espírito do build C++ do lbug). O crate `search` é o ÚNICO com essa dependência; `mcp` e `cli` a recebem por transitividade.
- **store**: DDL ganha `CodeEmbedding (id STRING PK, nodeId STRING, chunkIndex INT32, startLine INT64, endLine INT64, embedding FLOAT[384], contentHash STRING)` — mesmo nome/colunas do oráculo; CSV writer aprende `FLOAT[]` (sintaxe de array no COPY validada no spike); `read.rs` ganha helper de leitura em lote da tabela (para preservação e para carregar a matriz de busca).
- **cli**: `analyze` ganha `--embeddings`, `--drop-embeddings`, `--embeddings-node-limit` (default 50_000; 0 desativa) e report (`embeddings: generated/reused/skipped_cap`, `embed_ms`); novo `Cmd::Query`.
- **mcp**: `tools/query.rs` troca a implementação; `RepoManager`/caches ganham as estruturas de busca por repo (BM25 + matriz semântica + embedder lazy), derrubadas no reopen-on-swap; embedding da query via `spawn_blocking` (fastembed é sync); primeiro query híbrido paga o load do modelo (~1-2s, documentado na descrição da tool).

## 5. Contratos

### 5.1 Texto de embedding, chunking e hash (src/text.rs)

- Elegíveis: nós das `symbol_tables()` **+ File** (paridade com o FTS do oráculo, que indexa File).
- Texto do nó: `"{kind} {name} — {filePath}\n{content}"` (sem description — não existe no grafo; divergência documentada).
- Chunking por janelas de linhas do content: janela 60 linhas, overlap 15 (nós curtos = 1 chunk); cada chunk vira uma linha em `CodeEmbedding` com `chunkIndex`/`startLine`/`endLine` reais.
- `contentHash` = sha256 hex do TEXTO do chunk (inclui o cabeçalho kind/name/path — renomear símbolo re-embeda, mover linha sem mudar conteúdo reusa via hash do texto, que não inclui número de linha).
- `id` da linha = `"{nodeId}#{chunkIndex}"`.

### 5.2 Fluxo do analyze (fase embeddings, após build, dentro do persist atual)

```
1. (sempre, exceto --drop-embeddings) ANTES do swap: se índice antigo tem CodeEmbedding,
   carrega mapa contentHash → vetor (reuso é POR HASH, sobrevive a uid/linhas deslocadas)
2. gera textos+hashes dos nós atuais (elegíveis)
3. preserva: para cada chunk atual cujo hash está no mapa → reusa vetor (zero custo)
4. se --embeddings: embeda os chunks restantes em lotes (fastembed, batch 256);
   respeita o cap de nós (acima → skip com aviso e contagem no report)
   se NÃO --embeddings: chunks sem vetor ficam de fora (índice parcialmente embedado é válido)
5. linhas CodeEmbedding entram nos CSVs → COPY → mesmo atomic swap de sempre
```

- Report (texto e `--json`): `embeddings { generated, reused, pending, skipped_by_cap }`, `embed_ms`, `model: "snowflake-arctic-embed-xs"` quando gerou.
- `--drop-embeddings`: pula os passos 1-4 (índice novo sem vetores).
- Falha de download/modelo → erro acionável (índice NÃO é gravado pela metade: a fase roda antes do COPY).

### 5.3 BM25 (src/bm25.rs) e semantic (src/semantic.rs)

- Documentos BM25 = mesmos elegíveis (símbolos + File), texto = `name + "\n" + content`, construído sob demanda no primeiro query do repo (lendo as tabelas via `ReadHandle`), cacheado; k1=1.2, b=0.75; empates por (score desc, uid asc) — determinístico.
- Semantic: carrega `CodeEmbedding` inteiro do repo para uma matriz `Vec<[f32; 384]>` + metadados; query embedada com o prefixo de QUERY do modelo (`query_embed` do fastembed); cosine; `maxDistance` 0.6 no MCP, 0.5 na CLI (constantes do oráculo); resultado por chunk → dedup por nodeId (melhor chunk vence) antes do RRF.
- RRF: `score(d) = Σ 1/(60 + rank_i)` sobre as duas listas; merge por uid; `sources` registra quem achou.

### 5.4 Tool MCP `query` (novo contrato, mesmo nome)

- Args: `search_query` (req.), `kind?`, `limit` (10, 1..=100), `include_content` (false), `repo?` + aceitos-e-ignorados com nota: `task_context?`, `goal?` (paridade de schema com o oráculo; re-ranking por contexto fica p/ M5).
- Payload: `symbols[] { uid, name, kind, filePath, startLine, endLine, sources: ["bm25"|"semantic"], score, semanticDistance?, content? }` + `note` dinâmica: híbrida OK → `"hybrid BM25+semantic via RRF"`; índice sem vetores → `"BM25-only — run cartoengram analyze --embeddings for semantic search"`; primeiro uso → aviso de load do modelo na descrição da tool.
- `kind` filtra documentos por tabela (nos dois lados da fusão).

### 5.5 CLI `cartoengram query`

- `cartoengram query "<texto>" [--repo <nome|path>] [--limit N] [--kind K] [--json]`
- Texto: `rank. name (kind) — filePath:startLine [sources] score`; `--json` = payload idêntico ao da tool MCP. Repo resolvido como no MCP (único/cwd/`--repo`); erros acionáveis idênticos.

## 6. Caches e concorrência no servidor MCP

- `RepoManager` ganha, por repo aberto: `OnceCell<Bm25Index>`, `OnceCell<SemanticMatrix>` e um `Embedder` global lazy (modelo carregado uma vez por processo, compartilhado entre repos). Reopen-on-swap derruba os `OnceCell` junto com o handle (mesmo mecanismo (dev,ino) do SP4 — nenhum mecanismo novo).
- Construção do BM25/matriz roda em `spawn_blocking`; RAM adicional estimada e reportada no doc de aceitação (~30-70 MB por repo ativo no caso GitNexus; orçamento de 1 GB segue folgado). LRU de repos continua fast-follow futuro (registrado desde o SP4).

## 7. Testes e critérios de aceitação

- **Unit (search)**: tokenizer (camelCase/snake_case/unicode/limites 2..64); BM25 contra corpus mínimo com scores conferidos à mão (determinismo, empates); RRF (K=60, merge por uid, sources, limites); chunking (janela/overlap/spans reais, nó curto); contentHash estável a deslocamento de linhas e sensível a rename; cosine/maxDistance/dedup por nodeId.
- **Integração (store)**: DDL + COPY de `FLOAT[384]` roundtrip (spike do Task 1 vira teste); leitura em lote da CodeEmbedding.
- **Integração (cli)**: `analyze --embeddings` na fixture (modelo REAL, cache compartilhado da máquina) → report generated>0; re-analyze sem flag → `reused == generated` anterior, `generated == 0` (preservação); editar 1 arquivo + `--embeddings` → só os chunks daquele arquivo re-embedados; `--drop-embeddings` zera; cap: `--embeddings-node-limit 1` → skip com aviso. `cartoengram query` texto e `--json` contra a fixture (com e sem vetores).
- **Integração (mcp)**: tool `query` híbrida na fixture embedada (in-process, padrão SP4): resultado une fontes, `sources` corretos, fallback BM25-only com nota quando sem vetores, `kind` filtra, reopen-on-swap derruba os caches (re-analyze → query seguinte reflete).
- **Aceitação SP5** (doc separado, máquina do usuário): (1) `analyze --embeddings` no GitNexus real — tempo total, generated/reused, RSS pico, tamanho do índice; (2) re-analyze sem flag — preservação comprovada (reused ≈ total, segundos); (3) **paridade qualitativa de ranking (critério M4)**: ~10 queries de teste anotadas (alvo esperado a mão), rodadas via `cartoengram query` e via `query` do gitnexus real — alvo no top-5 do cartoengram em ≥7/10, tabela lado a lado no doc; (4) latência do query híbrido warm < 500 ms e cold (com load de modelo) reportada; (5) RAM do servidor MCP com buscas ativas reportada.

## 8. Riscos

| Risco | Mitigação |
|---|---|
| fastembed/ort: build (download de lib ONNX no build), API, dims, prefixo de query | Task 1 do plano = spike fail-fast: `cargo add fastembed` pinado + embed de 2 textos e 1 query, assert dims==384 e similaridade sã; registrar tempo de build/binário |
| Sintaxe de `FLOAT[384]` no CSV/COPY do lbug | Mesmo spike (Task 1): DDL + COPY de array + SELECT roundtrip numa DB de brinquedo |
| Download do modelo em teste/CI | Testes de integração usam o cache local da máquina (primeiro run baixa uma vez); testes unit não tocam o modelo |
| Latência: load do modelo no 1º query híbrido do servidor | Embedder global lazy + documentado na descrição da tool; a aceitação mede cold e warm |
| RAM dos caches de busca (BM25 + matriz) com N repos abertos | Medida na aceitação; construção sob demanda (não no open); LRU segue como fast-follow registrado |
| Qualidade do ranking sem description/stemming diverge do oráculo | O critério M4 é qualitativo com queries anotadas; se <7/10, iterar tokenizer/boost de name DENTRO da SP antes de aceitar (registrado como loop previsto) |
| ort × rustflags OpenSSL do workspace (gap aarch64/macOS herdado) | Sem mudança: gap documentado desde o SP2 permanece; spike compila no WSL alvo |
