# Hotfix — RSS do re-analyze (ponto aberto 5.7)

Data: 2026-07-11 · Origem: aceitação SP6 §5 (`2026-07-11-sp6-aceitacao.md`)

## Problema

Medido na aceitação SP6 (cópia limpa do GitNexus): analyze fresh = 470 MiB
de RSS de pico; RE-analyze do mesmo repo = 573 MiB (+103 MiB), acima do
orçamento de <500 MB do SP2 — justamente no cenário mais comum em uso real
(re-indexação incremental).

Causa (isolada empiricamente): a fase de embeddings do SP5
(`embeddings_phase` em `crates/cli/src/main.rs`) abre um
`ReadHandle` (buffer pool de 224 MiB) sobre o índice ANTIGO para preservar
vetores por contentHash — mesmo quando o índice não tem vetor nenhum, que é
o caso de quem nunca rodou `--embeddings`.

## Fix

Gate barato por metadado, sem tocar na calibração do buffer pool:

1. `IndexStats` (`crates/store/src/meta.rs`) ganha
   `embeddings: Option<u64>` (`#[serde(default)]`, omitido quando `None`).
   `persist()` grava `Some(embeddings_copied)` — o persist recria o DB
   inteiro, então o contador É o total da tabela. Bônus de paridade: o
   registry do oráculo também carrega `stats.embeddings`.
2. `embeddings_phase` lê o `cartoengram.json` do índice antigo ANTES de
   abrir o `ReadHandle`:
   - `Some(0)` → nada a preservar; NÃO abre o índice (o fix).
   - `Some(n>0)` → abre e preserva (caminho atual, custo legítimo).
   - `None`/meta ausente/ilegível (índice pré-hotfix) → abre como hoje —
     NUNCA descartar vetores por um metadado desconhecido (a alternativa
     `u64` com default 0 causaria perda silenciosa de embeddings em
     índices antigos; rejeitada).

Alternativa descartada: abrir a leitura com buffer pool reduzido — exigiria
recalibração empírica (lição do SP2) e não elimina o custo no caso
dominante (tabela vazia).

## Testes

- store: persist grava `stats.embeddings` no `cartoengram.json` (0 sem
  rows; N com rows). RED → impl → GREEN.
- cli: meta SEM o campo `embeddings` (simulando índice pré-hotfix) + DB com
  vetores → re-analyze PRESERVA (caminho conservador comprovado).
- Regressão: suite inteira (preservação real já coberta por
  `embeddings_cli.rs`).

## Aceitação

Corridas reais na cópia do GitNexus: re-analyze pós-fix com RSS ~fresh
(alvo: eliminar os ~100 MiB do gap; ambos < 500 MB). Doc de resultados +
atualizar pontos-abertos (5.7) + memória.
