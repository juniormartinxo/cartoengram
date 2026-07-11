# Relatorio de paridade com GitNexus

**Data:** 2026-07-11  
**Escopo:** comparacao entre o checkout atual de `cartoengram` e o GitNexus local em `/home/junior/apps/community/GitNexus`.  
**Resultado curto:** Cartoengram tem paridade nominal forte no nucleo MCP v1, mas ainda nao tem paridade de CLI/produto com GitNexus.

## Fontes verificadas

### Cartoengram

- CLI: `crates/cli/src/main.rs`
- Binario CLI: `crates/cli/Cargo.toml` (`[[bin]] name = "cartoengram"`)
- MCP tools: `crates/mcp/src/server.rs`, `crates/mcp/src/tools/*.rs`
- MCP resources: `crates/mcp/src/resources.rs`
- Schema: `crates/store/src/schema.rs`
- Roadmap macro: `docs/specs/001-spec-v1.md`
- SP4 MCP: `docs/superpowers/specs/2026-07-10-sp4-aceitacao.md`
- SP5 busca hibrida: `docs/superpowers/specs/2026-07-10-sp5-busca-hibrida-design.md`
- SP5 aceitacao: `docs/superpowers/specs/2026-07-11-sp5-aceitacao.md`

### GitNexus

- Help fornecido pelo usuario: `gitnexus --help`
- CLI real: `/home/junior/apps/community/GitNexus/gitnexus/src/cli/index.ts`
- Subcomandos de grupo: `/home/junior/apps/community/GitNexus/gitnexus/src/cli/group.ts`
- MCP tools: `/home/junior/apps/community/GitNexus/gitnexus/src/mcp/tools.ts`
- MCP resources: `/home/junior/apps/community/GitNexus/gitnexus/src/mcp/resources.ts`

### Estado verificado nesta revisao

O checkout local lido nesta revisao ja reflete o fechamento de SP5/M4:

- `docs/superpowers/specs/2026-07-11-sp5-aceitacao.md` registra **PASS (5/5 criterios)**.
- O criterio M4 foi aceito com **9/10 queries anotadas** trazendo o alvo no top-5.
- `crates/cli/src/main.rs` mantem a CLI publica minima com `analyze`, `query`, `list`, `mcp`.
- `crates/mcp/src/tools/query.rs` ja implementa ranking hibrido **BM25 + semantic + RRF**, com fallback BM25-only quando o indice nao tem vetores.

Por isso este relatorio passa a separar:

- **M3/SP4 aceito:** nucleo MCP v1 aceito.
- **M4/SP5 aceito:** busca hibrida aceita, ainda com retorno centrado em `symbols[]`.
- **Gap principal remanescente:** M5 e a superficie CLI/produto fora do nucleo v1.

## Veredito executivo

Cartoengram **nao e um substituto drop-in do GitNexus hoje**. Isso esta alinhado com a spec 001: Cartoengram se declara um "sucessor independente", nao um clone 1:1. O GitNexus serve como oraculo de validacao durante o porte, mas o produto pode divergir quando houver justificativa registrada.

A paridade se divide em tres camadas:

| Camada | Paridade nominal | Leitura correta |
|---|---:|---|
| CLI top-level | 4/23 comandos GitNexus, excluindo `help` | Baixa. Cartoengram tem CLI minima: `analyze`, `query`, `list`, `mcp`. |
| CLI direta de tools | 1/7 wrappers GitNexus | Baixa. So `query` existe como comando direto; `context`, `impact`, `trace`, `cypher`, `detect-changes`, `check` nao existem como CLI. |
| MCP tools publicas | 7/17 tools GitNexus | Media nominal, boa para o nucleo v1. As 7 tools-alvo O4 existem. |
| MCP nucleo v1 | 7/7 | Alta nominal. O objetivo O4 da spec esta coberto por nomes. |
| Query hibrida | Boa no escopo M4 | BM25 + semantic + RRF aceito; ainda retorna simbolos, nao processos. |
| Produto GitNexus completo | Parcial baixo | Faltam setup/uninstall, HTTP server, web UI bridge, status/doctor/clean/remove, wiki, augment, publish, groups, PDG/taint, API impact, route/tool maps, rename. |

## Paridade CLI top-level

### Cartoengram CLI atual

O enum `Cmd` em `crates/cli/src/main.rs` tem 4 comandos explicitos:

| Comando | Status | Fonte | Observacao |
|---|---|---|---|
| `analyze` | Presente | `Cmd::Analyze` | Indexa repo, persiste `.cartoengram/`, reporta stats; no checkout atual tambem preserva/gera embeddings SP5. |
| `query` | Presente no checkout atual | `Cmd::Query` | Busca hibrida BM25 + semantica quando ha vetores; retorna simbolos. |
| `list` | Presente | `Cmd::List` | Lista o registry global de repos indexados. |
| `mcp` | Presente | `Cmd::Mcp` | Inicia servidor MCP stdio. Sem `--http`. |

`help` e `--version` sao fornecidos pelo `clap`, mas nao aparecem como subcomandos de produto.

### GitNexus CLI top-level

Pelo help fornecido e por `gitnexus/src/cli/index.ts`, GitNexus expoe estes comandos top-level:

| Comando GitNexus | Existe no Cartoengram CLI? | Paridade | Observacoes |
|---|---:|---|---|
| `setup` | Nao | Ausente | GitNexus configura MCP, skills e hooks para editores/agentes. Cartoengram so expoe `cartoengram://setup` como resource MCP; nao altera configuracoes locais. |
| `uninstall` | Nao | Ausente | Remove entradas MCP, skills e hooks. Nao ha equivalente. |
| `analyze` | Sim | Parcial | Cartoengram cobre indexacao e persistencia; GitNexus tem muito mais flags operacionais, PDG, skills, branch slots, workers, provider de embeddings, AGENTS/CLAUDE injection. |
| `index` | Nao | Ausente | GitNexus registra uma `.gitnexus/` existente sem reanalise. Nao ha comando para registrar `.cartoengram/` existente. |
| `serve` | Nao | Fora de escopo v1 | GitNexus sobe HTTP para Web UI. Spec 001 recomenda nao incluir HTTP na v1. |
| `mcp` | Sim | Parcial | Cartoengram suporta stdio. GitNexus tambem suporta `--http`, `--host`, `--port`, `--auth-token`. |
| `list` | Sim | Boa | Ambos listam repos indexados. Detalhes de formato diferem. |
| `status` | Nao | Ausente | Staleness existe em resource MCP/context, mas nao como CLI. |
| `doctor` | Nao | Ausente | GitNexus reporta capacidades de runtime e configuracao de embeddings. |
| `clean` | Nao | Ausente | Nao ha limpeza local de `.cartoengram/` por CLI. |
| `remove` | Nao | Ausente | Nao ha remocao por alias/nome/path a partir do registry. |
| `wiki` | Nao | Fora de escopo v1 | Spec 001 lista wiki/context files como nao-objetivo da v1. |
| `augment` | Nao | Ausente | Usado por hooks GitNexus para enriquecer buscas. Nao ha hooks equivalentes. |
| `publish` | Nao | Ausente | Integracao com understand-quickly nao existe. |
| `query` | Sim | Parcial | Cartoengram busca simbolos; GitNexus busca execution flows/processos. |
| `context` | Nao como CLI | Parcial via MCP | Tool existe no MCP, mas falta wrapper CLI. |
| `impact` | Nao como CLI | Parcial via MCP | Tool existe no MCP, mas falta wrapper CLI; funcionalidade e menor. |
| `trace` | Nao como CLI | Parcial via MCP | Tool existe no MCP, mas falta wrapper CLI. |
| `cypher` | Nao como CLI | Parcial via MCP | Tool existe no MCP, mas falta wrapper CLI. |
| `detect-changes` / `detect_changes` | Nao como CLI | Parcial via MCP | Tool existe no MCP, mas falta wrapper CLI. |
| `check` | Nao | Ausente | Nem CLI nem MCP publico hoje. |
| `eval-server` | Nao | Ausente | GitNexus expoe servidor HTTP leve para chamadas rapidas em avaliacao. |
| `group` | Nao | Fora de escopo v1 | Groups/cross-repo sao nao-objetivo v1. |
| `help` | Automatico | N/A | Ambos tem help automatico, mas nao conta como funcionalidade de produto. |

### Contagem CLI

Excluindo `help`:

- GitNexus top-level: 23 comandos.
- Cartoengram top-level: 4 comandos.
- Paridade nominal: **4/23 = 17,4%**.

Se contar apenas os wrappers diretos de tools:

- GitNexus wrappers: `query`, `context`, `impact`, `trace`, `cypher`, `detect-changes`, `check`.
- Cartoengram wrappers: `query`.
- Paridade nominal nessa subcategoria: **1/7 = 14,3%**.

Observacao importante: `context`, `impact`, `trace`, `cypher` e `detect_changes` existem como tools MCP em Cartoengram; o gap aqui e de **superficie CLI**, nao necessariamente de capacidade minima.

## Detalhamento de `analyze`

### Cartoengram `analyze`

Flags atuais em `Cmd::Analyze`:

| Flag | Funcao |
|---|---|
| `path` | Repo alvo; default `.`. |
| `--out` | Grava `nodes.jsonl` e `edges.jsonl`. |
| `--json` | Emite relatorio JSON para CI/automacao. |
| `--threads` | Controla threads do parse. |
| `--max-file-size` | Tamanho maximo de arquivo em bytes; default `1_500_000`. |
| `--embeddings` | Checkout atual/SP5: gera embeddings semanticos arctic-embed-xs 384D. |
| `--drop-embeddings` | Checkout atual/SP5: descarta vetores existentes. |
| `--embeddings-node-limit` | Checkout atual/SP5: cap de nos para geracao de embeddings; default `50_000`; `0` desativa. |

Fluxo atual:

1. `cartoengram_ingest::analyze` constroi o grafo.
2. Opcionalmente grava JSONL se `--out` for passado.
3. Canonicaliza repo e prepara `.cartoengram/`.
4. Executa fase de embeddings antes do persist (checkout atual/SP5).
5. Persiste com `cartoengram_store::persist`.
6. Atualiza cortesia `.gitignore` se o arquivo ja existir.
7. Emite texto ou JSON com estatisticas, RSS e persistencia.

### GitNexus `analyze`

Flags vistas em `gitnexus/src/cli/index.ts`:

| Grupo | Flags GitNexus | Paridade Cartoengram |
|---|---|---|
| Reindex/repair | `--force`, `--repair-fts` | Ausente. |
| Embeddings | `--embeddings [limit]`, `--drop-embeddings`, `--embedding-threads`, `--embedding-batch-size`, `--embedding-sub-batch-size`, `--embedding-device`, `--embedding-base-url`, `--embedding-model`, `--embedding-auth-token`, `--embedding-dims` | Parcial. Cartoengram tem geracao local fixa e cap; nao tem provider/config externa. |
| Skills/context files | `--skills`, `--skip-agents-md`, `--skip-skills`, `--index-only`, `--no-stats` | Ausente. Spec v1 trata wiki/context files como nao-objetivo. |
| PDG | `--pdg` | Ausente e explicitamente fora da v1. |
| Branch/multi-index | `--default-branch`, `--branch` | Ausente. |
| Root/name | `--skip-git`, `--name`, `--allow-duplicate-name` | Ausente. |
| Runtime/parser | `--verbose`, `--max-file-size <kb>`, `--worker-timeout`, `--workers`, `--wal-checkpoint-threshold` | Parcial. Cartoengram tem `--max-file-size` em bytes e `--threads`, mas nao worker pool/WAL knobs. |

Conclusao: `analyze` e o comando com maior sobreposicao operacional, mas GitNexus ainda e muito mais configuravel. Cartoengram esta mais enxuto por design.

## Paridade MCP tools

### Cartoengram MCP tools publicas

Registradas em `crates/mcp/src/server.rs`:

| Tool | Descricao local resumida |
|---|---|
| `impact` | Blast radius por BFS em `CodeRelation`, modo callgraph. |
| `detect_changes` | Mapeia git diff para simbolos indexados e callers diretos. |
| `list_repos` | Lista repos indexados, paginado. |
| `query` | Checkout atual/SP5: busca hibrida BM25 + semantica via RRF; fallback BM25-only. |
| `context` | Visao 360 de simbolo: incoming/outgoing refs categorizadas. |
| `trace` | Menor caminho entre dois simbolos sobre `CALLS` + `HAS_METHOD`. |
| `cypher` | Query Cypher crua read-only, retorno `{ markdown, row_count }`. |

Tambem existe prompt MCP `detect_impact`, mas isso nao e tool publica.

### GitNexus MCP tools publicas

Registradas em `gitnexus/src/mcp/tools.ts`:

| Tool | Presente no Cartoengram MCP? | Paridade |
|---|---:|---|
| `list_repos` | Sim | Boa |
| `query` | Sim | Parcial |
| `cypher` | Sim | Parcial |
| `context` | Sim | Parcial |
| `detect_changes` | Sim | Parcial |
| `check` | Nao | Ausente |
| `rename` | Nao | Ausente / nao-objetivo v1 |
| `impact` | Sim | Parcial |
| `explain` | Nao | Ausente / PDG/taint fora da v1 |
| `pdg_query` | Nao | Ausente / PDG fora da v1 |
| `route_map` | Nao | Ausente / routes basicos ficam para M5 |
| `tool_map` | Nao | Ausente / tools basicos ficam para M5 |
| `shape_check` | Nao | Ausente |
| `api_impact` | Nao | Ausente |
| `group_list` | Nao | Ausente / groups fora da v1 |
| `group_sync` | Nao | Ausente / groups fora da v1 |
| `trace` | Sim | Parcial |

Contagem:

- GitNexus MCP: 17 tools.
- Cartoengram MCP: 7 tools.
- Paridade nominal: **7/17 = 41,2%**.
- Paridade do nucleo O4 da spec 001: **7/7 = 100% nominal**.

O ponto relevante e que a spec 001 define o objetivo O4 como as 7 tools nucleo: `query`, `context`, `impact`, `cypher`, `trace`, `list_repos`, `detect_changes`. Esse objetivo foi aceito na SP4 em protocolo MCP real contra o indice do GitNexus.

## Paridade funcional das 7 tools compartilhadas

### `list_repos`

| Aspecto | Cartoengram | GitNexus | Veredito |
|---|---|---|---|
| Paginacao | `limit`, `offset`, default 50, max 200 | `limit`, `offset`, default 50, max 200 | Alta |
| Dados | name/path/indexed/commit/stats | name/path/indexed/lastCommit/stats; inclui cenarios de sibling/branch no GitNexus | Boa, mas GitNexus tem maturidade maior |
| Uso esperado | Descobrir repos e escolher `repo` | Idem | Alta |

### `query`

| Aspecto | Cartoengram | GitNexus | Veredito |
|---|---|---|---|
| Entrada | `search_query`, `kind`, `limit`, `include_content`, `repo`, `task_context`, `goal` | `search_query`, `task_context`, `goal`, `limit`, `max_symbols`, `include_content`, `repo`, `service`, `branch` | Parcial |
| Ranking | BM25 + semantic + RRF; fallback BM25-only | BM25 + semantic vector + RRF | Boa no mecanismo base; SP5 aceito com 9/10 queries no top-5 |
| Unidade de resultado | `symbols[]` | `processes`, `process_symbols`, `definitions` | Divergente por design temporario |
| Process grouping | Nao; M5 | Sim | Gap grande |
| Context ranking | `task_context`/`goal` aceitos e ignorados com nota ate M5 | Ajuda ranking | Gap |
| Group mode | Nao | `@groupName`, `@groupName/memberPath` | Gap |
| Service prefix | Nao | Sim em group mode | Gap |
| Contrato atual | `sources`, `score`, `semanticDistance` | process-centric payload | Parcial |

Conclusao: `query` e o foco de SP5. A paridade qualitativa esperada nao e identica por shape de payload: o plano declara merge por `uid` e retorno de simbolos como degrau intermediario, enquanto GitNexus retorna execution flows/processos. O criterio SP5 e ranking qualitativo contra GitNexus: alvo no top-5 em >=7/10 queries anotadas.

### `context`

| Aspecto | Cartoengram | GitNexus | Veredito |
|---|---|---|---|
| Resolucao por nome/uid/file/kind | Sim | Sim | Boa |
| Incoming/outgoing refs | Sim, categorizadas | Sim, com mais categorias/participacao | Parcial |
| Process participation | Omitida ate M5 | Sim | Gap |
| Group mode/service | Nao | Sim | Gap |
| Branch scope | Nao | Sim | Gap |
| Content | `include_content` | `include_content` | Boa |

### `impact`

| Aspecto | Cartoengram | GitNexus | Veredito |
|---|---|---|---|
| Modo callgraph | Sim | Sim | Boa base |
| Direcao upstream/downstream | Sim | Sim | Boa |
| Depth/limit/offset/summaryOnly | Sim | Sim, mais amplo | Parcial |
| relationTypes/minConfidence | Sim | Sim, com mais contexto | Boa base |
| affected_processes/affected_modules | Omitidos ate M5 | Sim | Gap |
| PDG mode | Nao | Sim (`mode: pdg`) | Gap, fora da v1 |
| Line-anchor PDG | Nao | Sim | Gap |
| crossDepth/group | Nao | Sim | Gap |
| timeoutMs | Nao | Sim | Gap |
| includeTests | Nao no Cartoengram MCP atual | Sim | Gap |

### `trace`

| Aspecto | Cartoengram | GitNexus | Veredito |
|---|---|---|---|
| Shortest directed path | Sim | Sim | Boa base |
| Edges | `CALLS` + `HAS_METHOD` | `CALLS` + class-member edges | Boa base |
| from/to uid/file hints | Sim | Sim | Boa |
| includeTests | Nao | Sim | Gap |
| Cross-repo trace | Nao | Sim experimental via `@groupName` | Gap |
| Destination trace | Nao | Sim em group mode | Gap |
| PDG boundary dataflow | Nao | Sim experimental | Gap |

### `cypher`

| Aspecto | Cartoengram | GitNexus | Veredito |
|---|---|---|---|
| Raw Cypher read-only | Sim | Sim | Boa |
| Parametros preparados | Nao (`statement` apenas) | Sim (`params`) | Gap |
| Branch scope | Nao | Sim | Gap |
| Schema | Baseline com `CodeRelation` unica; Community/Process/Route/Tool vazias ate M5; sem PDG | Schema completo com communities/processes/routes/tools e PDG quando indexado | Parcial |
| Output | `{ markdown, row_count }` | `{ markdown, row_count }` | Alta |

### `detect_changes`

| Aspecto | Cartoengram | GitNexus | Veredito |
|---|---|---|---|
| Scopes | `unstaged`, `staged`, `all`, `compare` | `unstaged`, `staged`, `all`, `compare` | Boa |
| base_ref | Sim | Sim | Boa |
| Worktree support | Nao explicito | Sim via `worktree`/auto-detect | Gap |
| Branch scope | Nao | Sim | Gap |
| Mapeamento | Hunk -> simbolos por overlap + callers diretos | Hunk -> simbolos + affected execution flows/processes | Parcial |
| Staleness | Sim no payload | Sim | Boa |
| Risk | Baseado em callers diretos | Mais rico por flows/processes | Parcial |

## Tools GitNexus ausentes em Cartoengram

| Tool/Comando | Camada GitNexus | Status em Cartoengram | Observacao |
|---|---|---|---|
| `check` | CLI + MCP | Ausente | Checagens estruturais, hoje ciclos de imports no GitNexus. Seria uma adicao pequena se priorizada. |
| `rename` | MCP | Ausente | Rename assistido esta listado como nao-objetivo v1. |
| `explain` | MCP | Ausente | Depende de taint/PDG; fora da v1. |
| `pdg_query` | MCP | Ausente | Depende de PDG; fora da v1. |
| `route_map` | MCP | Ausente | Routes basicos chegam em M5, mas nao necessariamente com mesma tool. |
| `tool_map` | MCP | Ausente | Tool detection basico chega em M5. |
| `shape_check` | MCP | Ausente | API consumer/response shape drift, nao previsto na v1. |
| `api_impact` | MCP | Ausente | Combina routes, shape_check e impact; depende de Route/consumer graph. |
| `group_list` | MCP | Ausente | Groups cross-repo fora da v1. |
| `group_sync` | MCP | Ausente | Contract registry fora da v1. |
| `setup` | CLI | Ausente | Integra editores/agentes, skills e hooks. |
| `uninstall` | CLI | Ausente | Remove integracoes. |
| `index` | CLI | Ausente | Registrar indice existente sem reanalise. |
| `status` | CLI | Ausente | Parte da informacao existe via MCP resource, mas nao como CLI. |
| `doctor` | CLI | Ausente | Diagnostico de runtime/embeddings. |
| `clean` | CLI | Ausente | Remover indice local. |
| `remove` | CLI | Ausente | Remover repo do registry por target. |
| `wiki` | CLI | Fora de escopo v1 | Spec 001 coloca wiki/context files como nao-objetivo. |
| `augment` | CLI | Ausente | Hook support. |
| `publish` | CLI | Ausente | Integracao externa understand-quickly. |
| `serve` | CLI | Fora de escopo v1 | Spec 001 recomenda nao incluir HTTP na v1. |
| `eval-server` | CLI | Ausente | Servidor HTTP para avaliacao. |
| `group` | CLI | Fora de escopo v1 | Groups/cross-repo sao nao-objetivo v1. |

## Paridade de group/cross-repo

GitNexus `group` tem subcomandos em `gitnexus/src/cli/group.ts`:

| Subcomando | Funcao | Cartoengram |
|---|---|---|
| `group create` | Cria grupo e template `group.yaml` | Ausente |
| `group add` | Adiciona repo ao grupo | Ausente |
| `group remove` | Remove repo do grupo | Ausente |
| `group list` | Lista grupos ou detalhes | Ausente |
| `group status` | Staleness de indices/contratos | Ausente |
| `group sync` | Gera Contract Registry e cross-links | Ausente |
| `group impact` | Impacto cross-repo | Ausente |
| `group query` | Busca flows em todos os repos do grupo | Ausente |
| `group contracts` | Inspeciona contratos/cross-links | Ausente |

Esse gap e esperado: a spec 001 declara grupos cross-repo como nao-objetivo da v1.

## Paridade MCP resources

### Cartoengram resources

`crates/mcp/src/resources.rs` suporta:

| Resource | Status | Conteudo |
|---|---|---|
| `cartoengram://repos` | Presente | Registry com name/path/indexed/commit/stats. |
| `cartoengram://setup` | Presente | Markdown estilo AGENTS.md com tools/resources por repo. |
| `cartoengram://repo/{name}/context` | Presente | Stats, staleness, tools disponiveis, resources disponiveis, instrucao de reindex. |
| `cartoengram://repo/{name}/schema` | Presente | Schema do grafo, tipos de relacionamento emitidos hoje, exemplos Cypher. |

### GitNexus resources

`gitnexus/src/mcp/resources.ts` inclui:

| Resource | Existe no Cartoengram? | Observacao |
|---|---:|---|
| `gitnexus://repos` | Sim, como `cartoengram://repos` | Paridade conceitual. |
| `gitnexus://setup` | Sim, como `cartoengram://setup` | Paridade conceitual, conteudo menor. |
| `gitnexus://repo/{name}/context` | Sim | Paridade parcial. |
| `gitnexus://repo/{name}/clusters` | Nao | Communities/clusters chegam em M5. |
| `gitnexus://repo/{name}/processes` | Nao | Processes chegam em M5. |
| `gitnexus://repo/{name}/schema` | Sim | Paridade parcial; sem PDG/process/route/tool preenchidos. |
| `gitnexus://repo/{name}/cluster/{clusterName}` | Nao | Depende de clusters. |
| `gitnexus://repo/{name}/process/{processName}` | Nao | Depende de processes. |
| `gitnexus://group/{name}/contracts` | Nao | Groups fora da v1. |
| `gitnexus://group/{name}/status` | Nao | Groups fora da v1. |

Contagem conceitual:

- GitNexus resources/templates principais: 10.
- Cartoengram resources/templates principais: 4.
- Paridade nominal aproximada: **4/10 = 40%**.

## Paridade de schema e modelo de dados

### O que Cartoengram ja espelha

`crates/store/src/schema.rs` mantem um baseline parecido com GitNexus:

- Tabelas de no por label: `File`, `Folder`, `Function`, `Class`, `Interface`, `Method`, `Constructor`, `CodeElement`, `Struct`, `Enum`, `Macro`, `Typedef`, `Union`, `Namespace`, `Trait`, `Impl`, `TypeAlias`, `Const`, `Static`, `Variable`, `Property`, `Record`, `Delegate`, `Annotation`, `Template`, `Module`, `Community`, `Process`, `Route`, `Tool`, `Section`, `CodeEmbedding`.
- Relacionamentos em uma tabela unica `CodeRelation`.
- Colunas de simbolo com `id`, `name`, `filePath`, `startLine`, `endLine`, `content`, `description` e extras especificos.
- `CodeEmbedding` ja aceito em SP5/M4, com `FLOAT[384]`.

### O que existe no DDL mas nao tem comportamento de produto completo

| Elemento | Status |
|---|---|
| `Community` | Tabela criada, vazia ate M5. |
| `Process` | Tabela criada, vazia ate M5. |
| `Route` | Tabela criada, vazia ate M5. |
| `Tool` | Tabela criada, vazia ate M5. |
| `Section` | Tabela criada, markdown docs nao parseados. |
| `HAS_METHOD` / `HAS_PROPERTY` | Declarados no DDL/schema resource, mas a aceitacao SP4 registrou que o ingest ainda nao emite linhas. |
| PDG/BasicBlock/CFG/CDG/REACHING_DEF | Ausente; fora da v1. |
| Taint (`TAINTED`, `TAINT_PATH`, `SANITIZES`) | Ausente; fora da v1. |

## Diferencas de posicionamento

### GitNexus

GitNexus e produto completo com:

- CLI operacional rica.
- Setup/uninstall para agentes e editores.
- MCP stdio e HTTP.
- Web UI/local server.
- Indexacao com injecao de contexto em arquivos do repo.
- Busca agrupada por processos.
- Communities/clusters/processes.
- Routes/tools/API impact.
- PDG/taint.
- Groups/cross-repo/Contract Registry.
- Wiki, publish, augment e eval server.

### Cartoengram

Cartoengram e sucessor independente em Rust com foco v1 em:

- Indexacao com memoria modesta.
- Estabilidade e velocidade.
- Persistencia LadybugDB por atomic swap.
- Registry `.cartoengram`.
- MCP nucleo para agentes.
- Busca hibrida SP5 como criterio M4.
- Communities/processes/routes/tools basicos em M5.

Por design, Cartoengram nao tenta portar imediatamente:

- Re-exec/heap tuning do Node.
- Worker pool obrigatorio.
- Store intermediario de parsed files.
- Lock probes via `lsof`.
- PDG/taint.
- Groups.
- Wiki/context-file generation.
- Web UI/HTTP v1.
- Rename assistido.

## Status por milestone

| Milestone | Entrega esperada | Evidencia atual | Paridade com GitNexus |
|---|---|---|---|
| M0 | Workspace + grafo compacto + scan/parse + CLI `analyze` | Implementado em SP1, evoluido por SP2-SP5 | Base propria, nao CLI parity. |
| M1 | Store LadybugDB + atomic swap + registry + `list` | Implementado em SP2 | Paridade conceitual com persistencia consultavel. |
| M2 | Resolucao imports/scope/heranca/CALLS cross-file | Implementado em SP3 + hotfixes | Parcial contra oraculo; SP4 registrou lacunas como re-export nomeado. |
| M3 | MCP server com 7 tools nucleo + staleness | SP4 aceito 5/5; 7/7 tools por protocolo real | Alta para nucleo O4. |
| M4 | Busca hibrida + embeddings + RRF | SP5 aceito 5/5; criterio M4 aprovado com 9/10 no top-5 | Boa no mecanismo base, ainda sem agrupamento por processo. |
| M5 | Communities/processes/routes/tools basicos | Pendente | Gap grande frente ao GitNexus. |

## Priorizacao sugerida para paridade

### Se o objetivo e paridade pratica para agentes

1. Preservar SP5 como baseline de regressao e manter o comparativo de ranking 9/10 como evidencia de M4.
2. Adicionar wrappers CLI para as tools MCP existentes:
   - `cartoengram context`
   - `cartoengram impact`
   - `cartoengram trace`
   - `cartoengram cypher`
   - `cartoengram detect-changes` / `detect_changes`
3. Adicionar `cartoengram status` como leitura de staleness/metadata.
4. Adicionar `cartoengram clean` e `cartoengram remove` para ergonomia de registry.
5. Adicionar `cartoengram doctor` para diagnostico de lbug/embeddings/model cache.

### Se o objetivo e paridade CLI com GitNexus

Depois dos wrappers acima, priorizar:

1. `index` para registrar `.cartoengram/` existente.
2. `mcp --http` com auth token se houver necessidade real de clientes remotos.
3. `setup`/`uninstall` para Codex/Claude/Cursor/OpenCode, usando `cartoengram mcp`.
4. `check` para ciclos de imports, pois e pequeno e util para CI.
5. `serve` somente se a v1 mudar de decisao sobre HTTP/Web UI.

### Se o objetivo e paridade semantica de produto

Priorizar M5:

1. Emitir `Community`.
2. Emitir `Process`.
3. Fazer `query` retornar ou opcionalmente agrupar por processo.
4. Emitir `Route` e `Tool`.
5. Depois disso, considerar `route_map`, `tool_map`, `api_impact` e resources de clusters/processes.

### Itens que devem permanecer fora da v1 salvo mudanca explicita de escopo

- PDG/taint (`explain`, `pdg_query`, `analyze --pdg`).
- Groups/cross-repo/Contract Registry.
- Wiki generation.
- Publish/understand-quickly.
- Rename assistido.

## Matriz completa CLI

| Categoria | GitNexus | Cartoengram atual | Gap |
|---|---|---|---|
| Instalacao/integracao | `setup`, `uninstall` | Nenhum | Grande |
| Indexacao | `analyze`, `index` | `analyze` | Medio |
| Servidores | `serve`, `mcp`, `eval-server` | `mcp` stdio | Grande |
| Registry/status | `list`, `status`, `doctor` | `list` | Medio |
| Limpeza | `clean`, `remove` | Nenhum | Grande |
| IA/docs | `wiki`, `augment`, `publish` | Nenhum | Grande, mas fora da v1 |
| Tool wrappers | `query`, `context`, `impact`, `trace`, `cypher`, `detect-changes`, `check` | `query` | Grande na CLI; parcial via MCP |
| Groups | `group ...` | Nenhum | Grande, fora da v1 |

## Matriz completa MCP

| Categoria | GitNexus MCP | Cartoengram MCP | Gap |
|---|---|---|---|
| Registry | `list_repos` | `list_repos` | Pequeno |
| Busca | `query` | `query` | Shape e processos pendentes |
| Estrutural | `cypher`, `context`, `impact`, `trace` | `cypher`, `context`, `impact`, `trace` | Funcionalidade parcial |
| Diff | `detect_changes` | `detect_changes` | Affected processes/worktree/branch pendentes |
| Checks | `check` | Nenhum | Ausente |
| Mutacao assistida | `rename` | Nenhum | Ausente |
| PDG/taint | `explain`, `pdg_query` | Nenhum | Fora da v1 |
| API/routes/tools | `route_map`, `tool_map`, `shape_check`, `api_impact` | Nenhum | M5 ou futuro |
| Groups | `group_list`, `group_sync` | Nenhum | Fora da v1 |

## Riscos de interpretar a paridade errado

1. **Contar MCP como CLI.** `context`, `impact`, `trace`, `cypher` e `detect_changes` existem em Cartoengram via MCP, mas nao como comandos CLI.
2. **Contar nomes como paridade funcional.** As 7 tools nucleo existem, mas GitNexus tem payloads mais ricos, especialmente processos, branch scope, group mode e PDG.
3. **Subir de 7/7 tools para paridade funcional completa.** SP5 fechou o ranking hibrido, mas o payload de `query` ainda e `symbols[]`, sem processos, group mode ou contexto de branch como no GitNexus.
4. **Ignorar o posicionamento de produto.** A spec declara sucessor independente, entao divergencias podem ser corretas se registradas.
5. **Assumir que tabelas vazias equivalem a feature.** `Community`, `Process`, `Route`, `Tool` existem no DDL, mas produto ainda nao popula essas camadas.

## Resumo final

Cartoengram hoje esta bem posicionado para o objetivo v1 de ser um indexador Rust, consultavel por MCP, com o nucleo de agente funcionando. A paridade com GitNexus e forte no **nome das 7 tools nucleo**, parcial no **comportamento dessas tools**, e baixa na **CLI/produto completo**.

A leitura mais precisa e:

- **Nao e drop-in replacement do GitNexus.**
- **E um sucessor independente com paridade intencional por milestones.**
- **SP5/M4 foi atingido:** busca hibrida qualitativamente comparavel ao GitNexus, com criterio aceito em 9/10 queries.
- **O maior gap funcional restante e M5:** communities, processes, routes e tools basicos.
- **O maior gap ergonomico e CLI wrappers:** comandos diretos para as tools MCP ja existentes.
