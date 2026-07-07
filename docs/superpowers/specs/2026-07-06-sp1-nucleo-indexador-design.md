# SP1 — Núcleo Indexador: Design

**Status:** aprovado em brainstorming (superpowers) · **Data:** 2026-07-06
**Contexto macro:** [docs/specs/001-spec-v1.md](../../specs/001-spec-v1.md) (visão v1, decisões fixadas: Rust, LadybugDB permanente, sucessor independente do GitNexus)
**Decomposição:** SP1 é o primeiro de 6 sub-projetos (SP1 núcleo → SP2 persistência → SP3 resolução → SP4 MCP → SP5 busca → SP6 fases derivadas). Cada um tem seu próprio ciclo spec → plano → implementação.

## 1. Objetivo

CLI `cartoengram analyze <path>` que escaneia um repositório, parseia 5 linguagens com tree-sitter em paralelo, monta um grafo de conhecimento **compacto em memória** (arestas de 16 bytes, nós ≤ 32 bytes, strings interned) e produz estatísticas + export JSONL determinístico. Sem banco de dados neste sub-projeto.

É o alicerce de memória/estabilidade que motiva o porte: a mesma estrutura que no GitNexus custa ~250–500 bytes/aresta (objetos V8 + índices Map/Set) custa aqui 16 bytes empacotados.

## 2. Decisões de brainstorming (2026-07-05/06)

| Questão | Decisão |
|---|---|
| Entregável verificável | Stats no terminal **+ export JSONL** (`--out`) |
| Arestas emitidas no SP1 | CONTAINS + DEFINES + **CALLS same-file (tier-1)**; IMPORTS e resolução cross-file ficam no SP3 |
| Concorrência | **Abordagem A**: parse paralelo (rayon) → `FileFacts` por arquivo → merge single-threaded determinístico |
| Pipeline | 4 fases lineares como funções tipadas; **sem DAG runner** (entra quando as fases se multiplicarem, SP3/SP6) |

## 3. Escopo

**Entra:** scan com `.gitignore`; parse de Python, TypeScript, TSX, JavaScript, Rust; nós Folder/File/símbolos; arestas CONTAINS/DEFINES/CALLS(same-file); flag exported; stats; JSONL; tolerância total a arquivos patológicos.

**Não entra (handoff):** LadybugDB/persistência (SP2); IMPORTS, resolução 3-tiers, heranças/MRO, CALLS cross-file (SP3); MCP/query (SP4); embeddings/busca (SP5); communities/processes/routes (SP6). Também fora: watch mode, incremental, staleness, config file.

## 4. Arquitetura

Workspace Cargo com 3 crates (os stubs existentes em `crates/graph/` serão substituídos pelo plano):

```
crates/
  graph/   cartoengram-graph        — zero dependência de tree-sitter
    src/interner.rs   Interner (buffer String único + spans + hash table), StrId(u32)
    src/schema.rs     NodeLabel (enum u8, 37 labels do schema GitNexus), EdgeType (u8, 33 tipos)
    src/graph.rs      Node, Edge, KnowledgeGraph (arenas Vec + índice por EdgeType), MemStats
    src/jsonl.rs      Export determinístico nodes.jsonl / edges.jsonl
  ingest/  cartoengram-ingest       — não conhece formato de saída
    src/languages.rs  Lang + LanguageSpec (extensões, Language tree-sitter, fonte das queries)
    src/scan.rs       Walker (crate `ignore`): ScannedFile { rel_path, abs_path, lang, size }
    src/structure.rs  Nós Folder/File + arestas CONTAINS
    src/parse.rs      Parse paralelo → FileFacts (dados puros; nada do tree-sitter atravessa)
    src/build.rs      Merge sequencial: interning, DEFINES, CALLS tier-1, contadores
  cli/     bin `cartoengram`
    src/main.rs       analyze <path> [--out DIR] [--json] [--threads N] [--max-file-size BYTES]
```

**Fronteiras (contratos):**
- `FileFacts` é a interface parse↔build: `{ rel_path, lang, loc: u32, defs: Vec<DefFact>, calls: Vec<CallFact>, syntax_errors: bool }`; `DefFact { label: NodeLabel, name: String, start_line: u32, end_line: u32, exported: bool }`; `CallFact { callee: String, line: u32 }`.
- `graph` é testável sem parsing; `ingest` produz/consome `KnowledgeGraph` via API pública; `cli` só orquestra e formata.

## 5. Modelo de dados

### IDs e structs empacotadas

- `StrId(u32)` — índice no interner; `NodeId(u32)` — índice na arena de nós.
- `Node { uid, name, file, lang: StrId, start_line, end_line: u32, label: NodeLabel(u8), flags: u16 }` → 28 bytes efetivos; **teste de CI: `size_of::<Node>() <= 32`**.
- `Edge { source, target: NodeId, reason: StrId, ty: EdgeType(u8), confidence: u8 }` → **teste de CI: `size_of::<Edge>() == 16`**.
- `confidence` 0–100: CONTAINS/DEFINES = 100; CALLS tier-1 = 95 (espelha o tier-1 = 0.95 do GitNexus).
- `flags`: bit 0 = `EXPORTED`. Detecção: TS/JS = ancestral `export_statement` (até 4 níveis); Rust = filho `visibility_modifier` (`pub`); Python = nome sem prefixo `_`. Demais bits reservados.

### uid (chave lógica, string interned)

```
Folder:{rel_path}                          Folder:src/core
File:{rel_path}                            File:src/core/graph.ts
{Label}:{rel_path}:{name}@{start_line}     Function:src/core/graph.ts:createGraph@42
```

Divergência deliberada do GitNexus (`#arity`, sem linha): linha garante unicidade barata sem lógica de overloads. A validação-oráculo do SP3 compara **contagens e (nome, arquivo, label)**, não uid byte-a-byte. Revisão do esquema (arity/type-hash) é decisão do SP3.

### Dedupe e determinismo

- Nós: `node_by_uid: HashMap<StrId, NodeId>`; re-inserção do mesmo uid é no-op (mantém o primeiro).
- Arestas: duplicatas permitidas (múltiplos call sites — mesmo default do GitNexus).
- Merge processa arquivos em ordem de `rel_path`; JSONL emite nós por `NodeId` e arestas por ordem de inserção → **duas execuções produzem bytes idênticos** (base dos golden tests), independente de `--threads`.

### JSONL (`--out DIR` → `nodes.jsonl` + `edges.jsonl`)

```json
{"uid":"Function:src/a.ts:foo@10","label":"Function","name":"foo","file":"src/a.ts","lang":"typescript","start":10,"end":18,"exported":true}
{"src":"Function:src/a.ts:bar@20","dst":"Function:src/a.ts:foo@10","type":"CALLS","confidence":95,"reason":"tier-1"}
```

## 6. Linguagens e extração

| Lang | Extensões | Grammar |
|---|---|---|
| Python | `.py` | tree-sitter-python 0.23 |
| TypeScript | `.ts .mts .cts` | tree-sitter-typescript 0.23 (`LANGUAGE_TYPESCRIPT`) |
| TSX | `.tsx` | idem (`LANGUAGE_TSX`) |
| JavaScript | `.js .jsx .mjs .cjs` | tree-sitter-javascript 0.23 |
| Rust | `.rs` | tree-sitter-rust 0.23 |

Capture tags unificadas (conceito portado do GitNexus): `@definition.function|class|method|interface|struct|enum|trait` + `@name`, `@call.name`. Queries compiladas 1× por linguagem em `LazyLock`; parsers por thread via `map_init` do rayon.

Mapeamento de labels com checagem de parent barata: `def` Python dentro de `class_definition` → **Method**; `function_item` Rust dentro de `impl_item` → **Method**; `method_definition` TS/JS → **Method**; arrow function em `variable_declarator` TS/JS → **Function**. Demais diretos (class→Class, interface→Interface, struct→Struct, enum→Enum, trait→Trait).

Chamadas: TS/JS `call_expression` (identifier | member property); Python `call` (identifier | attribute); Rust `call_expression` (identifier | field | scoped name).

## 7. Fluxo e CLI

```
scan → structure → parse (rayon) → build (merge) → [stats | JSONL]
```

1. **scan** — `ignore::WalkBuilder` (respeita `.gitignore` e oculta hidden); filtra extensões suportadas; arquivos > `--max-file-size` (default 1,5 MB) viram skip contado.
2. **structure** — Folder/File + CONTAINS (pastas intermediárias criadas uma vez).
3. **parse** — paralelo; produz `FileFacts`; erros sintáticos não abortam (tree-sitter tolera `ERROR` nodes; arquivo é contado em `files_with_syntax_errors`).
4. **build** — em ordem de `rel_path`: interna strings, cria nós de definição + DEFINES; para cada `CallFact`, caller = definição de menor span contendo a linha (*enclosing span*; sem enclosing → sem aresta, conta `calls_without_enclosing`), callee = definição de mesmo arquivo com nome igual (primeira em ordem de linha se houver várias); sem match → `unresolved_calls++` (vira insumo do SP3).

**Relatório** (terminal; `--json` para CI): arquivos por linguagem, skips com motivo, nós por label, arestas por tipo, `unresolved_calls`, tempo por fase, pico de RSS (`/proc/self/status` VmHWM), `MemStats` do grafo (bytes de nós/arestas/interner/índices).

**Exit codes:** 0 = sucesso (mesmo com skips/erros por-arquivo); 1 = erro de ambiente; 2 = uso incorreto (clap).

## 8. Tratamento de erros

Política: **patologia por-arquivo nunca derruba o analyze** — antítese deliberada do GitNexus, onde arquivo patológico podia matar o processo.

| Situação | Comportamento |
|---|---|
| Não-UTF8 / binário | skip contado (`skipped_non_utf8`) |
| > max-file-size | skip contado (`skipped_too_large`) |
| Erro sintático | processa parcial + conta (`files_with_syntax_errors`) |
| Panic no processamento de 1 arquivo | `catch_unwind` por arquivo → conta (`files_failed`) e segue |
| I/O error por arquivo | conta (`files_failed`) e segue |
| Path inexistente / sem permissão no root / disco cheio no `--out` | erro fatal, exit 1, mensagem acionável |

## 9. Testes e critérios de aceitação

- **TDD por task** (obrigatório no plano): interner (dedupe, unicode, roundtrip, vazio), graph (asserts de `size_of`, dedupe uid, índice por tipo, `MemStats`), build (enclosing span, tier-1, contadores), scan (gitignore, extensões, cap de tamanho).
- **Fixtures golden**: mini-arquivos versionados nas 5 linguagens; `analyze --out` comparado **byte a byte** com JSONL esperado.
- **Smoke/integração**: indexar o próprio cartoengram e `~/apps/community/GitNexus` — sanidade (> 1000 definições no GitNexus, zero panics não capturados).
- **Aceitação SP1** (medida na máquina do usuário, reportada no fechamento):
  - GitNexus (~450k LOC TS): **wall < 10 s**, **pico RSS < 500 MB**;
  - determinismo: duas execuções → JSONL idêntico (`diff` vazio), inclusive variando `--threads`;
  - stress sem crash: zellij, d3, echarts, claude-code.

## 10. Dependências (a pinar no plano)

`tree-sitter 0.25` + `streaming-iterator 0.1`; grammars `0.23` (python/typescript/javascript/rust); `ignore 0.4`; `rayon 1.10`; `hashbrown 0.15`; `clap 4` (derive); `serde 1` + `serde_json 1` (report/JSONL); `anyhow 1`. Edition 2024, MSRV 1.85. Sem dependência de rede em runtime; sem telemetria.

## 11. Riscos específicos do SP1

| Risco | Mitigação |
|---|---|
| Incompatibilidade de ABI entre tree-sitter 0.25 e grammars 0.23 | Grammars dependem de `tree-sitter-language`, não do crate `tree-sitter` — resolução independente; validar no primeiro task do plano |
| Queries com nomes de node errados por versão de grammar | Fixtures golden por linguagem falham imediatamente; queries são testadas isoladas |
| Enclosing-span incorreto em código aninhado | Testes dedicados (funções aninhadas, closures, métodos em classes aninhadas) |
| `catch_unwind` mascarar bugs | Contador `files_failed` visível em todo relatório + log do path com `RUST_LOG=debug` |

## Adendo (2026-07-07, pós-merge)

Decisão de UX do usuário: `analyze` aceita `<PATH>` **opcional com default `.`** (diretório corrente), como no GitNexus. O caso de teste de exit 2 passou a usar flag inválida; novo teste `analyze_defaults_to_cwd` cobre o default.
