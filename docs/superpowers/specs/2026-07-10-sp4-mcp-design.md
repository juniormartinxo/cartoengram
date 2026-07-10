# SP4 — Servidor MCP: Design

**Status:** aprovado (brainstorming + spec, 2026-07-10) · **Data:** 2026-07-10 · **Plano:** [docs/superpowers/plans/2026-07-10-sp4-mcp.md](../plans/2026-07-10-sp4-mcp.md)
**Contexto macro:** [docs/specs/001-spec-v1.md](../../specs/001-spec-v1.md) (O4, M3) · **Antecessor:** SP3 + hotfix fast-follows completos (main, resolução completa, 5 repos de stress sem crash)
**Sucessores:** M4 (busca híbrida) substitui a implementação do `query` sem renomear a tool; M5 (communities/processes) povoa as tabelas hoje vazias e os campos/resources aqui documentados como degradados.

## 1. Objetivo

Novo subcomando `cartoengram mcp`: servidor MCP sobre **stdio** (SDK oficial `rmcp`) que expõe os índices `.cartoengram/` a agentes de IA — 7 tools núcleo com os **nomes do GitNexus mantidos** (`query`, `context`, `impact`, `cypher`, `trace`, `list_repos`, `detect_changes`), 4 resources, 1 prompt e staleness check (lastCommit vs HEAD). Critério de saída do M3 (spec 001): um agente real (Claude Code) consegue query/context/impact no cartoengram.

## 2. Decisões de brainstorming (2026-07-10)

| Questão | Decisão |
|---|---|
| `query` sem busca híbrida (M4) nem processes (M5) | **Lexical degradado**: match por nome de símbolo (exact > prefix > substring), retorna símbolos ranqueados (não processos); a degradação é documentada no contrato e na própria resposta; M4 troca a implementação sem mudar nome/superfície |
| Resources e prompts | **Paridade ampla no aplicável hoje**: resources `repos`, `setup`, `repo/{name}/context`, `repo/{name}/schema` + prompt `detect_impact`; `clusters`/`processes`/`cluster/{x}`/`process/{x}`/`group/*` e o prompt `generate_map` dependem de M5+ e ficam de fora |
| `detect_changes` sem processes | **Degradado na SP4**: git diff → símbolos mudados + blast radius via CALLS (reusa a travessia do `impact`); sem `affected_processes` até M5 |

Decisões técnicas derivadas (registradas aqui, não rediscutidas do brainstorming):

- **FTS/vector do lbug NÃO entram** no `query` da SP4: são extensões dinâmicas (`INSTALL`/`LOAD` com download em runtime), atrito direto com O6 (binário único); a decisão sobre como embarcá-las pertence ao M4.
- **Leitura read-only**: o servidor abre o DB com `SystemConfig::read_only(true)` — preserva o design single-writer do SP2 (o `analyze` continua sendo o único escritor) e faz o engine rejeitar qualquer escrita via `cypher` (as annotations read-only das tools passam a ser garantia real, não promessa).
- **Convivência com atomic swap**: o `analyze` pode rodar por baixo do servidor aberto; o servidor detecta a troca do arquivo e reabre (§6).

## 3. Escopo

**Entra:** crate `cartoengram-mcp` (6º crate); subcomando `cartoengram mcp`; superfície de **leitura** no `cartoengram-store` (hoje só existe `GraphStore::persist`); 7 tools núcleo; 4 resources; 1 prompt; staleness check; next-step hints nas respostas (padrão do oráculo, adaptados); tool annotations (todas read-only); resolução multi-repo via registry global do SP2.

**Não entra (handoff):** transporte HTTP (questão fechada na spec 001); tools `rename`, `check`, `explain`, `pdg_query`, `route_map`, `tool_map`, `shape_check`, `api_impact`, `group_*`; parâmetros `branch`/`service`/`subgroup`/modo `@group`; `params` (prepared statements) no `cypher` — extensão futura registrada; `includeTests` no `trace`/`impact` (o grafo não marca arquivos de teste; divergência documentada); FTS/embeddings (M4); communities/processes (M5); timeout configurável por chamada.

## 4. Arquitetura

```
crates/mcp/  cartoengram-mcp
  src/lib.rs        entry: run_stdio_server() (única API pública consumida pelo CLI)
  src/server.rs     handler rmcp: registro de tools/resources/prompts, hints, instructions
  src/tools/        um módulo por tool: query, context, impact, cypher, trace,
                    list_repos, detect_changes (+ resolve.rs: símbolo→candidatos)
  src/resources.rs  cartoengram://repos | setup | repo/{name}/context | repo/{name}/schema
  src/repos.rs      resolução do param `repo` via registry; cache de conexões; reopen-on-swap
  src/staleness.rs  lastCommit (cartoengram.json) vs git rev-parse HEAD (+ rev-list --count)
```

- **rmcp** com pin exato (2.2.0 hoje; política spec 001: pin + upgrade manual), features de servidor+macros+transporte stdio (nomes exatos confirmados no spike, Task 1 do plano). O runtime **tokio fica isolado no crate `mcp`** — o resto do workspace permanece sync.
- **store** ganha módulo de leitura: `open_read(index_dir) -> ReadHandle` (Database read-only com a mesma calibração do SP2 — `BUFFER_POOL_SIZE_BYTES=224MiB`, `max_num_threads(2)` — + Connection) e helper `query(&self, cypher) -> Result<QueryRows>` convertendo o resultado do lbug em valores serializáveis (colunas nomeadas + linhas JSON). Nenhuma mudança em `GraphStore::persist`.
- Handlers chamam o lbug (sync) via `spawn_blocking`; uma chamada de tool por vez por conexão (a Connection do lbug não é compartilhada entre threads sem custo — serializar por repo é aceitável para stdio single-client).
- **stdout é o canal do protocolo**: nenhum `println!`/log em stdout no caminho do servidor; logs e avisos vão para stderr. (Versão Rust do problema que rendeu sentinel+Proxy no oráculo; aqui é disciplina + teste, §8.)
- CLI: novo `Cmd::Mcp` sem flags; identidade do servidor = `cartoengram` + versão do Cargo; `instructions` curtas no initialize apontando `list_repos` → resource `context`.

## 5. Contratos das tools (redesenho parcimonioso — fecha a questão aberta nº 3 da spec 001)

Formato de resposta: **JSON pretty** no content das tools (exceto `cypher`: markdown), **YAML** nos resources, next-step hint em texto após o payload. Campos do oráculo que dependem de M4/M5 são **omitidos** (não enviados vazios), com a omissão documentada na descrição da tool. Todas as tools levam `repo` opcional (§6) e annotations `readOnlyHint:true, destructiveHint:false, idempotentHint:true`.

| Tool | Args (defaults) | Saída | Degradação documentada |
|---|---|---|---|
| `list_repos` | `limit` (50, max 200), `offset` (0) | `repos[]{name,path,indexedAt,lastCommit,stats{files,nodes,edges}}` + `pagination{total,limit,offset,returned,hasMore,nextOffset}` | — |
| `query` | `search_query` (req.), `kind?`, `limit` (10, max 100), `include_content` (false) | `symbols[]{uid,name,kind,filePath,startLine,endLine,matchType,content?}` + `note` fixa de degradação | Lexical (exact>prefix>substring, case-insensitive, desempate determinístico por nome/filePath); sem processos, sem ranking semântico até M4/M5 |
| `context` | `name` \| `uid`, `file_path?`, `kind?`, `include_content` (false) | `symbol{}` + `incoming{}`/`outgoing{}` categorizados (calls, imports, extends, implements, has_method, has_property, accesses, method_overrides, method_implements — cada ref com uid/name/kind/filePath/line/confidence/reason) + `counts` | Sem participação em processes (M5). Ambiguidade → `candidates[]` ranqueados (mais referenciado primeiro), sem escolher silenciosamente |
| `impact` | `target` \| `target_uid` (req.), `direction` upstream\|downstream (req.), `maxDepth` (3, clamp 1–32), `relationTypes` (CALLS,IMPORTS,EXTENDS,IMPLEMENTS; aceita também HAS_METHOD,HAS_PROPERTY,ACCESSES,METHOD_OVERRIDES,METHOD_IMPLEMENTS), `minConfidence` (0), `limit` por depth (100), `offset` (0), `summaryOnly` (false) | `target{}`, `risk` (LOW ≤3 diretos / MEDIUM 4–9 / HIGH ≥10), `summary{directCount,totalCount,maxDepthReached}`, `byDepthCounts`, `byDepth{1:[...],...}` (omitido com `summaryOnly`) | Só modo callgraph (sem PDG); sem `affected_processes`/`affected_modules` (M5). BFS em Rust com dedup por uid, profundidade mínima vence |
| `cypher` | `statement` (req.) | `{markdown, row_count}` — tabela markdown | Conexão read-only: escrita é rejeitada pelo engine. Schema resumido na descrição da tool + nota de que Community/Process/Route/Tool existem no DDL porém **vazias até M5**. Sem `params` na v1 |
| `trace` | `from`, `from_uid?`, `from_file?`, `to`, `to_uid?`, `to_file?`, `maxDepth` (10, clamp 1–30) | `found`, `hops[]{uid,name,kind,filePath,line}` + `edges[]{type,confidence}` alinhado; sem caminho → `furthest{...}` + `truncated` | Travessia CALLS + HAS_METHOD direcionada (BFS shortest path); sem modo cross-repo/@group |
| `detect_changes` | `scope` unstaged\|staged\|all\|compare ("unstaged"), `base_ref?` (req. p/ compare) | `staleness{}`, `changed_files[]`, `changed_symbols[]{uid,name,kind,filePath,hunks}`, por símbolo `direct_callers[]` (d1 upstream CALLS), `summary{files,symbols,callers,risk}` | Diff parseado com `--unified=0`; mapeamento hunk→símbolo por sobreposição de span **no índice atual** — por isso `staleness` vem sempre no payload (índice velho ⇒ mapeamento aproximado). Sem `affected_processes` (M5); sem param `worktree` na v1 |

Next-step hints (adaptados, sem citar processes/clusters): `list_repos`→resource context; `query`→`context`; `context`→`impact`; `impact`→revisar d=1; `detect_changes`→`context` nos símbolos de risco; `cypher`→`context` / resource schema; `trace`→`context` nos hops.

## 6. Multi-repo, staleness e reopen-on-swap

- **Resolução do `repo`**: por nome ou path contra o registry global (`~/.cartoengram/registry.json`). Omitido: se há exatamente 1 repo indexado, usa-o; senão, se o cwd do servidor (ou ancestral) é um repo indexado, usa-o; senão erro claro listando os nomes disponíveis. Entrada do registry cujo `.cartoengram/` não existe mais → erro acionável (`re-run cartoengram analyze`), nunca remoção silenciosa do registry.
- **Staleness**: `isStale` = `git rev-parse HEAD` ≠ `lastCommit` do `cartoengram.json`; `commitsBehind` via `git rev-list --count <lastCommit>..HEAD` (qualquer falha de git → `null`, sem erro); `hint` acionável. Exposta no resource `repo/{name}/context` e no payload do `detect_changes`.
- **Reopen-on-swap**: ao abrir um índice, o servidor guarda `(dev, inode)` do arquivo `lbug`; a cada chamada de tool, `stat()` no path — se mudou (swap do `analyze` por baixo), dropa a conexão e reabre o arquivo novo. Detecção barata, sem lock files (anti-pattern do GitNexus banido na spec 001). Staleness de HEAD é ortogonal: avisa, não força reopen.
- Cache de conexões por repo (abre sob demanda, mantém aberto; primeiro uso paga a abertura).

## 7. Resources e prompt

| URI | Conteúdo (YAML, exceto setup) |
|---|---|
| `cartoengram://repos` | Registry: name/path/indexed/commit/stats por repo + dica de `repo` param quando >1 |
| `cartoengram://setup` | Markdown estilo AGENTS.md por repo indexado: tabela das 7 tools + resources (versão cartoengram, sem rename/clusters/processes) |
| `cartoengram://repo/{name}/context` | Stats do índice, **staleness**, `tools_available`, `resources_available`, instrução de re-index (`cartoengram analyze`) |
| `cartoengram://repo/{name}/schema` | Schema **fiel ao DDL do SP2**: tabelas de nó + colunas reais, CodeRelation única (type/confidence/reason/step), tipos de aresta emitidos pelo SP1–SP3, exemplos de Cypher válidos hoje; nota explícita: Community/Process/Route/Tool criadas porém vazias até M5; sem camadas PDG |

Prompt `detect_impact` (args `scope?`, `base_ref?`): guia o agente por `detect_changes` → `context` nos símbolos mudados → `impact` upstream nos de maior risco → relatório de risco. (O `generate_map` do oráculo depende de clusters/processes — fica para M5.)

URI scheme: `cartoengram://` (identidade própria, sucessor independente).

## 8. Testes e critérios de aceitação

- **Unit**: parsing/dispatch de URIs de resource (incl. inválidas); ranking do `query` (exact>prefix>substring, determinismo); heurística de risco do `impact`; clamps de limit/offset/maxDepth; parser de diff `--unified=0` → ranges; staleness contra repo git fixture (ahead/equal/sem git); resolução de `repo` (1 indexado, cwd-match, ambíguo, órfão).
- **Integração** (coração da SP4): fixture do SP1 indexada → servidor in-process (transporte de par de streams do rmcp) → chamadas MCP reais validando as 7 tools, os 4 resources e o prompt contra contagens conhecidas da fixture; `cypher` com escrita → rejeição pelo engine (prova do read-only); persist novo com handle aberto → reopen-on-swap detecta e a tool seguinte lê o índice novo; stdout do processo `cartoengram mcp` contém somente JSON-RPC (teste caixa-preta com initialize+list_tools via stdio).
- **Aceitação SP4** (máquina do usuário, doc de resultados separado): registrar `cartoengram mcp` no Claude Code via `.mcp.json` e executar as 7 tools reais contra o índice do GitNexus (~502k LOC); staleness demonstrada (commit novo → hint); RSS do servidor em serviço reportado (esperado ≪ orçamento de 1 GB — leitura com buffer pool de 224 MiB); latência percebida das tools registrada; critério M3 comprovado: query/context/impact funcionais a partir de um agente real.

## 9. Riscos

| Risco | Mitigação |
|---|---|
| API do rmcp 2.2.0 desconhecida no projeto (nunca usada; docs podem divergir) | Task 1 do plano = spike compilável: servidor hello-world stdio com 1 tool + client de teste in-process, antes de qualquer integração |
| Buffer pool de 224 MiB por repo aberto (N repos = N×224 MiB) | Cache abre sob demanda (não abre o registry inteiro); documentar; se estourar orçamento na aceitação, fechar conexões LRU é fast-follow |
| Respostas verbosas estouram limite de tokens do cliente | Defaults conservadores (`limit` 10/100), `summaryOnly` no impact, markdown compacto no cypher, hints curtos |
| stdout poluído corrompe o protocolo | Disciplina (logs → stderr) + teste caixa-preta de pureza do stdout (§8) |
| Concorrência lbug: Connection read-only sob chamadas paralelas | Serialização por repo via spawn_blocking + exclusão (mutex por conexão); stdio é single-client — custo aceitável |
| `detect_changes` com índice stale mapeia hunks a símbolos deslocados | `staleness` sempre presente no payload + hint de re-index; mapeamento por sobreposição tolera deslocamentos pequenos |
| tokio engorda build/binário | Isolado no crate `mcp`; features mínimas do rmcp/tokio |
