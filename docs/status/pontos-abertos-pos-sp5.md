# Pontos abertos vs GitNexus — consolidação pós-SP5

**Data:** 2026-07-11 · **Complementa:** [paridade-gitnexus.md](paridade-gitnexus.md) (paridade de SUPERFÍCIE — CLI/MCP/resources; escrito durante a SP5)
**Atualização de status sobre aquele relatório:** SP5/M4 foi **aceita** em 2026-07-11 (PASS 5/5, ranking 9/10 no top-5 contra o gitnexus real — [2026-07-11-sp5-aceitacao.md](../superpowers/specs/2026-07-11-sp5-aceitacao.md)).

Este documento consolida o que as aceitações/reviews das SPs registraram como aberto — os itens de **profundidade** que uma comparação de superfície não mostra — e os cruza com a priorização do relatório de paridade. Cada item tem origem rastreável.

## 1. Fast-follows de RESOLUÇÃO (ingest) — alto valor, custo baixo/médio

Estes afetam a QUALIDADE de `context`/`impact`/`trace`/`detect_changes` em qualquer superfície (MCP ou CLI) e são os candidatos nº 1 de um hotfix-SP:

| # | Item | Origem | Efeito hoje | Custo |
|---|---|---|---|---|
| 1.1 | ✅ **RESOLVIDO (hotfix 2026-07-11)** — a causa-raiz era a resolução de path NodeNext (`.js`→`.ts`), não o mecanismo de re-export; imports do GitNexus 765→7.700, arestas +65%, `checkStaleness` com 3 callers únicos. Ver [resultados](../superpowers/specs/2026-07-11-hotfix-resolucao-resultados.md) | Aceitação SP4 §achado 1 | — | — |
| 1.2 | ✅ **RESOLVIDO (hotfix 2026-07-11)** — `build.rs::emit_membership` por span-containment + `impl_blocks` (Rust ancora no tipo); GitNexus: 1.715 HAS_METHOD + 420 HAS_PROPERTY; `trace` Classe→Método funcionando | Aceitação SP4 §achado 2 | — | — |
| 1.3 | Barrel-fallback não consolidado em `heritage::resolve_hit`/`lookup::resolve_binding_to_global` (EXTENDS/IMPLEMENTS através de reexport) | Review do hotfix fast-follows SP3 | Assimetria: CALLS resolve através de barril wildcard, heranças não; não exercitado pela fixture atual | Baixo-médio |
| 1.4 | Scoped-call Rust perde receiver | Aceitação SP3 (divergência O5) | CALLS Rust com receiver qualificado sub-resolvidos | Médio |
| 1.5 | Dedup de CALLS por (caller,target) que o oráculo aplica em free-call-fallback | Review hotfix SP3 (caso `ua()`) | Contagens de CALLS levemente acima do oráculo em reexport-com-alias | Baixo (decidir SE queremos replicar — pode ser divergência aceita) |
| 1.6 | Type-annotation não capturada (typeBinding + fan-out de interface TS/JS/Python tipado) | Aceitação SP3 (limitação sistêmica aceita) | Classe inteira de CALLS via tipo não existe | **Alto** — só com decisão explícita de escopo |

## 2. Qualidade da BUSCA (pós-M4) — melhora o ranking sem mudar contrato

| # | Item | Origem | Observação |
|---|---|---|---|
| 2.1 | **Extração de `description`/doc-comments** (JSDoc/docstrings/`///`) | Spec SP5 §3 (não-entra) + aceitação SP5 obs. 3 | O oráculo indexa description no FTS E no texto de embedding ("description-forward"). Fizemos 9/10 SEM isso — é o candidato natural se o ranking precisar subir. Preenche a coluna `description` que já existe vazia no DDL desde o SP2 |
| 2.2 | `task_context`/`goal` re-ranking | Spec SP5 §5.4 (aceitos-e-ignorados com nota) | Planejado junto com M5 (o oráculo usa no ranking de processos) |
| 2.3 | Boost de campo BM25 (name vs content) | Spec SP5 §3 | Só se a aceitação de algum corpus apontar gap |
| 2.4 | Stemming | Spec SP5 §2 | Não fez falta nas 10 queries; registrado como consciência |
| 2.5 | Cache de engine para a CLI (`cartoengram query` paga 2,5-4 s de load por invocação vs 22 ms no MCP warm) | Aceitação SP5 obs. 1 | Engine serializado em disco ou daemon; só se o uso da CLI pedir |
| 2.6 | `--model-path` offline (air-gapped) | Spec SP5 §2 | Aditivo sobre o cache atual |

## 3. M5 (roadmap — o maior gap funcional, já planejado)

> **Atualização SP6 (2026-07-11):** o núcleo do M5 FOI ENTREGUE — communities
> (porte fiel do Leiden, equivalência EXATA com o vendored no grafo real do
> GitNexus) + processes (cap dinâmico fiel ao caller do oráculo), toda a cascata
> MCP (`query.processes[]`, `context.processes[]`, `affected_processes`,
> resources 8/10, `generate_map`), MEMBER_OF/STEP_IN_PROCESS persistidos.
> Aceito 7/7 — ver [aceitação](../superpowers/specs/2026-07-11-sp6-aceitacao.md).
>
> **Atualização SP7 (2026-07-12):** M5 fica COMPLETO no núcleo — Route/Tool
> populados (filesystem Next.js/Expo + decorators TS/Python/Django + Tools
> TS/Python/Rust `#[tool]`), 4 arestas novas (HANDLES_ROUTE/HANDLES_TOOL/
> FETCHES/ENTRY_POINT_OF), `route_map`/`tool_map` no MCP (9/17 tools nominal).
> Aceito 5/5 — ver [aceitação](../superpowers/specs/2026-07-12-sp7-aceitacao.md).
> **Débitos deixados explicitamente de fora do SP7** (registrados na spec §2 e
> na aceitação): middleware chains, response shapes (`responseKeys`/
> `errorKeys`), `accessedKeys` em consumers, fetch wrappers/templates/
> auto-detecção/Expo-nav (só `fetch('/literal')` cru é coberto), `shape_check`/
> `api_impact` (dependem de PDG/taint, fora da v1), PHP/Laravel/Spring/Blade
> (linguagens não parseadas por cartoengram).

### 3.1 Granularidade dos clusters vs oráculo (novo, da aceitação SP6)

Os labels top batem com o oráculo (Visitors, Configs, Typescript, Taint,
Storage, Impact-pdg), mas nossos clusters são menores e mais fragmentados
(maior cluster: 53 símbolos vs 901; "Visitors" aparece 7× no top 20). O Leiden
é comprovadamente idêntico — a causa é o grafo de clustering mais ESPARSO
(nosso resolvedor emite menos CALLS em TS que o do oráculo). Melhora quando os
débitos de resolução §1.x forem atacados; não é ação de clustering.

## 4. Ergonomia CLI (priorização do relatório de paridade, endossada)

~~Wrappers CLI para tools MCP existentes (`context`, `impact`, `trace`, `cypher`, `detect-changes`) — custo baixo por reuso direto da lib (o padrão foi estabelecido pelo `query` na SP5)~~ ✅ **FEITO (2026-07-29)**: os 5 subcomandos foram entregues no SP8 sobre uma ponte síncrona (`cli_bridge.rs`), com saída JSON pretty idêntica à tool MCP correspondente — inclusive testado byte-a-byte contra o servidor MCP real (`context`/`impact`/`trace`/`cypher`). Ver [spec SP8](../superpowers/specs/2026-07-12-sp8-cli-wrappers-design.md). Falta `status`/`clean`/`remove`/`doctor`/`index` e `check` (ciclos de import — pequeno e útil em CI, hoje nem MCP nem CLI). Ver [paridade-gitnexus.md §Priorização](paridade-gitnexus.md).

## 5. Débitos operacionais e robustez (acumulados, nenhum bloqueante)

| # | Item | Origem |
|---|---|---|
| 5.1 | LRU/fechamento de conexões e engines por repo no servidor MCP (N repos abertos = N×224 MiB de buffer pool + estruturas de busca) | Plano SP4 §9 + SP5 §6 |
| 5.2 | `EMBED_BATCH=32` calibrado neste corpus/máquina (mesmo espírito do buffer pool do SP2) — recalibrar se corpora com chunks maiores aparecerem | Aceitação SP5 §1 |
| 5.3 | `write_meta` não-atômico; janela de crash entre os 2 renames do swap (auto-cura no próximo persist); cleanup de tmp-* sem lock (canibalização teórica de persist concorrente) | Review SP2 (diferidos) |
| 5.4 | rustflags OpenSSL sem cobertura aarch64/macOS (portabilidade do build) | SP2 (documentado) |
| 5.5 | `list` alinha por bytes, não chars | Review SP2 |
| 5.6 | Marcação de test files no grafo (pré-requisito para `includeTests` no trace/impact — hoje divergência documentada) | Spec SP4 §3 |
| 5.7 | ~~RSS de RE-analyze excede o fresh em ~100 MiB (ReadHandle da fase de embeddings sobre índice antigo sem vetores)~~ ✅ **FEITO (2026-07-11)**: gate por `stats.embeddings` no cartoengram.json (`Some(0)` pula a abertura; campo ausente = pré-hotfix = abre, conservador). Re-analyze 573→486-496 MiB, de volta ao orçamento. Ver [resultados](../superpowers/specs/2026-07-11-hotfix-rss-reanalyze-resultados.md) | Aceitação SP6 §5 |

## 6. Paridade fina de parâmetros das tools (baixa prioridade, documentada nas descrições)

`cypher` sem `params` (prepared statements); `detect_changes` sem `worktree` (linked worktrees); `impact` sem `timeoutMs`; sem `branch`/`service`/`@group` em tudo (dependem de multi-branch/groups, fora da v1). Origem: spec SP4 §3 (handoff).

## 7. Confirmados FORA da v1 (não documentar como pendência, salvo mudança de escopo)

PDG/taint (`explain`, `pdg_query`, `--pdg`), groups/cross-repo/Contract Registry, wiki/augment/publish, `rename` assistido, HTTP/Web UI (`serve`, `mcp --http`, `eval-server`), `setup`/`uninstall` de editores. Base: spec 001 (não-objetivos) + relatório de paridade §Itens fora da v1.

## Recomendação de sequência

1. ~~**Hotfix-SP de resolução** (itens 1.1 + 1.2)~~ ✅ **FEITO (2026-07-11)** — com um bônus: bug do engine lbug (`r.type IN [...]` corrompe bindings no scan multi-pair) descoberto e contornado em `impact`/`trace`; ver [resultados](../superpowers/specs/2026-07-11-hotfix-resolucao-resultados.md).
2. ~~**M5 núcleo** (communities + processes + cascata MCP)~~ ✅ **FEITO (2026-07-11, SP6)** — equivalência exata com o vendored no grafo real; ver [aceitação](../superpowers/specs/2026-07-11-sp6-aceitacao.md).
3. ~~**SP de Route/Tool** (fecha o M5)~~ ✅ **FEITO (2026-07-12, SP7)** — routes/tools + ENTRY_POINT_OF + `route_map`/`tool_map`; ver [aceitação](../superpowers/specs/2026-07-12-sp7-aceitacao.md).
4. ~~**CLI wrappers**~~ ✅ **FEITO (2026-07-29, SP8)** — 5 subcomandos (`context`/`impact`/`trace`/`cypher`/`detect-changes`) sobre `cli_bridge.rs`; ver [spec SP8](../superpowers/specs/2026-07-12-sp8-cli-wrappers-design.md). Resta **`check`** (ciclos de import) + os subcomandos de gestão (`status`/`clean`/`remove`/`doctor`/`index`) — ergonomia, custo baixo, pode ser feito junto com qualquer ciclo.
5. **2.1 (descriptions)** se/quando o ranking precisar subir de 9/10 — também alimenta labels/descrições de communities.
6. **1.x restantes** (densidade de resolução) — agora com efeito visível dobrado: melhora impact/trace E a granularidade dos clusters (§3.1).
7. **Débitos de superfície do SP7** (§3, novo) — middleware/response shapes/
   fetch wrappers/templates/`shape_check`/`api_impact` — só se algum caso de
   uso real exigir.
