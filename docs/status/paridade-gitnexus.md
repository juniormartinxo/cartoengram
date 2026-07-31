# Relatório de paridade com GitNexus

**Data:** 2026-07-11
**Escopo:** comparação entre o checkout atual de `cartoengram` e o GitNexus local em `/home/junior/apps/community/GitNexus`.
**Resultado curto:** Cartoengram tem paridade nominal forte no núcleo MCP v1, mas ainda não tem paridade de CLI/produto com GitNexus.

> **Nota de revisão (2026-07-11):** ortografia normalizada; adicionada a ressalva de
> `HAS_METHOD` na tabela do `trace` e o risco de interpretação nº 6 (paridade de superfície
> vs cobertura do grafo). A dimensão de profundidade que este relatório não mede está
> rastreada em [pontos-abertos-pos-sp5.md](pontos-abertos-pos-sp5.md), documento complementar.
>
> **Nota de revisão (2026-07-11, pós-SP6):** SP6 aceito (7/7 —
> `2026-07-11-sp6-aceitacao.md`): communities (porte fiel do Leiden, equivalência EXATA
> com o vendored no grafo real) e processes populados; `query.processes[]`,
> `context.processes[]`, `impact/detect_changes.affected_processes`; resources
> clusters/processes/cluster/{x}/process/{x}; prompt `generate_map`. As células
> afetadas foram atualizadas. Route/Tool seguem vazios (SP próprio) — M5 fica
> PARCIAL até lá.
>
> **Nota de revisão (2026-07-12, pós-SP7):** SP7 aceito (5/5 —
> `2026-07-12-sp7-aceitacao.md`): Route/Tool populados (detecção
> filesystem Next.js/Expo + decorators TS/Python/Django + Tools
> TS/Python/Rust `#[tool]`), arestas HANDLES_ROUTE/HANDLES_TOOL/
> FETCHES/ENTRY_POINT_OF, tools MCP `route_map`/`tool_map` (9 tools
> públicas no total, 9/17 nominal). M5 fica COMPLETO no núcleo
> (communities+processes+routes+tools). As células afetadas foram
> atualizadas.
>
> **Nota de revisão (2026-07-31, pós-SP8):** SP8 implementado: subcomandos
> CLI `context`, `impact`, `trace`, `cypher` e `detect-changes` expostos como
> wrappers finos sobre a ponte síncrona `crates/mcp/src/cli_bridge.rs`
> (`crates/cli/src/main.rs`), com teste de paridade byte-idêntica CLI vs
> payload MCP em `crates/cli/tests/tool_wrappers.rs`. Isso desatualiza as
> afirmações de "CLI mínima: `analyze`, `query`, `list`, `mcp`" e "só `query`
> existe como wrapper direto" nas §Estado verificado (linha ~57),
> §Veredito executivo (linhas ~81-82), §Paridade CLI top-level (linha ~92,
> tabela de 4 comandos) e §Detalhamento/§Contagem CLI (linhas ~124-128,
> ~142-148): a CLI top-level passa a ter 9 comandos (`analyze`, `query`,
> `list`, `mcp` + os 5 novos), e a subcategoria de wrappers diretos de tools
> passa de 1/7 para 6/7 (falta só `check`, que segue ausente também no MCP).
> O corpo histórico dessas seções não foi reescrito — esta nota registra a
> divergência para quem ler o snapshot original.

## Fontes verificadas

### Cartoengram

- CLI: `crates/cli/src/main.rs`
- Binário CLI: `crates/cli/Cargo.toml` (`[[bin]] name = "cartoengram"`)
- MCP tools: `crates/mcp/src/server.rs`, `crates/mcp/src/tools/*.rs`
- MCP resources: `crates/mcp/src/resources.rs`
- Schema: `crates/store/src/schema.rs`
- Roadmap macro: `docs/specs/001-spec-v1.md`
- SP4 MCP: `docs/superpowers/specs/2026-07-10-sp4-aceitacao.md`
- SP5 busca híbrida: `docs/superpowers/specs/2026-07-10-sp5-busca-hibrida-design.md`
- SP5 aceitação: `docs/superpowers/specs/2026-07-11-sp5-aceitacao.md`

### GitNexus

- Help fornecido pelo usuário: `gitnexus --help`
- CLI real: `/home/junior/apps/community/GitNexus/gitnexus/src/cli/index.ts`
- Subcomandos de grupo: `/home/junior/apps/community/GitNexus/gitnexus/src/cli/group.ts`
- MCP tools: `/home/junior/apps/community/GitNexus/gitnexus/src/mcp/tools.ts`
- MCP resources: `/home/junior/apps/community/GitNexus/gitnexus/src/mcp/resources.ts`

### Estado verificado nesta revisão

O checkout local lido nesta revisão já reflete o fechamento de SP5/M4:

- `docs/superpowers/specs/2026-07-11-sp5-aceitacao.md` registra **PASS (5/5 critérios)**.
- O critério M4 foi aceito com **9/10 queries anotadas** trazendo o alvo no top-5.
- `crates/cli/src/main.rs` mantém a CLI pública mínima com `analyze`, `query`, `list`, `mcp`.
- `crates/mcp/src/tools/query.rs` já implementa ranking híbrido **BM25 + semantic + RRF**, com fallback BM25-only quando o índice não tem vetores.

Por isso este relatório passa a separar:

- **M3/SP4 aceito:** núcleo MCP v1 aceito.
- **M4/SP5 aceito:** busca híbrida aceita, ainda com retorno centrado em `symbols[]`.
- **M5/SP6 aceito (parcial no milestone):** communities + processes populados e
  cascateados no MCP.
- **M5/SP7 aceito (completa o núcleo do milestone):** Route/Tool populados
  (filesystem + decorators + Django + Tools TS/Python/Rust), 4 arestas novas
  (HANDLES_ROUTE/HANDLES_TOOL/FETCHES/ENTRY_POINT_OF), `route_map`/`tool_map`
  no MCP.
- **Gap principal remanescente:** superfície CLI/produto fora do núcleo v1
  e os débitos de resolução (§1.x dos pontos abertos).

## Veredito executivo

Cartoengram **não é um substituto drop-in do GitNexus hoje**. Isso está alinhado com a spec 001: Cartoengram se declara um "sucessor independente", não um clone 1:1. O GitNexus serve como oráculo de validação durante o porte, mas o produto pode divergir quando houver justificativa registrada.

A paridade se divide em três camadas:

| Camada | Paridade nominal | Leitura correta |
|---|---:|---|
| CLI top-level | 4/23 comandos GitNexus, excluindo `help` | Baixa. Cartoengram tem CLI mínima: `analyze`, `query`, `list`, `mcp`. |
| CLI direta de tools | 1/7 wrappers GitNexus | Baixa. Só `query` existe como comando direto; `context`, `impact`, `trace`, `cypher`, `detect-changes`, `check` não existem como CLI. |
| MCP tools públicas | 9/17 tools GitNexus | Média-boa nominal. As 7 tools-alvo O4 + `route_map`/`tool_map` (SP7) existem. |
| MCP núcleo v1 | 7/7 | Alta nominal. O objetivo O4 da spec está coberto por nomes. |
| Query híbrida | Boa no escopo M4/M5 | BM25 + semantic + RRF aceito; desde o SP6 o MCP também agrega `processes[]` (top 5 por soma de scores RRF). |
| Produto GitNexus completo | Parcial baixo | Faltam setup/uninstall, HTTP server, web UI bridge, status/doctor/clean/remove, wiki, augment, publish, groups, PDG/taint, API impact (`shape_check`/`api_impact` seguem ausentes), rename. |

## Paridade CLI top-level

### Cartoengram CLI atual

O enum `Cmd` em `crates/cli/src/main.rs` tem 4 comandos explícitos:

| Comando | Status | Fonte | Observação |
|---|---|---|---|
| `analyze` | Presente | `Cmd::Analyze` | Indexa repo, persiste `.cartoengram/`, reporta stats; no checkout atual também preserva/gera embeddings SP5. |
| `query` | Presente no checkout atual | `Cmd::Query` | Busca híbrida BM25 + semântica quando há vetores; retorna símbolos. |
| `list` | Presente | `Cmd::List` | Lista o registry global de repos indexados. |
| `mcp` | Presente | `Cmd::Mcp` | Inicia servidor MCP stdio. Sem `--http`. |

`help` e `--version` são fornecidos pelo `clap`, mas não aparecem como subcomandos de produto.

### GitNexus CLI top-level

Pelo help fornecido e por `gitnexus/src/cli/index.ts`, GitNexus expõe estes comandos top-level:

| Comando GitNexus | Existe no Cartoengram CLI? | Paridade | Observações |
|---|---:|---|---|
| `setup` | Não | Ausente | GitNexus configura MCP, skills e hooks para editores/agentes. Cartoengram só expõe `cartoengram://setup` como resource MCP; não altera configurações locais. |
| `uninstall` | Não | Ausente | Remove entradas MCP, skills e hooks. Não há equivalente. |
| `analyze` | Sim | Parcial | Cartoengram cobre indexação e persistência; GitNexus tem muito mais flags operacionais, PDG, skills, branch slots, workers, provider de embeddings, AGENTS/CLAUDE injection. |
| `index` | Não | Ausente | GitNexus registra uma `.gitnexus/` existente sem reanálise. Não há comando para registrar `.cartoengram/` existente. |
| `serve` | Não | Fora de escopo v1 | GitNexus sobe HTTP para Web UI. Spec 001 recomenda não incluir HTTP na v1. |
| `mcp` | Sim | Parcial | Cartoengram suporta stdio. GitNexus também suporta `--http`, `--host`, `--port`, `--auth-token`. |
| `list` | Sim | Boa | Ambos listam repos indexados. Detalhes de formato diferem. |
| `status` | Não | Ausente | Staleness existe em resource MCP/context, mas não como CLI. |
| `doctor` | Não | Ausente | GitNexus reporta capacidades de runtime e configuração de embeddings. |
| `clean` | Não | Ausente | Não há limpeza local de `.cartoengram/` por CLI. |
| `remove` | Não | Ausente | Não há remoção por alias/nome/path a partir do registry. |
| `wiki` | Não | Fora de escopo v1 | Spec 001 lista wiki/context files como não-objetivo da v1. |
| `augment` | Não | Ausente | Usado por hooks GitNexus para enriquecer buscas. Não há hooks equivalentes. |
| `publish` | Não | Ausente | Integração com understand-quickly não existe. |
| `query` | Sim | Parcial | Cartoengram busca símbolos; GitNexus busca execution flows/processos. |
| `context` | Não como CLI | Parcial via MCP | Tool existe no MCP, mas falta wrapper CLI. |
| `impact` | Não como CLI | Parcial via MCP | Tool existe no MCP, mas falta wrapper CLI; funcionalidade é menor. |
| `trace` | Não como CLI | Parcial via MCP | Tool existe no MCP, mas falta wrapper CLI. |
| `cypher` | Não como CLI | Parcial via MCP | Tool existe no MCP, mas falta wrapper CLI. |
| `detect-changes` / `detect_changes` | Não como CLI | Parcial via MCP | Tool existe no MCP, mas falta wrapper CLI. |
| `check` | Não | Ausente | Nem CLI nem MCP público hoje. |
| `eval-server` | Não | Ausente | GitNexus expõe servidor HTTP leve para chamadas rápidas em avaliação. |
| `group` | Não | Fora de escopo v1 | Groups/cross-repo são não-objetivo v1. |
| `help` | Automático | N/A | Ambos têm help automático, mas não conta como funcionalidade de produto. |

### Contagem CLI

Excluindo `help`:

- GitNexus top-level: 23 comandos.
- Cartoengram top-level: 4 comandos.
- Paridade nominal: **4/23 = 17,4%**.

Se contar apenas os wrappers diretos de tools:

- GitNexus wrappers: `query`, `context`, `impact`, `trace`, `cypher`, `detect-changes`, `check`.
- Cartoengram wrappers: `query`.
- Paridade nominal nessa subcategoria: **1/7 = 14,3%**.

Observação importante: `context`, `impact`, `trace`, `cypher` e `detect_changes` existem como tools MCP em Cartoengram; o gap aqui é de **superfície CLI**, não necessariamente de capacidade mínima.

## Detalhamento de `analyze`

### Cartoengram `analyze`

Flags atuais em `Cmd::Analyze`:

| Flag | Função |
|---|---|
| `path` | Repo alvo; default `.`. |
| `--out` | Grava `nodes.jsonl` e `edges.jsonl`. |
| `--json` | Emite relatório JSON para CI/automação. |
| `--threads` | Controla threads do parse. |
| `--max-file-size` | Tamanho máximo de arquivo em bytes; default `1_500_000`. |
| `--embeddings` | Checkout atual/SP5: gera embeddings semânticos arctic-embed-xs 384D. |
| `--drop-embeddings` | Checkout atual/SP5: descarta vetores existentes. |
| `--embeddings-node-limit` | Checkout atual/SP5: cap de nós para geração de embeddings; default `50_000`; `0` desativa. |

Fluxo atual:

1. `cartoengram_ingest::analyze` constrói o grafo.
2. Opcionalmente grava JSONL se `--out` for passado.
3. Canonicaliza repo e prepara `.cartoengram/`.
4. Executa fase de embeddings antes do persist (checkout atual/SP5).
5. Persiste com `cartoengram_store::persist`.
6. Atualiza cortesia `.gitignore` se o arquivo já existir.
7. Emite texto ou JSON com estatísticas, RSS e persistência.

### GitNexus `analyze`

Flags vistas em `gitnexus/src/cli/index.ts`:

| Grupo | Flags GitNexus | Paridade Cartoengram |
|---|---|---|
| Reindex/repair | `--force`, `--repair-fts` | Ausente. |
| Embeddings | `--embeddings [limit]`, `--drop-embeddings`, `--embedding-threads`, `--embedding-batch-size`, `--embedding-sub-batch-size`, `--embedding-device`, `--embedding-base-url`, `--embedding-model`, `--embedding-auth-token`, `--embedding-dims` | Parcial. Cartoengram tem geração local fixa e cap; não tem provider/config externa. |
| Skills/context files | `--skills`, `--skip-agents-md`, `--skip-skills`, `--index-only`, `--no-stats` | Ausente. Spec v1 trata wiki/context files como não-objetivo. |
| PDG | `--pdg` | Ausente e explicitamente fora da v1. |
| Branch/multi-index | `--default-branch`, `--branch` | Ausente. |
| Root/name | `--skip-git`, `--name`, `--allow-duplicate-name` | Ausente. |
| Runtime/parser | `--verbose`, `--max-file-size <kb>`, `--worker-timeout`, `--workers`, `--wal-checkpoint-threshold` | Parcial. Cartoengram tem `--max-file-size` em bytes e `--threads`, mas não worker pool/WAL knobs. |

Conclusão: `analyze` é o comando com maior sobreposição operacional, mas GitNexus ainda é muito mais configurável. Cartoengram está mais enxuto por design.

## Paridade MCP tools

### Cartoengram MCP tools públicas

Registradas em `crates/mcp/src/server.rs`:

| Tool | Descrição local resumida |
|---|---|
| `impact` | Blast radius por BFS em `CodeRelation`, modo callgraph. |
| `detect_changes` | Mapeia git diff para símbolos indexados e callers diretos. |
| `list_repos` | Lista repos indexados, paginado. |
| `query` | Checkout atual/SP5: busca híbrida BM25 + semântica via RRF; fallback BM25-only. |
| `context` | Visão 360 de símbolo: incoming/outgoing refs categorizadas. |
| `trace` | Menor caminho entre dois símbolos sobre `CALLS` + `HAS_METHOD`. |
| `cypher` | Query Cypher crua read-only, retorno `{ markdown, row_count }`. |
| `route_map` | (SP7) Rotas HTTP com consumers (fetch literal) e processes; filtro por url/method; colapsa objeto único, mensagem em zero-match. |
| `tool_map` | (SP7) Tools MCP detectadas (decorator/heurística/`#[tool]` Rust) com handler e processes; mesmo contrato de filtro/colapso do `route_map`. |

Também existe prompt MCP `detect_impact`, mas isso não é tool pública.

### GitNexus MCP tools públicas

Registradas em `gitnexus/src/mcp/tools.ts`:

| Tool | Presente no Cartoengram MCP? | Paridade |
|---|---:|---|
| `list_repos` | Sim | Boa |
| `query` | Sim | Parcial |
| `cypher` | Sim | Parcial |
| `context` | Sim | Parcial |
| `detect_changes` | Sim | Parcial |
| `check` | Não | Ausente |
| `rename` | Não | Ausente / não-objetivo v1 |
| `impact` | Sim | Parcial |
| `explain` | Não | Ausente / PDG/taint fora da v1 |
| `pdg_query` | Não | Ausente / PDG fora da v1 |
| `route_map` | Sim (SP7) | Boa — sem middleware/response shapes (degradação documentada) |
| `tool_map` | Sim (SP7) | Boa — handler exato só no caminho decorator (heurística TS fica com fallback File) |
| `shape_check` | Não | Ausente |
| `api_impact` | Não | Ausente |
| `group_list` | Não | Ausente / groups fora da v1 |
| `group_sync` | Não | Ausente / groups fora da v1 |
| `trace` | Sim | Parcial |

Contagem:

- GitNexus MCP: 17 tools.
- Cartoengram MCP: 9 tools.
- Paridade nominal: **9/17 = 52,9%**.
- Paridade do núcleo O4 da spec 001: **7/7 = 100% nominal**.
- Comparação nominal validada em índice real (`gitnexus/` como corpus) na
  aceitação SP7 — ver [2026-07-12-sp7-aceitacao.md](../superpowers/specs/2026-07-12-sp7-aceitacao.md) §1.

O ponto relevante é que a spec 001 define o objetivo O4 como as 7 tools núcleo: `query`, `context`, `impact`, `cypher`, `trace`, `list_repos`, `detect_changes`. Esse objetivo foi aceito na SP4 em protocolo MCP real contra o índice do GitNexus.

## Paridade funcional das 7 tools compartilhadas

### `list_repos`

| Aspecto | Cartoengram | GitNexus | Veredito |
|---|---|---|---|
| Paginação | `limit`, `offset`, default 50, max 200 | `limit`, `offset`, default 50, max 200 | Alta |
| Dados | name/path/indexed/commit/stats | name/path/indexed/lastCommit/stats; inclui cenários de sibling/branch no GitNexus | Boa, mas GitNexus tem maturidade maior |
| Uso esperado | Descobrir repos e escolher `repo` | Idem | Alta |

### `query`

| Aspecto | Cartoengram | GitNexus | Veredito |
|---|---|---|---|
| Entrada | `search_query`, `kind`, `limit`, `include_content`, `repo`, `task_context`, `goal` | `search_query`, `task_context`, `goal`, `limit`, `max_symbols`, `include_content`, `repo`, `service`, `branch` | Parcial |
| Ranking | BM25 + semantic + RRF; fallback BM25-only | BM25 + semantic vector + RRF | Boa no mecanismo base; SP5 aceito com 9/10 queries no top-5 |
| Unidade de resultado | `symbols[]` + `processes[]` (SP6, MCP; CLI segue só símbolos) | `processes`, `process_symbols`, `definitions` | Parcial — shapes diferem, mas processos existem dos dois lados |
| Process grouping | Sim (SP6): top 5 por soma de scores RRF, com `matchedSymbols` | Sim | Boa |
| Context ranking | `task_context`/`goal` aceitos e ignorados com nota (re-ranking por contexto não implementado) | Ajuda ranking | Gap |
| Group mode | Não | `@groupName`, `@groupName/memberPath` | Gap |
| Service prefix | Não | Sim em group mode | Gap |
| Contrato atual | `sources`, `score`, `semanticDistance` | process-centric payload | Parcial |

Conclusão: `query` foi o foco de SP5 (ranking, aceito com 9/10) e ganhou o
agrupamento por processos no SP6 (`processes[]` aditivo — `symbols[]` intacto,
diferente do payload process-centric do GitNexus, divergência registrada). O wrapper
CLI `cartoengram query` ainda retorna só símbolos.

### `context`

| Aspecto | Cartoengram | GitNexus | Veredito |
|---|---|---|---|
| Resolução por nome/uid/file/kind | Sim | Sim | Boa |
| Incoming/outgoing refs | Sim, categorizadas | Sim, com mais categorias/participação | Parcial |
| Process participation | Sim (SP6): `processes[]` com `step` | Sim | Boa |
| Group mode/service | Não | Sim | Gap |
| Branch scope | Não | Sim | Gap |
| Content | `include_content` | `include_content` | Boa |

### `impact`

| Aspecto | Cartoengram | GitNexus | Veredito |
|---|---|---|---|
| Modo callgraph | Sim | Sim | Boa base |
| Direção upstream/downstream | Sim | Sim | Boa |
| Depth/limit/offset/summaryOnly | Sim | Sim, mais amplo | Parcial |
| relationTypes/minConfidence | Sim | Sim, com mais contexto | Boa base |
| affected_processes | Sim (SP6): com `atDepth` | Sim | Boa |
| affected_modules | Omitido | Sim | Gap |
| PDG mode | Não | Sim (`mode: pdg`) | Gap, fora da v1 |
| Line-anchor PDG | Não | Sim | Gap |
| crossDepth/group | Não | Sim | Gap |
| timeoutMs | Não | Sim | Gap |
| includeTests | Não no Cartoengram MCP atual | Sim | Gap |

### `trace`

| Aspecto | Cartoengram | GitNexus | Veredito |
|---|---|---|---|
| Shortest directed path | Sim | Sim | Boa base |
| Edges | `CALLS` + `HAS_METHOD` — **emitidos desde o hotfix de 2026-07-11** (1.715 HAS_METHOD no GitNexus; trace Classe→Método comprovado via protocolo real) | `CALLS` + class-member edges | Boa base |
| from/to uid/file hints | Sim | Sim | Boa |
| includeTests | Não | Sim | Gap |
| Cross-repo trace | Não | Sim experimental via `@groupName` | Gap |
| Destination trace | Não | Sim em group mode | Gap |
| PDG boundary dataflow | Não | Sim experimental | Gap |

### `cypher`

| Aspecto | Cartoengram | GitNexus | Veredito |
|---|---|---|---|
| Raw Cypher read-only | Sim | Sim | Boa |
| Parâmetros preparados | Não (`statement` apenas) | Sim (`params`) | Gap |
| Branch scope | Não | Sim | Gap |
| Schema | Baseline com `CodeRelation` única; Community/Process (SP6) e Route/Tool (SP7) POPULADOS; sem PDG | Schema completo com communities/processes/routes/tools e PDG quando indexado | Parcial-boa |
| Output | `{ markdown, row_count }` | `{ markdown, row_count }` | Alta |

### `detect_changes`

| Aspecto | Cartoengram | GitNexus | Veredito |
|---|---|---|---|
| Scopes | `unstaged`, `staged`, `all`, `compare` | `unstaged`, `staged`, `all`, `compare` | Boa |
| base_ref | Sim | Sim | Boa |
| Worktree support | Não explícito | Sim via `worktree`/auto-detect | Gap |
| Branch scope | Não | Sim | Gap |
| Mapeamento | Hunk → símbolos por overlap + callers diretos + `affected_processes` (SP6) | Hunk → símbolos + affected execution flows/processes | Boa |
| Staleness | Sim no payload | Sim | Boa |
| Risk | Baseado em callers diretos | Mais rico por flows/processes | Parcial |

## Tools GitNexus ausentes em Cartoengram

| Tool/Comando | Camada GitNexus | Status em Cartoengram | Observação |
|---|---|---|---|
| `check` | CLI + MCP | Ausente | Checagens estruturais, hoje ciclos de imports no GitNexus. Seria uma adição pequena se priorizada. |
| `rename` | MCP | Ausente | Rename assistido está listado como não-objetivo v1. |
| `explain` | MCP | Ausente | Depende de taint/PDG; fora da v1. |
| `pdg_query` | MCP | Ausente | Depende de PDG; fora da v1. |
| `route_map` | MCP | Presente (SP7) | Sem middleware/response shapes (degradação documentada na descrição da tool). |
| `tool_map` | MCP | Presente (SP7) | Handler exato só no caminho decorator; heurística TS usa fallback File. |
| `shape_check` | MCP | Ausente | API consumer/response shape drift, não previsto na v1. |
| `api_impact` | MCP | Ausente | Combina routes, shape_check e impact; depende de Route/consumer graph. |
| `group_list` | MCP | Ausente | Groups cross-repo fora da v1. |
| `group_sync` | MCP | Ausente | Contract registry fora da v1. |
| `setup` | CLI | Ausente | Integra editores/agentes, skills e hooks. |
| `uninstall` | CLI | Ausente | Remove integrações. |
| `index` | CLI | Ausente | Registrar índice existente sem reanálise. |
| `status` | CLI | Ausente | Parte da informação existe via MCP resource, mas não como CLI. |
| `doctor` | CLI | Ausente | Diagnóstico de runtime/embeddings. |
| `clean` | CLI | Ausente | Remover índice local. |
| `remove` | CLI | Ausente | Remover repo do registry por target. |
| `wiki` | CLI | Fora de escopo v1 | Spec 001 coloca wiki/context files como não-objetivo. |
| `augment` | CLI | Ausente | Hook support. |
| `publish` | CLI | Ausente | Integração externa understand-quickly. |
| `serve` | CLI | Fora de escopo v1 | Spec 001 recomenda não incluir HTTP na v1. |
| `eval-server` | CLI | Ausente | Servidor HTTP para avaliação. |
| `group` | CLI | Fora de escopo v1 | Groups/cross-repo são não-objetivo v1. |

## Paridade de group/cross-repo

GitNexus `group` tem subcomandos em `gitnexus/src/cli/group.ts`:

| Subcomando | Função | Cartoengram |
|---|---|---|
| `group create` | Cria grupo e template `group.yaml` | Ausente |
| `group add` | Adiciona repo ao grupo | Ausente |
| `group remove` | Remove repo do grupo | Ausente |
| `group list` | Lista grupos ou detalhes | Ausente |
| `group status` | Staleness de índices/contratos | Ausente |
| `group sync` | Gera Contract Registry e cross-links | Ausente |
| `group impact` | Impacto cross-repo | Ausente |
| `group query` | Busca flows em todos os repos do grupo | Ausente |
| `group contracts` | Inspeciona contratos/cross-links | Ausente |

Esse gap é esperado: a spec 001 declara grupos cross-repo como não-objetivo da v1.

## Paridade MCP resources

### Cartoengram resources

`crates/mcp/src/resources.rs` suporta:

| Resource | Status | Conteúdo |
|---|---|---|
| `cartoengram://repos` | Presente | Registry com name/path/indexed/commit/stats. |
| `cartoengram://setup` | Presente | Markdown estilo AGENTS.md com tools/resources por repo. |
| `cartoengram://repo/{name}/context` | Presente | Stats (com counts de clusters/processes desde o SP6), staleness, tools/resources disponíveis, instrução de reindex. |
| `cartoengram://repo/{name}/schema` | Presente | Schema do grafo, tipos de relacionamento emitidos hoje, exemplos Cypher. |
| `cartoengram://repo/{name}/clusters` | Presente (SP6) | Top 20 áreas funcionais por symbolCount, cohesion %. |
| `cartoengram://repo/{name}/processes` | Presente (SP6) | Top 20 fluxos por stepCount. |
| `cartoengram://repo/{name}/cluster/{clusterName}` | Presente (SP6) | Detail com membros; lookup por heuristicLabel case-insensitive ou id. |
| `cartoengram://repo/{name}/process/{processName}` | Presente (SP6) | Detail com trace passo a passo. |

### GitNexus resources

`gitnexus/src/mcp/resources.ts` inclui:

| Resource | Existe no Cartoengram? | Observação |
|---|---:|---|
| `gitnexus://repos` | Sim, como `cartoengram://repos` | Paridade conceitual. |
| `gitnexus://setup` | Sim, como `cartoengram://setup` | Paridade conceitual, conteúdo menor. |
| `gitnexus://repo/{name}/context` | Sim | Paridade parcial. |
| `gitnexus://repo/{name}/clusters` | Sim (SP6) | Mesmo formato YAML (modules/name/symbols/cohesion %). |
| `gitnexus://repo/{name}/processes` | Sim (SP6) | Mesmo formato YAML (name/type/steps). |
| `gitnexus://repo/{name}/schema` | Sim | Paridade parcial; Community/Process documentados como populados; sem PDG/route/tool preenchidos. |
| `gitnexus://repo/{name}/cluster/{clusterName}` | Sim (SP6) | Mesmo formato (module/symbols/cohesion/members). |
| `gitnexus://repo/{name}/process/{processName}` | Sim (SP6) | Mesmo formato (name/type/step_count/trace). |
| `gitnexus://group/{name}/contracts` | Não | Groups fora da v1. |
| `gitnexus://group/{name}/status` | Não | Groups fora da v1. |

Contagem conceitual:

- GitNexus resources/templates principais: 10.
- Cartoengram resources/templates principais: 8.
- Paridade nominal aproximada: **8/10 = 80%** (faltam só os 2 de groups, fora da v1).

## Paridade de schema e modelo de dados

### O que Cartoengram já espelha

`crates/store/src/schema.rs` mantém um baseline parecido com GitNexus:

- Tabelas de nó por label: `File`, `Folder`, `Function`, `Class`, `Interface`, `Method`, `Constructor`, `CodeElement`, `Struct`, `Enum`, `Macro`, `Typedef`, `Union`, `Namespace`, `Trait`, `Impl`, `TypeAlias`, `Const`, `Static`, `Variable`, `Property`, `Record`, `Delegate`, `Annotation`, `Template`, `Module`, `Community`, `Process`, `Route`, `Tool`, `Section`, `CodeEmbedding`.
- Relacionamentos em uma tabela única `CodeRelation`.
- Colunas de símbolo com `id`, `name`, `filePath`, `startLine`, `endLine`, `content`, `description` e extras específicos.
- `CodeEmbedding` já aceito em SP5/M4, com `FLOAT[384]`.

### O que existe no DDL mas não tem comportamento de produto completo

| Elemento | Status |
|---|---|
| `Community` | **Populada desde o SP6** (Leiden fiel; MEMBER_OF conf 1.0 reason `leiden-algorithm`). |
| `Process` | **Populada desde o SP6** (STEP_IN_PROCESS com `step` real, reason `trace-detection`). |
| `Route` | **Populada desde o SP7** (filesystem Next.js/Expo + decorators TS/Python + Django; HANDLES_ROUTE conf 1.0, FETCHES conf 0.9, ENTRY_POINT_OF conf 0.85). |
| `Tool` | **Populada desde o SP7** (decorators TS/Python + heurística TS-regex + `#[tool]` Rust; HANDLES_TOOL conf 1.0). |
| `Section` | Tabela criada, markdown docs não parseados. |
| `HAS_METHOD` / `HAS_PROPERTY` | **Emitidos desde o hotfix de resolução de 2026-07-11** (span-containment + impl_blocks; 1.636/385 no GitNexus atual). |
| PDG/BasicBlock/CFG/CDG/REACHING_DEF | Ausente; fora da v1. |
| Taint (`TAINTED`, `TAINT_PATH`, `SANITIZES`) | Ausente; fora da v1. |

## Diferenças de posicionamento

### GitNexus

GitNexus é produto completo com:

- CLI operacional rica.
- Setup/uninstall para agentes e editores.
- MCP stdio e HTTP.
- Web UI/local server.
- Indexação com injeção de contexto em arquivos do repo.
- Busca agrupada por processos.
- Communities/clusters/processes.
- Routes/tools básicos.
- API impact (`shape_check`/`api_impact`).
- PDG/taint.
- Groups/cross-repo/Contract Registry.
- Wiki, publish, augment e eval server.

### Cartoengram

Cartoengram é sucessor independente em Rust com foco v1 em:

- Indexação com memória modesta.
- Estabilidade e velocidade.
- Persistência LadybugDB por atomic swap.
- Registry `.cartoengram`.
- MCP núcleo para agentes.
- Busca híbrida SP5 como critério M4.
- Communities/processes/routes/tools básicos em M5.

Por design, Cartoengram não tenta portar imediatamente:

- Re-exec/heap tuning do Node.
- Worker pool obrigatório.
- Store intermediário de parsed files.
- Lock probes via `lsof`.
- PDG/taint.
- Groups.
- Wiki/context-file generation.
- Web UI/HTTP v1.
- Rename assistido.

## Status por milestone

| Milestone | Entrega esperada | Evidência atual | Paridade com GitNexus |
|---|---|---|---|
| M0 | Workspace + grafo compacto + scan/parse + CLI `analyze` | Implementado em SP1, evoluído por SP2-SP5 | Base própria, não CLI parity. |
| M1 | Store LadybugDB + atomic swap + registry + `list` | Implementado em SP2 | Paridade conceitual com persistência consultável. |
| M2 | Resolução imports/scope/herança/CALLS cross-file | Implementado em SP3 + hotfixes | Parcial contra oráculo; SP4 registrou lacunas como re-export nomeado. |
| M3 | MCP server com 7 tools núcleo + staleness | SP4 aceito 5/5; 7/7 tools por protocolo real | Alta para núcleo O4. |
| M4 | Busca híbrida + embeddings + RRF | SP5 aceito 5/5; critério M4 aprovado com 9/10 no top-5 | Boa no mecanismo base. |
| M5 | Communities/processes/routes/tools básicos | SP6 aceito 7/7 (communities + processes + cascata MCP) e SP7 aceito 5/5 (routes/tools + 4 arestas + `route_map`/`tool_map`) — [2026-07-12-sp7-aceitacao.md](../superpowers/specs/2026-07-12-sp7-aceitacao.md). | Boa: as 4 camadas do milestone populadas. |

## Priorização sugerida para paridade

### Se o objetivo é paridade prática para agentes

1. Preservar SP5 como baseline de regressão e manter o comparativo de ranking 9/10 como evidência de M4.
2. Adicionar wrappers CLI para as tools MCP existentes:
   - `cartoengram context`
   - `cartoengram impact`
   - `cartoengram trace`
   - `cartoengram cypher`
   - `cartoengram detect-changes` / `detect_changes`
3. Adicionar `cartoengram status` como leitura de staleness/metadata.
4. Adicionar `cartoengram clean` e `cartoengram remove` para ergonomia de registry.
5. Adicionar `cartoengram doctor` para diagnóstico de lbug/embeddings/model cache.

### Se o objetivo é paridade CLI com GitNexus

Depois dos wrappers acima, priorizar:

1. `index` para registrar `.cartoengram/` existente.
2. `mcp --http` com auth token se houver necessidade real de clientes remotos.
3. `setup`/`uninstall` para Codex/Claude/Cursor/OpenCode, usando `cartoengram mcp`.
4. `check` para ciclos de imports, pois é pequeno e útil para CI.
5. `serve` somente se a v1 mudar de decisão sobre HTTP/Web UI.

### Se o objetivo é paridade semântica de produto

M5 completo no núcleo (1-5 feitos no SP6/SP7):

1. ~~Emitir `Community`~~ — SP6.
2. ~~Emitir `Process`~~ — SP6.
3. ~~`query` agrupar por processo~~ — SP6 (`processes[]` aditivo).
4. ~~Emitir `Route` e `Tool`~~ — SP7.
5. ~~`route_map`, `tool_map`~~ — SP7. `api_impact`/`shape_check` seguem fora
   (dependem de PDG/taint, fora da v1 — ver §Itens fora da v1).

### Itens que devem permanecer fora da v1 salvo mudança explícita de escopo

- PDG/taint (`explain`, `pdg_query`, `analyze --pdg`).
- Groups/cross-repo/Contract Registry.
- Wiki generation.
- Publish/understand-quickly.
- Rename assistido.

## Matriz completa CLI

| Categoria | GitNexus | Cartoengram atual | Gap |
|---|---|---|---|
| Instalação/integração | `setup`, `uninstall` | Nenhum | Grande |
| Indexação | `analyze`, `index` | `analyze` | Médio |
| Servidores | `serve`, `mcp`, `eval-server` | `mcp` stdio | Grande |
| Registry/status | `list`, `status`, `doctor` | `list` | Médio |
| Limpeza | `clean`, `remove` | Nenhum | Grande |
| IA/docs | `wiki`, `augment`, `publish` | Nenhum | Grande, mas fora da v1 |
| Tool wrappers | `query`, `context`, `impact`, `trace`, `cypher`, `detect-changes`, `check` | `query` | Grande na CLI; parcial via MCP |
| Groups | `group ...` | Nenhum | Grande, fora da v1 |

## Matriz completa MCP

| Categoria | GitNexus MCP | Cartoengram MCP | Gap |
|---|---|---|---|
| Registry | `list_repos` | `list_repos` | Pequeno |
| Busca | `query` | `query` | Pequeno-médio: processos presentes (SP6); group mode/branch pendentes |
| Estrutural | `cypher`, `context`, `impact`, `trace` | `cypher`, `context`, `impact`, `trace` | Funcionalidade parcial (participação/affected_processes presentes desde o SP6) |
| Diff | `detect_changes` | `detect_changes` | Affected processes OK (SP6); worktree/branch pendentes |
| Checks | `check` | Nenhum | Ausente |
| Mutação assistida | `rename` | Nenhum | Ausente |
| PDG/taint | `explain`, `pdg_query` | Nenhum | Fora da v1 |
| Routes/tools | `route_map`, `tool_map` | `route_map`, `tool_map` (SP7) | Pequeno: sem middleware/response shapes |
| API impact | `shape_check`, `api_impact` | Nenhum | Fora da v1 (depende de PDG/taint) |
| Groups | `group_list`, `group_sync` | Nenhum | Fora da v1 |

## Riscos de interpretar a paridade errado

1. **Contar MCP como CLI.** `context`, `impact`, `trace`, `cypher` e `detect_changes` existem em Cartoengram via MCP, mas não como comandos CLI.
2. **Contar nomes como paridade funcional.** As 7 tools núcleo existem, mas GitNexus tem payloads mais ricos, especialmente processos, branch scope, group mode e PDG.
3. **Subir de 7/7 tools para paridade funcional completa.** SP5 fechou o ranking híbrido e SP6 os processos, mas ainda faltam group mode, branch scope e PDG nos payloads do GitNexus.
4. **Ignorar o posicionamento de produto.** A spec declara sucessor independente, então divergências podem ser corretas se registradas.
5. **Assumir que tabelas vazias equivalem a feature.** `Community`/`Process` (SP6) e `Route`/`Tool` (SP7) deixaram esta lista; só `Section` (markdown) segue vazia hoje.
6. **Confundir paridade de superfície com cobertura do grafo.** Duas tools com o mesmo nome e o mesmo shape de payload podem divergir na cobertura do grafo subjacente. Caso concreto: o `impact` do Cartoengram tem contrato equivalente, mas o re-export NOMEADO não resolvido (aceitação SP4) faz símbolos como `checkStaleness` aparecerem com zero callers — um falso-negativo silencioso que nenhuma matriz de superfície captura. Essa dimensão de profundidade está rastreada em [pontos-abertos-pos-sp5.md](pontos-abertos-pos-sp5.md) §1, documento complementar a este relatório.

## Resumo final

Cartoengram hoje está bem posicionado para o objetivo v1 de ser um indexador Rust, consultável por MCP, com o núcleo de agente funcionando. A paridade com GitNexus é forte no **nome das 7 tools núcleo**, parcial no **comportamento dessas tools**, e baixa na **CLI/produto completo**.

A leitura mais precisa é:

- **Não é drop-in replacement do GitNexus.**
- **É um sucessor independente com paridade intencional por milestones.**
- **SP5/M4 foi atingido:** busca híbrida qualitativamente comparável ao GitNexus, com critério aceito em 9/10 queries.
- **SP6 (núcleo do M5, parte 1) foi atingido:** communities com equivalência EXATA ao vendored no grafo real, processes com cap dinâmico fiel, cascata completa no MCP (tools + 8/10 resources + generate_map).
- **SP7 (núcleo do M5, parte 2) foi atingido:** Route/Tool populados (filesystem + decorators + Django + Tools TS/Python/Rust), 4 arestas novas de superfície, `route_map`/`tool_map` validados em protocolo MCP real e em índice real do GitNexus — ver [aceitação SP7](../superpowers/specs/2026-07-12-sp7-aceitacao.md).
- **O maior gap funcional restante:** a densidade de resolução de CALLS (que limita o tamanho dos clusters — ver aceitação SP6 §4) e os débitos de superfície registrados em [pontos-abertos-pos-sp5.md](pontos-abertos-pos-sp5.md) §3 (middleware, response shapes, fetch wrappers/templates).
- **O maior gap ergonômico é CLI wrappers:** comandos diretos para as tools MCP já existentes.
- **A dimensão de profundidade** (cobertura de resolução do grafo — risco nº 6) está rastreada em [pontos-abertos-pos-sp5.md](pontos-abertos-pos-sp5.md).
