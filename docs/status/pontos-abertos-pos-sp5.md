# Pontos abertos vs GitNexus — consolidação pós-SP5

**Data:** 2026-07-11 · **Complementa:** [paridade-gitnexus.md](paridade-gitnexus.md) (paridade de SUPERFÍCIE — CLI/MCP/resources; escrito durante a SP5)
**Atualização de status sobre aquele relatório:** SP5/M4 foi **aceita** em 2026-07-11 (PASS 5/5, ranking 9/10 no top-5 contra o gitnexus real — [2026-07-11-sp5-aceitacao.md](../superpowers/specs/2026-07-11-sp5-aceitacao.md)).

Este documento consolida o que as aceitações/reviews das SPs registraram como aberto — os itens de **profundidade** que uma comparação de superfície não mostra — e os cruza com a priorização do relatório de paridade. Cada item tem origem rastreável.

## 1. Fast-follows de RESOLUÇÃO (ingest) — alto valor, custo baixo/médio

Estes afetam a QUALIDADE de `context`/`impact`/`trace`/`detect_changes` em qualquer superfície (MCP ou CLI) e são os candidatos nº 1 de um hotfix-SP:

| # | Item | Origem | Efeito hoje | Custo |
|---|---|---|---|---|
| 1.1 | **Re-export NOMEADO** (`export { x } from './y'`) não resolve CALLS através dele | Aceitação SP4 §achado 1 | Símbolos consumidos via barrel nomeado aparecem SEM callers (`checkStaleness` do GitNexus: 0 CALLS entrantes no nosso grafo) — `impact` upstream silenciosamente vazio | Baixo (o mecanismo de `resolve_binding_recursive` do hotfix wildcard já existe; falta cobrir o caso nomeado) |
| 1.2 | **HAS_METHOD/HAS_PROPERTY nunca emitidos** pelo ingest (só existem no DDL/enum) | Aceitação SP4 §achado 2 | `trace` não desce de Class→Method; `context` sem categoria has_method; `impact` com relationTypes HAS_METHOD sempre vazio. Class→Method estrutural é informação que o parse JÁ tem | Baixo (emissão estrutural no build) |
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

Communities (Leiden) + Processes + Route/Tool. **Destrava em cascata:** `query` agrupado por processos (a maior divergência de payload vs oráculo), `affected_processes` no `impact`/`detect_changes`, resources `clusters`/`processes`/`cluster/{x}`/`process/{x}`, prompt `generate_map`, arestas MEMBER_OF/STEP_IN_PROCESS, e — depois dele — `route_map`/`tool_map`/`api_impact`. As tabelas já existem vazias no DDL desde o SP2. É um ciclo SP completo (brainstorming→spec→plano).

## 4. Ergonomia CLI (priorização do relatório de paridade, endossada)

Wrappers CLI para tools MCP existentes (`context`, `impact`, `trace`, `cypher`, `detect-changes`) — custo baixo por reuso direto da lib (o padrão foi estabelecido pelo `query` na SP5); depois `status`/`clean`/`remove`/`doctor`/`index` e `check` (ciclos de import — pequeno e útil em CI, hoje nem MCP nem CLI). Ver [paridade-gitnexus.md §Priorização](paridade-gitnexus.md).

## 5. Débitos operacionais e robustez (acumulados, nenhum bloqueante)

| # | Item | Origem |
|---|---|---|
| 5.1 | LRU/fechamento de conexões e engines por repo no servidor MCP (N repos abertos = N×224 MiB de buffer pool + estruturas de busca) | Plano SP4 §9 + SP5 §6 |
| 5.2 | `EMBED_BATCH=32` calibrado neste corpus/máquina (mesmo espírito do buffer pool do SP2) — recalibrar se corpora com chunks maiores aparecerem | Aceitação SP5 §1 |
| 5.3 | `write_meta` não-atômico; janela de crash entre os 2 renames do swap (auto-cura no próximo persist); cleanup de tmp-* sem lock (canibalização teórica de persist concorrente) | Review SP2 (diferidos) |
| 5.4 | rustflags OpenSSL sem cobertura aarch64/macOS (portabilidade do build) | SP2 (documentado) |
| 5.5 | `list` alinha por bytes, não chars | Review SP2 |
| 5.6 | Marcação de test files no grafo (pré-requisito para `includeTests` no trace/impact — hoje divergência documentada) | Spec SP4 §3 |

## 6. Paridade fina de parâmetros das tools (baixa prioridade, documentada nas descrições)

`cypher` sem `params` (prepared statements); `detect_changes` sem `worktree` (linked worktrees); `impact` sem `timeoutMs`; sem `branch`/`service`/`@group` em tudo (dependem de multi-branch/groups, fora da v1). Origem: spec SP4 §3 (handoff).

## 7. Confirmados FORA da v1 (não documentar como pendência, salvo mudança de escopo)

PDG/taint (`explain`, `pdg_query`, `--pdg`), groups/cross-repo/Contract Registry, wiki/augment/publish, `rename` assistido, HTTP/Web UI (`serve`, `mcp --http`, `eval-server`), `setup`/`uninstall` de editores. Base: spec 001 (não-objetivos) + relatório de paridade §Itens fora da v1.

## Recomendação de sequência

1. **Hotfix-SP de resolução** (itens 1.1 + 1.2, talvez 1.3): barato, melhora TODAS as tools de grafo, e o 1.1 é um falso-negativo silencioso de `impact` — o tipo de erro que corrói confiança de agente.
2. **M5** (ciclo completo): maior gap funcional restante; destrava a cascata de paridade (processos no query, resources, route/tool).
3. **CLI wrappers + check** (ergonomia, custo baixo, pode ser feito junto com qualquer ciclo).
4. **2.1 (descriptions)** se/quando o ranking precisar subir de 9/10 — ou junto do M5, que também consome descriptions nas communities.
