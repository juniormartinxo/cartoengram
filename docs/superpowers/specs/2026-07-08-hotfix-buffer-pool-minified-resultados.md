# Hotfix — crash de persist no zellij: resultados

**Status:** corrigido e verificado com corridas reais · **Data:** 2026-07-08
**Origem:** achado do SP-Bench ([2026-07-07-sp-benchmark-aceitacao.md](2026-07-07-sp-benchmark-aceitacao.md) §3)
**Plano:** [2026-07-08-hotfix-buffer-pool-minified.md](../plans/2026-07-08-hotfix-buffer-pool-minified.md)
**Commits:** `653524e` (guarda de minificados, ingest) · `b0ba87b` (margem no buffer pool, store)

## 1. Causa raiz

`zellij-client/assets/xterm.js` (290KB) é um bundle JS minificado vendorizado — por ser minificado, o arquivo inteiro é **uma única linha de ~292.000 caracteres**. O parser (`cartoengram-ingest`) encontrava ~604 "métodos" dentro dessa linha (padrões de função em JS minificado), e cada um herdava a linha inteira como `content` no CSV de persistência (porque `start_line == end_line`). Isso sozinho gerava **~190MB de conteúdo repetido** de um total de ~220MB no `Method.csv`, o que esgotava o buffer pool do lbug (160MiB) durante o `COPY`.

**Não era sobre volume real de código Rust** (hipótese inicial, errada, registrada no doc de aceitação do SP-Bench) — era conteúdo patológico de um único arquivo vendorizado.

## 2. Correções aplicadas (as duas decididas pelo usuário: "ambos")

### 2.1 Guarda no ingest contra arquivos minificados (`653524e`)

- Nova constante `MAX_LINE_LEN = 5.000` bytes em `crates/ingest/src/parse.rs` — qualquer arquivo com uma linha excedendo esse limite tem a extração de símbolos pulada (nenhum `DefFact`/`CallFact`), evitando o trabalho de parse e a poluição do grafo com nós espúrios.
- O **File node continua sendo criado normalmente** (via `build_structure`, caminho independente do parse) — só os símbolos (Function/Method/etc.) daquele arquivo específico são suprimidos.
- Novo contador `skipped_minified`, propagado: `ParseOutput` → `AnalyzeReport` → texto do CLI (`skips: ... minified=N ...`) → `--json` (automático via serde).
- Skip silencioso (sem `eprintln!`), consistente com `skipped_too_large`/`skipped_non_utf8` (arquivos que falham de verdade continuam logados via `files_failed`).

### 2.2 Margem adicional no buffer pool (`b0ba87b`)

- `BUFFER_POOL_SIZE_BYTES`: 160MiB → **224MiB** (defesa em profundidade, não a correção primária — o guard acima já deveria bastar sozinho).
- Teste-tripwire `buffer_pool_constants_tripwire` atualizado (valor + mensagem), preservando o histórico de calibração do SP2 (64/128MiB provaram falhar contra o corpus do GitNexus original).

## 3. Prova de aceitação — corridas reais

| repo | antes do hotfix | depois do hotfix |
|---|---|---|
| **zellij** | `persist` CRASHAVA (Buffer manager exception) | **exit 0**, wall 4.35s, RSS pico 391MB (410.300.416 bytes), `skipped_minified=3` |
| **GitNexus** | exit 0, RSS pico 398.5MB (corrida SP-Bench) | **exit 0**, wall 3.41s, RSS pico 404.9MB (424.574.976 bytes), `skipped_minified=0` |

- **zellij**: `skipped_minified=3` — havia mais arquivos minificados além do `xterm.js` identificado na investigação original (não quebra nada, é o guard funcionando como esperado). Grafo final: 319 Files, 3.450 Functions, 4.467 Methods, 13.937 CALLS, loc_total=270.249. RSS de pico dentro do orçamento de <500MB (spec SP2), com ~22% de margem.
- **GitNexus (não-regressão)**: `nodes_by_label`/`edges_by_type` somam **13.154 nós / 22.253 arestas / loc_total 502.002** — **idêntico, número a número**, à corrida de aceitação do SP-Bench (`2026-07-07-sp-benchmark-resultados.md`). `skipped_minified=0` confirma que o guard não teve falso-positivo nesse corpus. RSS subiu de 398.5MB para 404.9MB (+6.4MB), consistente com o aumento de 40% no buffer pool — ainda bem dentro do orçamento de <500MB.
- `cargo test --workspace`: 100% verde nas duas tasks (incluindo o tripwire e o teste de regressão `persist_succeeds_with_bounded_buffer_pool` do SP2).

## 4. Conclusão

O crash está corrigido e verificado com dados reais, não só testes unitários com fixtures pequenas. A causa raiz (arquivo vendorizado minificado) tem agora uma guarda dedicada que deve prevenir o mesmo problema em qualquer repo futuro com asset semelhante; o bump do buffer pool é margem adicional, não a muleta principal. Nenhuma regressão detectada no repo que já funcionava.
