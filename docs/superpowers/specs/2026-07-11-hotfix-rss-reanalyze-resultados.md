# Hotfix RSS do re-analyze — resultados

Data: 2026-07-11 · Plano: `../plans/2026-07-11-hotfix-rss-reanalyze.md`
Origem: ponto aberto 5.7 (aceitação SP6 §5).

## Veredito: PASS — re-analyze de volta ao orçamento de <500 MiB

## O que mudou

1. `IndexStats.embeddings: Option<u64>` no `cartoengram.json`/registry
   (`Some(n)` gravado por todo persist novo; campo AUSENTE em índices
   pré-hotfix → `None` na leitura). Bônus de paridade: o registry do
   oráculo também carrega `stats.embeddings`.
2. `embeddings_phase` (CLI) consulta o meta ANTES de abrir o índice antigo:
   - `Some(0)` e sem `--embeddings` → retorna sem abrir nada (o fix).
   - `Some(0)` com `--embeddings` → gera tudo sem abrir (nada a reusar).
   - `Some(n>0)` → abre e preserva (custo legítimo, caminho inalterado).
   - `None`/meta ausente/ilegível → abre como antes — **caminho
     conservador**: nunca descartar vetores por metadado desconhecido
     (um default `0` teria causado perda silenciosa de embeddings em
     índices antigos; rejeitado no plano).

## Medições (cópia limpa do GitNexus, ~463k LOC, release)

| Cenário | RSS de pico |
|---|---|
| fresh (baseline, aceitação SP6) | 470 MiB |
| re-analyze PRÉ-fix (baseline) | 573 MiB |
| re-analyze com meta pré-hotfix (conservador, abre o índice) | 549 MiB |
| **re-analyze com gate ativo (×3)** | **496 / 488 / 486 MiB** |

- Ganho do gate: **~60-85 MiB** — o buffer pool do `ReadHandle` sobre o
  índice antigo era de fato o custo dominante do gap.
- O residual de ~16-26 MiB sobre o fresh é variância entre corridas +
  estado do `dest_dir` (swap com `lbug.old`), não uma segunda causa
  identificável; todos os re-analyze com gate ficaram DENTRO do orçamento
  de <500 MiB do SP2.
- Quem TEM embeddings continua pagando a abertura (necessária para
  preservar por contentHash) — sem mudança para esse perfil.

## Testes

- `meta_records_embeddings_count` (store): `Some(0)` sem rows, `Some(n)`
  com rows, `None` em JSON pré-hotfix (campo ausente).
- `pre_hotfix_meta_without_embeddings_field_still_preserves_vectors`
  (CLI, modelo real): índice COM vetores + meta com o campo removido →
  re-analyze preserva 100% (`reused == generated`).
- Suite completa: 40 binários de teste, zero falhas (o lifecycle do SP5
  cobre a preservação com o meta novo).
