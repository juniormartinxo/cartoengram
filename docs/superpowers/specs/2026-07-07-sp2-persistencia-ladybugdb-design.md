# SP2 — Persistência LadybugDB: Design

**Status:** aprovado em brainstorming (superpowers) · **Data:** 2026-07-07
**Contexto macro:** [docs/specs/001-spec-v1.md](../../specs/001-spec-v1.md) · **Antecessor:** SP1 completo (main, 33 testes, `cartoengram analyze` funcional)
**Sucessores:** SP3 (resolução) consumirá o mesmo store; SP4 (MCP) consumirá registry + Cypher; SP5 (busca) adiciona FTS/vetor sobre as colunas `content` já povoadas aqui.

## 1. Objetivo

O `cartoengram analyze` passa a **persistir o grafo num banco LadybugDB consultável via Cypher** em `<repo>/.cartoengram/`, com atomic swap (falha nunca corrompe índice existente), metadata local (`cartoengram.json`) e registry global (`~/.cartoengram/registry.json`) + comando `cartoengram list`. Critério de saída do M1 (spec 001): índice consultável via Cypher manualmente, com O1 (memória) preservado.

## 2. Decisões de brainstorming (2026-07-07)

| Questão | Decisão |
|---|---|
| Persistência | **Default** no `analyze` (sem flag de opt-out; `--out` JSONL segue como debug) |
| Colunas `content` | **Preenchidas já no SP2** (File = arquivo inteiro; símbolos = span de linhas), via re-leitura streaming |
| Registry global + `cartoengram list` | **No SP2** (SP4 nasce com discovery pronto) |
| Ingestão | **A — CSV RFC 4180 + COPY bulk** (fluxo do oráculo GitNexus); B (inserts API) e C (Arrow) descartadas |
| DDL | Todas as tabelas do baseline GitNexus (exceto `Embedding`/SP5), mesmo as ainda não povoadas |
| Swap | 3 passos: `lbug/`→`lbug.old/`; `tmp-<nonce>/`→`lbug/`; remove `.old` |

## 3. Escopo

**Entra:** crate `cartoengram-store` (trait `GraphStore` + backend lbug); fase `persist` no analyze (timed, no report); DDL baseline; CSVs streaming com `content`; COPY; swap; `cartoengram.json`; registry + `cartoengram list`; cortesia `.gitignore`; log de path em `files_failed` (pendência SP1).

**Não entra (handoff):** FTS/VECTOR e tabela Embedding (SP5); staleness lastCommit vs HEAD (SP3/SP4 conforme spec 001); MCP (SP4); qualquer mudança no ingest além do log de `files_failed`; `description` das tabelas (fica vazia).

## 4. Arquitetura

```
crates/store/  cartoengram-store
  src/lib.rs         trait GraphStore { fn persist(&self, graph:&KnowledgeGraph, ctx:&PersistContext) -> Result<PersistStats> }
  src/schema.rs      DDL: tabelas de nó baseline + CodeRelation (pares FROM/TO)
  src/csv.rs         Writers RFC 4180 streaming: 1 CSV/tabela de nó, 1 CSV/par ocorrente de CodeRelation
  src/lbug_store.rs  Backend lbug: create DB → DDL → COPY → close → swap
  src/meta.rs        .cartoengram/cartoengram.json { name, path, lastCommit, indexedAt, stats }
  src/registry.rs    ~/.cartoengram/registry.json (upsert por path; lista para o CLI)
```

- `PersistContext` carrega: repo root (para re-leitura de content), dest dir, lastCommit (de `git rev-parse HEAD` via subprocess; repo sem git → `None`).
- CLI: `analyze` ganha fase `persist` (default) com tempo no report; novo subcomando `list`.
- `ingest` intocado exceto: `FileResult::Failed` passa a logar o `rel_path` em stderr.
- lbug: dependência normal (não-optional) do `store`, versão **pinada exata** (definida no plano após `cargo add`); primeiro build compila o core C++ (~dezenas de minutos; documentado no README do plano).

## 5. Schema e mapeamento

- **Tabelas de nó** (baseline GitNexus, DDL executado sempre): File, Folder, Function, Class, Interface, Method, Constructor, CodeElement, Struct, Enum, Macro, Typedef, Union, Namespace, Trait, Impl, TypeAlias, Const, Static, Variable, Property, Record, Delegate, Annotation, Template, Module, Community, Process, Route, Tool, Section. Colunas conforme o baseline: `id STRING (PK), name, filePath, startLine/endLine INT64, isExported BOOLEAN (onde aplicável), content STRING, description STRING` (+ específicas: Method.parameterCount/returnType; Community/Process com suas colunas — criadas, vazias no SP2).
- **CodeRelation** única: colunas `type STRING, confidence DOUBLE, reason STRING, step INT64`; pares FROM/TO = lista do baseline. COPY por par ocorrente (`rel_{From}_{To}.csv`).
- **Mapeamento**: `uid`→`id`; **confidence `u8 0-100` → `DOUBLE /100.0`** (95→0.95, paridade com oráculo); `description` vazio; Folder sem content.
- **content**: File = arquivo inteiro; símbolo = linhas `start..=end`. Um único passe de re-leitura por arquivo (ordenado por rel_path), fatiado para todos os nós daquele arquivo — nunca o repo inteiro em RAM.
- Labels do nosso enum sem tabela baseline (Project, Package, Decorator, Import, Type, BasicBlock): não emitidos pelo SP1; se aparecerem no CSV writer → erro de programação (panic com mensagem), não silêncio.

## 6. Fluxo persist e atomic swap

```
1. mkdir .cartoengram/tmp-<nonce>/          (nonce = pid+timestamp; tmp-* órfãos de runs anteriores são removidos aqui)
2. lbug create DB no tmp → DDL completo
3. stream CSVs (re-leitura p/ content) → COPY tabela a tabela, par a par
4. close DB (conexão única, RAII)
5. swap: lbug/ → lbug.old/ ; tmp → lbug/ ; rm -r lbug.old/
6. escreve cartoengram.json
7. upsert registry (~/.cartoengram/registry.json)
8. cortesia: adiciona ".cartoengram/" ao .gitignore do repo (se existe e não contém)
```

Report do analyze ganha: `phase_ms.persist`, `db: { nodes_copied, edges_copied, db_bytes, csv_bytes }`.

## 7. Erros e limites

| Situação | Comportamento |
|---|---|
| Qualquer falha antes do passo 5 | Índice anterior intacto e consultável; tmp órfão limpo no próximo run; exit 1 com mensagem acionável |
| Disco cheio / permissão | Erro de ambiente, exit 1 |
| Lock preso (outro processo com o DB aberto) | Erro claro; sem sondagem de processos (single-writer por design) |
| Registry corrompido | Recria com aviso em stderr; **nunca** apaga silenciosamente (anti-pattern GitNexus #2124) |
| Repo sem git | `lastCommit: null`; tudo funciona |
| `files_failed > 0` | rel_path logado em stderr (pendência SP1 fechada) |

## 8. Testes e critérios de aceitação

- **Unit**: RFC 4180 (aspas/vírgulas/newlines/unicode em código real); fatiamento de spans; confidence /100.0; upsert idempotente de registry; recriação de registry corrompido; DDL parse (strings válidas).
- **Integração** (coração do SP2): analyze na fixture SP1 → abrir o DB com o crate `lbug` e validar via Cypher: contagens por tabela == report; `MATCH (a:Function {name:'top'})-[r:CodeRelation {type:'CALLS'}]->(b) RETURN b.name, r.confidence` == (`helper`, 0.95); `content` de um símbolo == span do arquivo fixture. Swap: 2º persist substitui; falha injetada preserva o índice anterior. Registry: upsert 2× → 1 entrada.
- **Aceitação SP2** (medida na máquina do usuário, doc de resultados): GitNexus ponta a ponta com persist **< 10 s adicionais**, pico RSS **< 500 MB mantido**, tamanho de `.cartoengram/` reportado; **3 queries Cypher manuais documentadas** (prova do critério M1); `cartoengram list` mostrando o repo.
- Determinismo: CSVs byte-idênticos entre execuções (herdado da ordem determinística do grafo).

## 9. Riscos

| Risco | Mitigação |
|---|---|
| Build C++ do lbug lento/frágil | Pin exato; documentar tempo; cache de CI; validar `cargo add lbug` + build como PRIMEIRO task do plano (fail-fast) |
| API do crate divergir dos docs | Task 1 do plano é um spike compilável (create/DDL/COPY/query numa DB de brinquedo) antes de qualquer integração |
| Bugs do core C++ (histórico GitNexus: deadlock multi-writer, double-free) | Single-writer, conexão única, close explícito antes do swap, RAII |
| CSVs gigantes (content) em repos grandes | Streaming + remoção dos CSVs após COPY bem-sucedido; `csv_bytes` no report para visibilidade |
| DDL do baseline divergir do lbug atual (sintaxe) | DDL testado no spike do Task 1 |
