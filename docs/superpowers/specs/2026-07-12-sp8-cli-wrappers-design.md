# SP8 — CLI wrappers para as tools MCP núcleo (context/impact/trace/cypher/detect-changes)

Data: 2026-07-12 · Status: aprovado (brainstorming)

## 1. Objetivo

Expor `context`, `impact`, `trace`, `cypher` e `detect_changes` — hoje só
acessíveis via MCP stdio — como subcomandos diretos de `cartoengram`,
seguindo o padrão já estabelecido pelo `cartoengram query` (SP5). Fecha o
item de maior prioridade em `docs/status/pontos-abertos-pos-sp5.md` §4.

**Fora de escopo deste ciclo**: `route_map`/`tool_map` (mais recentes,
SP7, ficam para depois); `check`/`status`/`clean`/`remove`/`doctor`/`index`
(itens separados, não pedidos); migrar `Cmd::Query` para o mesmo mecanismo
(evitar scope creep — `query` já funciona e usa um caminho de busca
diferente por natureza, não um tool MCP request/response simples).

## 2. Decisões de brainstorming (2026-07-12)

1. **Escopo**: só os 5 tools citados (não `route_map`/`tool_map`).
2. **Nomenclatura**: kebab-case para o subcomando de `detect_changes` →
   `detect-changes` (conversão padrão do clap; convenção Unix). Os outros 4
   são palavra única, sem ambiguidade.
3. **Saída**: sempre JSON pretty-printed, sem flag `--json` (seria
   redundante). Mesmo payload exato do tool MCP (o `serde_json::Value`
   devolvido por `run()`, não o envelope `content[]`/hints do protocolo).
   Espelha a simplicidade do próprio `gitnexus/src/cli/tool.ts`
   (`fs.writeSync` + `JSON.stringify(data, null, 2)`).
4. **Estilo de args**: posicional quando há 1-2 identificadores óbvios
   (`context [NAME]`, `impact [TARGET]`, `trace [FROM] [TO]`,
   `cypher [STATEMENT]`); `detect-changes` só tem flags (sem identificador
   natural). `impact --direction` é **opcional com default `upstream`** —
   ajuste feito na revisão do mapeamento (o GitNexus também trata direction
   como tendo um "caminho feliz" default, não exige o segundo conceito em
   todo uso).

## 3. Arquitetura

### 3.1 Ponte síncrona no crate `mcp`

O crate `cartoengram-mcp` já documenta a regra em `lib.rs`: é o único
crate do workspace com runtime async (tokio); a API pública consumida
pelo CLI é síncrona (`run_stdio_server()` cria um `tokio::runtime::Runtime`
efêmero e faz `block_on`). Os 5 wrappers replicam exatamente esse padrão
em vez de vazar async pro crate `cli` (hoje 100% síncrono) ou duplicar
lógica de negócio no `cli` (como `Cmd::Query` faz, por necessidade — usa
`cartoengram_search::HybridEngine` diretamente, não um tool MCP).

Novo arquivo `crates/mcp/src/cli_bridge.rs`, exportado como
`pub mod cli_bridge;` em `lib.rs`:

- Reexporta os 5 structs de args já `pub` dentro do módulo privado `tools`
  (`ContextArgs`, `ImpactArgs`, `TraceArgs`, `CypherArgs`,
  `DetectChangesArgs`) — acessíveis de dentro do próprio crate mesmo com
  `mod tools;` privado (privacidade de módulo não restringe acesso
  intra-crate).
- Um helper interno único (`fn run_sync<F, Fut>(registry, cwd, f: F) ->
  anyhow::Result<serde_json::Value>`) que constrói `RepoManager`, cria um
  runtime tokio efêmero (mesmo estilo de `run_stdio_server`, sem inventar
  variante `current_thread`/`multi_thread` nova) e faz `block_on`.
- Uma função pública por tool (`pub fn context(registry, cwd, args:
  ContextArgs) -> anyhow::Result<serde_json::Value>`, e equivalente para
  `impact`, `trace`, `cypher`, `detect_changes`), cada uma só chamando
  `tools::x::run(&mgr, args).await` por dentro do helper.

Isso garante paridade byte-a-byte com o payload que o MCP devolve (mesmo
código, mesmo `Value`) e zero superfície nova de lógica de negócio — só
tradução de CLI args → struct. `RepoManager` é reconstruído a cada
invocação (processo CLI morre em seguida; sem cache de engine entre
comandos, ao contrário do servidor MCP de vida longa).

### 3.2 CLI (`crates/cli/src/main.rs`)

5 novas variantes em `enum Cmd`: `Context`, `Impact`, `Trace`, `Cypher`,
`DetectChanges` (clap converte para `context`/`impact`/`trace`/`cypher`/
`detect-changes`). Cada braço do `match` em `run()`:

1. Monta o struct de args correspondente a partir dos flags do clap.
2. Chama `cartoengram_mcp::cli_bridge::x(registry_dir(), cwd, args)`.
3. Imprime `serde_json::to_string_pretty(&value)?` em stdout.

Erros: `anyhow::Result` propaga normalmente até `main()`, que já imprime
em stderr (`erro: {e:#}`) e sai com código 1 — nenhuma mudança nesse
mecanismo. Não simular payload `{is_error: true}` com exit 0.

## 4. Mapeamento CLI → Args

| Comando | Posicionais | Flags |
|---|---|---|
| `context` | `[NAME]` | `--uid`, `--file-path`, `--kind`, `--content` (→ `include_content`), `--repo` |
| `impact` | `[TARGET]` | `--direction <upstream\|downstream>` (opcional, default `upstream`), `--target-uid`, `--file-path`, `--kind`, `--max-depth`, `--relation-types` (lista separada por vírgula, trim por item — nomes de aresta do tool), `--min-confidence`, `--limit`, `--offset`, `--summary-only`, `--repo` |
| `trace` | `[FROM] [TO]` | `--from-uid`, `--from-file`, `--to-uid`, `--to-file`, `--max-depth`, `--repo` |
| `cypher` | `[STATEMENT]` (**obrigatório** — erro claro se ausente, não uma query vazia) | `--repo` |
| `detect-changes` | — | `--scope <unstaged\|staged\|all\|compare>` (default `unstaged`, igual ao tool), `--base-ref` (**exigido pela CLI quando `--scope compare`** — falha cedo com mensagem clara em vez de deixar o tool rejeitar), `--repo` |

Regras herdadas do contrato dos tools MCP (não redefinidas na CLI):

- `context`/`impact`/`trace`: posicional omitido + só `--uid`/
  `--target-uid`/`--from-uid`/`--to-uid` deve funcionar — é o modelo que o
  próprio tool já implementa (`name.is_none() && uid.is_none()` é o único
  caso de erro).
- `trace` exige `from` (nome OU uid) e `to` (nome OU uid) — validado pelo
  próprio `tools::trace::run`, a CLI não duplica essa checagem.

## 5. Testes

Caixa-preta via subprocess, padrão já usado em `crates/cli/tests/
analyze.rs`/`mcp_cli.rs` e `crates/mcp/tests/*` (fixture indexada em
`CARTOENGRAM_HOME` isolado via `tempfile`, binário real via
`CARGO_BIN_EXE_cartoengram`):

- Novo arquivo `crates/cli/tests/tool_wrappers.rs`: 1-2 testes por
  comando — caminho feliz (JSON parseável com os campos esperados do
  payload real) + 1 caso de erro/ambiguidade por comando (símbolo
  inexistente, `cypher` sem `STATEMENT`, `detect-changes --scope compare`
  sem `--base-ref`) confirmando stderr populado e exit code ≠ 0.
- **Não redemonstrar** os contratos profundos de cada tool (já cobertos
  em `crates/mcp/tests/tools_insight.rs`/`tools_surface.rs`) — o alvo
  aqui é só "o mapeamento CLI→Args funciona e o JSON que sai bate com o
  que o tool devolve".
- **1 teste de paridade CLI vs MCP**: a mesma pergunta via
  `cartoengram context X ...` (subprocess) e via protocolo MCP real
  (client já usado em `mcp_cli.rs`) devem produzir o **mesmo payload**
  JSON — pega qualquer drift futuro entre CLI e MCP.

## 6. Riscos

1. **Reexport dos `*Args` structs** — são `Deserialize + JsonSchema`
   públicos dentro de um módulo privado; reexportá-los via `cli_bridge`
   não deveria puxar ruído de schemars pro `cli` além dos próprios tipos
   (nenhuma dependência nova no `cli` — `serde_json::Value` já é o tipo de
   retorno usado por `Cmd::Query`).
2. **Runtime efêmero por invocação** — correto para CLI one-shot (mesmo
   custo que `run_stdio_server` paga uma vez por processo `mcp`); não é
   uma regressão de performance nova, cada subcomando já é um processo
   novo.
3. **`Cmd::Query` fica fora deste ciclo** — não migrar para o mesmo
   mecanismo agora; é um candidato natural de follow-up se algum dia a
   duplicação atual doer (ex.: drift entre o texto default do CLI e o
   payload do MCP `query`).
