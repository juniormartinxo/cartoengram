# SP2 — Persistência LadybugDB: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `cartoengram analyze` persiste o grafo num LadybugDB consultável via Cypher em `<repo>/.cartoengram/` com atomic swap, metadata local, registry global e `cartoengram list`.

**Architecture:** Novo crate `cartoengram-store` (trait `GraphStore` + backend `lbug`): DDL baseline → CSVs RFC 4180 streaming (content por re-leitura) → COPY bulk → close → swap em 3 passos. CLI orquestra persist como fase default pós-`analyze()`; ingest só ganha log de path em `files_failed`.

**Tech Stack:** crate `lbug` (pin exato, definido no Task 1), tempfile, serde_json; resto herdado do SP1.

**Spec:** `docs/superpowers/specs/2026-07-07-sp2-persistencia-ladybugdb-design.md`

## Global Constraints

- Persistência é DEFAULT no `analyze` (sem opt-out); `--out` JSONL permanece como debug.
- Mapeamento (spec §5): `uid`→`id` (PK); `confidence u8 0-100` → `DOUBLE` dividido por 100.0 (95→0.95); `description` sempre vazio no SP2; Folder sem content; File.content = arquivo inteiro; símbolo.content = linhas `start..=end`; re-leitura streaming POR ARQUIVO (nunca o repo inteiro em RAM).
- Fluxo persist (spec §6, ordem obrigatória): limpar `tmp-*` órfãos → criar `tmp-<nonce>` (nonce = `{pid}-{unix_ms}`) → DB+DDL → CSVs → COPY → close → swap (`lbug/`→`lbug.old/`; `tmp`→`lbug/`; remove `.old`) → `cartoengram.json` → registry upsert → cortesia `.gitignore`.
- Falha antes do swap NUNCA toca o índice existente (spec §7). Registry corrompido → recria com aviso em stderr, jamais apaga silenciosamente.
- Registry em `${CARTOENGRAM_HOME:-~/.cartoengram}/registry.json` (env override é o gancho de teste).
- `lastCommit` via subprocess `git rev-parse HEAD` (repo sem git → `None`/`null`).
- CSVs removidos após COPY bem-sucedido; `csv_bytes`/`db_bytes` reportados.
- `--json` ganha chaves top-level `persist_ms` e `db` (não altera `AnalyzeReport` do ingest).
- TDD binding: RED executado no momento natural e capturado VERBATIM via `tee` (incluindo a linha final `error: could not compile`), depois GREEN. Relatório sem transcript real é rejeitado.
- **Builds longos:** o primeiro build do `lbug` compila o core C++ (20-40+ min) e EXCEDE o timeout padrão de Bash. Rode builds/testes que envolvam o store com Bash `run_in_background` e aguarde a conclusão; nunca declare falha por timeout de foreground.
- Commits frequentes, mensagens convencionais.

---

### Task 1: Spike lbug — crate store + validação fail-fast da API

**Files:**
- Modify: `Cargo.toml` (raiz: member `crates/store` + workspace dep `cartoengram-store`)
- Create: `crates/store/Cargo.toml`
- Create: `crates/store/src/lib.rs`
- Create: `crates/store/tests/spike.rs`

**Interfaces:**
- Consumes: nada do workspace (spike puro do crate `lbug`).
- Produces: dependência `lbug` pinada e compilando; conhecimento validado: criar DB em path, DDL NODE/REL TABLE, COPY FROM csv, query com contagem. Assinaturas exatas do lbug registradas no relatório (elas alimentam os Tasks 2/5).

- [ ] **Step 1: Manifests + pin do lbug**

Raiz `Cargo.toml`: `members = [..., "crates/store"]` e em `[workspace.dependencies]` adicionar `cartoengram-store = { path = "crates/store" }`.

Rodar `cargo add lbug -p cartoengram-store 2>&1 | grep Adding` após criar o manifesto abaixo, e ENTÃO trocar o range pela versão exata com `=` (ex.: `lbug = "=0.18.1"` — a versão real é a que o cargo add resolver; registre-a no relatório).

`crates/store/Cargo.toml`:

```toml
[package]
name = "cartoengram-store"
description = "Persistência do grafo: trait GraphStore + backend LadybugDB (lbug)"
version.workspace = true
edition.workspace = true
rust-version.workspace = true

[dependencies]
cartoengram-graph = { workspace = true }
anyhow = { workspace = true }
serde = { workspace = true }
serde_json = { workspace = true }
lbug = "*"   # substituir por pin exato "=X.Y.Z" no Step 1

[dev-dependencies]
tempfile = { workspace = true }
```

`crates/store/src/lib.rs` (inicial):

```rust
//! Persistência do grafo de conhecimento: trait GraphStore + backend LadybugDB.

// mod schema;      // Task 2
// mod csv;         // Task 3
// mod meta;        // Task 4
// mod registry;    // Task 4
// mod lbug_store;  // Task 5
```

- [ ] **Step 2: Escrever o teste-spike (falhando por dependência não compilada)**

`crates/store/tests/spike.rs` completo:

```rust
//! Spike fail-fast (spec §9): valida build do lbug + API create/DDL/COPY/query
//! numa DB de brinquedo. Se este teste passa, a API assumida pelos Tasks 2-5 vale.

use lbug::{Connection, Database, SystemConfig};

#[test]
fn lbug_create_ddl_copy_query_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("toy");
    let csv_path = dir.path().join("users.csv");
    std::fs::write(&csv_path, "\"u1\",\"Ada\"\n\"u2\",\"Grace, \"\"a\"\"\"\n").unwrap();

    let db = Database::new(&db_path, SystemConfig::default()).unwrap();
    let conn = Connection::new(&db).unwrap();
    conn.query("CREATE NODE TABLE User (id STRING, name STRING, PRIMARY KEY (id))")
        .unwrap();
    conn.query("CREATE REL TABLE Knows (FROM User TO User, since INT64)")
        .unwrap();
    conn.query(&format!("COPY User FROM '{}'", csv_path.display()))
        .unwrap();

    let result = conn.query("MATCH (u:User) RETURN COUNT(*)").unwrap();
    let mut rows = 0u64;
    for row in result {
        // Primeira coluna da primeira linha = contagem.
        let v = format!("{:?}", row[0]);
        assert!(v.contains('2'), "esperava COUNT 2, veio {v}");
        rows += 1;
    }
    assert_eq!(rows, 1);

    // RFC 4180: aspas duplicadas dentro de campo devem sobreviver ao roundtrip.
    let result = conn
        .query("MATCH (u:User {id: 'u2'}) RETURN u.name")
        .unwrap();
    for row in result {
        let v = format!("{:?}", row[0]);
        assert!(v.contains("Grace"), "content com aspas não sobreviveu: {v}");
    }
}
```

- [ ] **Step 3: RED — rodar em background (build C++ longo) e capturar**

Run (Bash em background, aguardar): `cargo test -p cartoengram-store --test spike 2>&1 | tee /tmp/task1-red.txt | tail -5`
Expected na PRIMEIRA execução: ou (a) erro de compilação se a API assumida divergir (ajustar o teste à API real do docs.rs/lbug e REGISTRAR cada ajuste no relatório — isso é o propósito do spike), ou (b) compilação longa seguida de PASS. Se PASS direto, o "RED" deste task é a fase de ajuste de API; registre o que precisou mudar. Se nada mudou, registre "API conforme docs, passe direto" com o transcript.

- [ ] **Step 4: GREEN + registrar assinaturas**

Run: `cargo test -p cartoengram-store --test spike 2>&1 | tee /tmp/task1-green.txt | tail -5`
Expected: `test result: ok. 1 passed`
No relatório: versão exata pinada; assinaturas reais usadas (`Database::new`, `Connection::new`, `query`, iteração de resultado — tipo do row/value); tempo do primeiro build.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml Cargo.lock crates/store
git commit -m "feat(store): spike lbug — crate store com API validada (create/DDL/COPY/query)"
```

---

### Task 2: schema.rs — DDL baseline

**Files:**
- Create: `crates/store/src/schema.rs`
- Modify: `crates/store/src/lib.rs` (descomentar `mod schema;` + `pub use schema::{all_ddl, rel_pairs_for, NODE_TABLE_DDL, REL_TABLE_DDL};`)

**Interfaces:**
- Consumes: `NodeLabel` (cartoengram-graph); API lbug validada no Task 1.
- Produces:
  - `pub const NODE_TABLE_DDL: &[(&str, &str)]` — (nome da tabela, DDL) para as 31 tabelas baseline (File, Folder, Function, Class, Interface, Method, Constructor, CodeElement, Struct, Enum, Macro, Typedef, Union, Namespace, Trait, Impl, TypeAlias, Const, Static, Variable, Property, Record, Delegate, Annotation, Template, Module, Community, Process, Route, Tool, Section) com colunas conforme spec §5.
  - `pub const REL_TABLE_DDL: &str` — `CREATE REL TABLE CodeRelation (FROM ... TO ..., type STRING, confidence DOUBLE, reason STRING, step INT64)` com os pares FROM/TO do baseline.
  - `pub fn all_ddl() -> impl Iterator<Item = &'static str>` — node DDLs + rel DDL, na ordem.
  - `pub fn table_for_label(label: NodeLabel) -> Option<&'static str>` — nome da tabela para cada label emitível (None para Project/Package/Decorator/Import/Type/BasicBlock).

- [ ] **Step 1: Teste (falhando)** — final de `schema.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use cartoengram_graph::NodeLabel;
    use lbug::{Connection, Database, SystemConfig};

    #[test]
    fn ddl_executes_on_fresh_db() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().join("ddl"), SystemConfig::default()).unwrap();
        let conn = Connection::new(&db).unwrap();
        for ddl in all_ddl() {
            conn.query(ddl)
                .unwrap_or_else(|e| panic!("DDL rejeitado pelo engine: {e}\n{ddl}"));
        }
    }

    #[test]
    fn label_table_mapping() {
        assert_eq!(table_for_label(NodeLabel::Function), Some("Function"));
        assert_eq!(table_for_label(NodeLabel::File), Some("File"));
        assert_eq!(table_for_label(NodeLabel::Struct), Some("Struct"));
        assert_eq!(table_for_label(NodeLabel::BasicBlock), None);
        assert_eq!(table_for_label(NodeLabel::Import), None);
    }

    #[test]
    fn baseline_has_31_node_tables() {
        assert_eq!(NODE_TABLE_DDL.len(), 31);
    }
}
```

- [ ] **Step 2: RED** — `cargo test -p cartoengram-store schema 2>&1 | tee /tmp/task2-red.txt | tail -20` (erro de compilação; capturar linha final).

- [ ] **Step 3: Implementar** — topo de `schema.rs`. Padrões de coluna (spec §5):

```rust
use cartoengram_graph::NodeLabel;

// Tabelas com isExported (símbolos TS/JS-like do baseline):
const SYMBOL_COLS: &str =
    "id STRING, name STRING, filePath STRING, startLine INT64, endLine INT64, \
     isExported BOOLEAN, content STRING, description STRING, PRIMARY KEY (id)";
// Tabelas multi-linguagem sem isExported:
const CODE_ELEMENT_COLS: &str =
    "id STRING, name STRING, filePath STRING, startLine INT64, endLine INT64, \
     content STRING, description STRING, PRIMARY KEY (id)";

// concat! não aceita const &str — DDLs são montados uma vez em LazyLock:
pub static NODE_TABLE_DDL: LazyLock<Vec<(&'static str, String)>> = LazyLock::new(|| {
    let t = |name: &'static str, cols: &str| {
        (name, format!("CREATE NODE TABLE `{name}` ({cols})"))
    };
    vec![
        t("File", "id STRING, name STRING, filePath STRING, content STRING, PRIMARY KEY (id)"),
        t("Folder", "id STRING, name STRING, filePath STRING, PRIMARY KEY (id)"),
        // ... demais 29 tabelas conforme a lista da interface, usando SYMBOL_COLS /
        // CODE_ELEMENT_COLS / literais próprios (Method, Property, Community, Process)
    ]
});
```

(`all_ddl()` itera `NODE_TABLE_DDL.iter().map(|(_, d)| d.as_str())` encadeado com `REL_TABLE_DDL.as_str()`; o teste usa `NODE_TABLE_DDL.len()`.)

`NODE_TABLE_DDL`: File (`id, name, filePath, content, PK`), Folder (`id, name, filePath, PK`), Function/Class/Interface/CodeElement com `SYMBOL_COLS`, Method com `SYMBOL_COLS` + `parameterCount INT32, returnType STRING` (DDL literal próprio), Constructor com `SYMBOL_COLS`, os 15 multi-linguagem (Struct, Enum, Macro, Typedef, Union, Namespace, Trait, Impl, TypeAlias, Const, Static, Variable, Record, Delegate, Annotation, Template, Module, Section) com `CODE_ELEMENT_COLS`, Property com `CODE_ELEMENT_COLS` + `declaredType STRING` (literal próprio), Community e Process com as colunas do baseline (spec §5), Route e Tool com `CODE_ELEMENT_COLS`. Total 31.

`REL_TABLE_DDL`: pares FROM/TO — gerar por produto controlado: `File→{File,Folder,todas as tabelas de símbolo}`, `Folder→{Folder,File}`, `{Function,Class,Interface,Method,Constructor,CodeElement,Struct,Enum,Trait,Impl,...símbolos}→{mesmos símbolos}` (chamadas/heranças), `Community→símbolos`, `Process→símbolos`, `{Route,Tool}→símbolos`, `símbolos→{Route,Tool}`. Construir a string com `once_cell`-style `LazyLock<String>`? NÃO — manter `const` não é possível com produto; usar `pub static REL_TABLE_DDL: LazyLock<String>` e ajustar o teste/`all_ddl` para `&str` via `.as_str()`. (Nota de implementação: `all_ddl()` retorna `impl Iterator<Item = &'static str>` usando `NODE_TABLE_DDL.iter().map(|(_, d)| *d).chain(std::iter::once(REL_TABLE_DDL.as_str()))`.)

`table_for_label`: match exaustivo — labels emitíveis → `Some(nome)`; `Project | Package | Decorator | Import | Type | BasicBlock` → `None`.

- [ ] **Step 4: GREEN** — `cargo test -p cartoengram-store 2>&1 | tee /tmp/task2-green.txt | tail -5` (expected: 4 passed — spike + 3).

- [ ] **Step 5: Commit** — `git commit -m "feat(store): DDL baseline — 31 tabelas de nó + CodeRelation com pares FROM/TO"`

---

### Task 3: csv.rs — writers RFC 4180 com content

**Files:**
- Create: `crates/store/src/csv.rs`
- Modify: `crates/store/src/lib.rs` (`mod csv;` + `pub use csv::{write_all_csvs, CsvOutput};`)

**Interfaces:**
- Consumes: `KnowledgeGraph`, `Node`, `Edge`, `NodeLabel`, `EdgeType`, `FLAG_EXPORTED`, `schema::table_for_label`.
- Produces:
  - `pub struct CsvOutput { pub node_csvs: Vec<(String, PathBuf, u64)>, pub rel_csvs: Vec<(String, String, PathBuf, u64)>, pub csv_bytes: u64 }` — (tabela, path, linhas) e (from, to, path, linhas).
  - `pub fn write_all_csvs(graph: &KnowledgeGraph, repo_root: &Path, out_dir: &Path) -> anyhow::Result<CsvOutput>`
  - Interno testável: `pub(crate) fn csv_field(s: &str) -> String` (RFC 4180: sempre entre aspas, `"`→`""`); `pub(crate) fn slice_lines(source: &str, start: u32, end: u32) -> &str`.

Comportamento: agrupa nós por tabela (via `table_for_label`; label sem tabela → `panic!` com uid, spec §5); re-leitura de content POR ARQUIVO em ordem de `rel_path` (um `read_to_string` por File; nós de símbolo do mesmo arquivo fatiados do mesmo buffer; arquivo ilegível → content vazio + aviso stderr — o índice não pode falhar por um arquivo que sumiu entre parse e persist); Folder sem content; colunas na ordem exata do DDL; arestas roteadas por par (tabela do source, tabela do target) com `confidence as f64 / 100.0` formatado com 2 casas (`0.95`, `1.00`); `step` vazio.

- [ ] **Step 1: Testes (falhando)** — final de `csv.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_field_escapes_rfc4180() {
        assert_eq!(csv_field("plain"), "\"plain\"");
        assert_eq!(csv_field("a\"b"), "\"a\"\"b\"");
        assert_eq!(csv_field("a,b\nc"), "\"a,b\nc\"");
        assert_eq!(csv_field("çãó"), "\"çãó\"");
    }

    #[test]
    fn slice_lines_is_inclusive_1_based() {
        let src = "l1\nl2\nl3\nl4\n";
        assert_eq!(slice_lines(src, 2, 3), "l2\nl3");
        assert_eq!(slice_lines(src, 1, 1), "l1");
        assert_eq!(slice_lines(src, 4, 99), "l4"); // end além do arquivo satura
    }

    #[test]
    fn write_all_csvs_routes_tables_pairs_and_confidence() {
        use cartoengram_graph::{Edge, EdgeType, KnowledgeGraph, Node, NodeLabel, FLAG_EXPORTED};
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::write(repo.join("a.py"), "def top():\n    return 1\n").unwrap();

        let mut g = KnowledgeGraph::new();
        let mk = |g: &mut KnowledgeGraph, uid: &str, name: &str, file: &str, label, s, e, fl| {
            let uid = g.intern(uid);
            let name = g.intern(name);
            let file = g.intern(file);
            let lang = g.intern("python");
            g.add_node(Node { uid, name, file, lang, start_line: s, end_line: e, label, flags: fl })
        };
        let f = mk(&mut g, "File:a.py", "a.py", "a.py", NodeLabel::File, 0, 0, 0);
        let t = mk(&mut g, "Function:a.py:top@1", "top", "a.py", NodeLabel::Function, 1, 2, FLAG_EXPORTED);
        let r = g.intern("parse");
        g.add_edge(Edge { source: f, target: t, reason: r, ty: EdgeType::Defines, confidence: 100 });
        let r2 = g.intern("tier-1");
        g.add_edge(Edge { source: t, target: t, reason: r2, ty: EdgeType::Calls, confidence: 95 });

        let out = dir.path().join("csv");
        std::fs::create_dir_all(&out).unwrap();
        let res = write_all_csvs(&g, &repo, &out).unwrap();

        let file_csv = std::fs::read_to_string(&res.node_csvs.iter().find(|(t, ..)| t == "File").unwrap().1).unwrap();
        assert!(file_csv.contains("\"def top():\n    return 1\n\""), "File.content = arquivo inteiro");
        let fun_csv = std::fs::read_to_string(&res.node_csvs.iter().find(|(t, ..)| t == "Function").unwrap().1).unwrap();
        assert!(fun_csv.contains("\"def top():\n    return 1\""), "símbolo = span 1..=2");
        assert!(fun_csv.contains("\"true\"") || fun_csv.contains("true"), "isExported");

        let pair = res.rel_csvs.iter().find(|(f2, t2, ..)| f2 == "Function" && t2 == "Function").unwrap();
        let rel_csv = std::fs::read_to_string(&pair.2).unwrap();
        assert!(rel_csv.contains("0.95"), "confidence 95 → 0.95");
        let pair_ff = res.rel_csvs.iter().find(|(f2, t2, ..)| f2 == "File" && t2 == "Function").unwrap();
        assert!(std::fs::read_to_string(&pair_ff.2).unwrap().contains("1.00"));
        assert!(res.csv_bytes > 0);
    }
}
```

- [ ] **Step 2: RED** — `cargo test -p cartoengram-store csv 2>&1 | tee /tmp/task3-red.txt | tail -20`.

- [ ] **Step 3: Implementar** — pontos-chave:

```rust
pub(crate) fn csv_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        if c == '"' { out.push('"'); }
        out.push(c);
    }
    out.push('"');
    out
}

pub(crate) fn slice_lines(source: &str, start: u32, end: u32) -> &str {
    let mut begin = None;
    let mut finish = source.len();
    let mut line = 1u32;
    let mut pos = 0usize;
    for seg in source.split_inclusive('\n') {
        if line == start { begin = Some(pos); }
        if line == end { finish = pos + seg.trim_end_matches('\n').len(); break; }
        pos += seg.len();
        line += 1;
    }
    let begin = begin.unwrap_or(0);
    source[begin..finish.min(source.len()).max(begin)].trim_end_matches('\n')
}
```

(O `trim_end_matches` cobre a saturação `end > última linha`: o span nunca carrega o `\n` final — consistente com o caminho do `break`, que também exclui o `\n` da última linha do span.)

`write_all_csvs`: 1º passo — indexar nós por arquivo (`Vec<Vec<usize>>` paralelo a `graph.nodes()` agrupado por `node.file`); 2º — para cada rel_path em ordem: `read_to_string` (erro → aviso stderr + content vazio), escrever a linha do nó File e as linhas dos símbolos daquele arquivo nos writers `BufWriter` da sua tabela (abertos lazy por tabela; colunas na ordem do DDL: Method ganha `parameterCount`/`returnType` vazios; boolean como `true`/`false`); Folder/Community/etc. sem arquivo → content vazio, emitidos num passe inicial. 3º — arestas: para cada `Edge`, tabela de source/target via label do nó; writer lazy por par; linha `id_src, id_dst, type, confidence(2 casas), reason, step(vazio)`. Fechar/flush tudo; somar bytes.

- [ ] **Step 4: GREEN** — `cargo test -p cartoengram-store 2>&1 | tee /tmp/task3-green.txt | tail -5` (expected: 7 passed).

- [ ] **Step 5: Commit** — `git commit -m "feat(store): CSVs RFC 4180 com content streaming e roteamento por tabela/par"`

---

### Task 4: meta.rs + registry.rs

**Files:**
- Create: `crates/store/src/meta.rs`
- Create: `crates/store/src/registry.rs`
- Modify: `crates/store/src/lib.rs` (`mod meta; mod registry;` + `pub use meta::{git_head, write_meta, IndexMeta, IndexStats}; pub use registry::{list_repos, upsert_repo, RegistryEntry};`)

**Interfaces:**
- Produces:
  - `IndexStats { pub files: u64, pub nodes: u64, pub edges: u64 }` (Serialize/Deserialize/Clone)
  - `IndexMeta { pub name: String, pub path: String, pub last_commit: Option<String>, pub indexed_at: String, pub stats: IndexStats }` (Serialize/Deserialize; serde rename_all = "camelCase")
  - `pub fn git_head(repo: &Path) -> Option<String>` — subprocess `git rev-parse HEAD`, trim; qualquer falha → None.
  - `pub fn write_meta(dir: &Path, meta: &IndexMeta) -> anyhow::Result<()>` — grava `<dir>/cartoengram.json` (pretty).
  - `pub fn registry_dir() -> PathBuf` — `$CARTOENGRAM_HOME` ou `~/.cartoengram` (via `std::env::var_os("HOME")`).
  - `pub fn upsert_repo(dir: &Path, entry: RegistryEntry) -> anyhow::Result<()>` — lê `registry.json` (array; corrompido → aviso stderr + recomeça de `[]`), substitui entrada de mesmo `path` ou insere, ordena por `name`, grava atômico (write tmp + rename).
  - `pub fn list_repos(dir: &Path) -> anyhow::Result<Vec<RegistryEntry>>`
  - `RegistryEntry` = mesmos campos de `IndexMeta` (alias de tipo ou struct própria idêntica — usar `pub type RegistryEntry = IndexMeta;`).
- `indexed_at`: ISO-8601 UTC simples sem dependência nova: formatar de `std::time::SystemTime` via segundos epoch → `chrono`? NÃO adicionar chrono: gravar epoch millis como string decimal É divergência do oráculo mas aceitável (sucessor independente) — DECISÃO: `indexed_at` = string RFC3339 gerada manualmente de epoch (função `fn iso8601_utc_now() -> String` com aritmética de calendário civil, ~20 linhas, testada).

- [ ] **Step 1: Testes (falhando)** — em `registry.rs` (cobrem meta também):

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::meta::{git_head, iso8601_utc_now, write_meta, IndexMeta, IndexStats};

    fn entry(name: &str, path: &str) -> IndexMeta {
        IndexMeta {
            name: name.into(),
            path: path.into(),
            last_commit: Some("abc123".into()),
            indexed_at: iso8601_utc_now(),
            stats: IndexStats { files: 1, nodes: 2, edges: 3 },
        }
    }

    #[test]
    fn upsert_is_idempotent_by_path_and_sorted() {
        let dir = tempfile::tempdir().unwrap();
        upsert_repo(dir.path(), entry("bbb", "/x/bbb")).unwrap();
        upsert_repo(dir.path(), entry("aaa", "/x/aaa")).unwrap();
        upsert_repo(dir.path(), entry("bbb2", "/x/bbb")).unwrap(); // mesmo path substitui
        let l = list_repos(dir.path()).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].name, "aaa");
        assert_eq!(l[1].name, "bbb2");
    }

    #[test]
    fn corrupt_registry_recovers_with_warning_not_wipe() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("registry.json"), "{ not json !!").unwrap();
        upsert_repo(dir.path(), entry("a", "/a")).unwrap();
        assert_eq!(list_repos(dir.path()).unwrap().len(), 1);
    }

    #[test]
    fn meta_roundtrip_and_iso_format() {
        let dir = tempfile::tempdir().unwrap();
        let m = entry("n", "/p");
        write_meta(dir.path(), &m).unwrap();
        let raw = std::fs::read_to_string(dir.path().join("cartoengram.json")).unwrap();
        assert!(raw.contains("\"lastCommit\""), "camelCase");
        let iso = iso8601_utc_now();
        assert!(iso.len() == 20 && iso.ends_with('Z') && iso.contains('T'), "{iso}");
    }

    #[test]
    fn git_head_none_outside_repo() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(git_head(dir.path()), None);
    }
}
```

- [ ] **Step 2: RED** — `cargo test -p cartoengram-store registry 2>&1 | tee /tmp/task4-red.txt | tail -20`.

- [ ] **Step 3: Implementar** — `iso8601_utc_now`: dias desde epoch → algoritmo de calendário civil (Howard Hinnant `civil_from_days`, ~15 linhas) → `YYYY-MM-DDTHH:MM:SSZ`; `git_head`: `std::process::Command::new("git").args(["rev-parse","HEAD"]).current_dir(repo).output()` → sucesso && stdout não-vazio → Some(trim); upsert com escrita atômica (tmp + rename no mesmo dir).

- [ ] **Step 4: GREEN** — `cargo test -p cartoengram-store 2>&1 | tee /tmp/task4-green.txt | tail -5` (expected: 11 passed).

- [ ] **Step 5: Commit** — `git commit -m "feat(store): metadata cartoengram.json e registry global com upsert atômico"`

---

### Task 5: lbug_store.rs — GraphStore + persist + swap

**Files:**
- Create: `crates/store/src/lbug_store.rs`
- Modify: `crates/store/src/lib.rs` (`mod lbug_store;` + `pub use lbug_store::{persist, PersistContext, PersistStats};`)

**Interfaces:**
- Produces:
  - `PersistContext { pub repo_root: PathBuf, pub dest_dir: PathBuf /* .cartoengram */, pub repo_name: String, pub last_commit: Option<String>, pub registry_dir: PathBuf /* CLI resolve via env; testes injetam tempdir — sem env::set_var na lib */, pub fail_before_swap: bool /* test-only, doc(hidden) */ }`
  - `PersistStats { pub nodes_copied: u64, pub edges_copied: u64, pub db_bytes: u64, pub csv_bytes: u64 }` (Serialize)
  - `pub fn persist(graph: &KnowledgeGraph, ctx: &PersistContext) -> anyhow::Result<PersistStats>` — fluxo spec §6 completo: limpa `tmp-*` órfãos; `tmp-<pid>-<millis>`; DB+DDL (via `schema::all_ddl`); `csv::write_all_csvs` num subdir `csv/` do tmp; COPY por tabela/par (`COPY \`T\` FROM 'path'`); remove `csv/`; **close do DB (drop explícito) ANTES do swap**; se `fail_before_swap` → `bail!` (gancho de teste); swap 3 passos; `write_meta`; `upsert_repo(registry_dir(), ...)`.
  - `db_bytes` = soma recursiva do dir `lbug/` final.

- [ ] **Step 1: Teste de integração (falhando)** — `crates/store/tests/persist.rs` completo:

```rust
use cartoengram_ingest::{analyze, AnalyzeOptions};
use cartoengram_store::{persist, PersistContext};
use lbug::{Connection, Database, SystemConfig};
use std::path::Path;

fn fixture() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

fn ctx(dest: &Path, registry: &Path) -> PersistContext {
    PersistContext {
        repo_root: fixture(),
        dest_dir: dest.to_path_buf(),
        repo_name: "fixture".into(),
        last_commit: None,
        registry_dir: registry.to_path_buf(),
        fail_before_swap: false,
    }
}

fn count(conn: &Connection, q: &str) -> String {
    let result = conn.query(q).unwrap();
    let mut out = String::new();
    for row in result {
        out = format!("{:?}", row[0]);
        break;
    }
    out
}

#[test]
fn persist_roundtrip_counts_calls_and_content() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();

    let (graph, report) = analyze(&fixture(), &AnalyzeOptions::default()).unwrap();
    let dest = tmp.path().join(".cartoengram");
    let stats = persist(&graph, &ctx(&dest, home.path())).unwrap();
    assert_eq!(stats.nodes_copied as usize, graph.node_count());
    assert_eq!(stats.edges_copied as usize, graph.edge_count());
    assert!(stats.db_bytes > 0);

    let db = Database::new(dest.join("lbug"), SystemConfig::default()).unwrap();
    let conn = Connection::new(&db).unwrap();
    let files = report.nodes_by_label.iter().find(|(l, _)| l == "File").unwrap().1;
    assert!(count(&conn, "MATCH (f:File) RETURN COUNT(*)").contains(&files.to_string()));
    let call = count(
        &conn,
        "MATCH (a:Function {name:'top'})-[r:CodeRelation {type:'CALLS'}]->(b) RETURN b.name",
    );
    assert!(call.contains("helper"), "CALLS top→helper: {call}");
    let conf = count(
        &conn,
        "MATCH (a:Function {name:'top'})-[r:CodeRelation {type:'CALLS'}]->(b) RETURN r.confidence",
    );
    assert!(conf.contains("0.95"), "confidence: {conf}");
    let content = count(&conn, "MATCH (f:Function {name:'helper'}) RETURN f.content");
    assert!(content.contains("def helper"), "content do span: {content}");
    // registry recebeu upsert
    let reg = cartoengram_store::list_repos(home.path()).unwrap();
    assert_eq!(reg.len(), 1);
    assert_eq!(reg[0].name, "fixture");
}

#[test]
fn failed_persist_preserves_previous_index() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let dest = tmp.path().join(".cartoengram");
    let (graph, _) = analyze(&fixture(), &AnalyzeOptions::default()).unwrap();

    persist(&graph, &ctx(&dest, home.path())).unwrap(); // índice bom
    let mut bad = ctx(&dest, home.path());
    bad.fail_before_swap = true;
    assert!(persist(&graph, &bad).is_err()); // falha ANTES do swap

    // índice anterior segue consultável e tmp órfão não vaza para lbug/
    let db = Database::new(dest.join("lbug"), SystemConfig::default()).unwrap();
    let conn = Connection::new(&db).unwrap();
    assert!(count(&conn, "MATCH (f:File) RETURN COUNT(*)").contains('5'));

    persist(&graph, &ctx(&dest, home.path())).unwrap(); // re-persist limpa órfãos e substitui
}
```

Adicionar em `crates/store/Cargo.toml` `[dev-dependencies]`: `cartoengram-ingest = { workspace = true }`.

- [ ] **Step 2: RED** — background: `cargo test -p cartoengram-store --test persist 2>&1 | tee /tmp/task5-red.txt | tail -20`.

- [ ] **Step 3: Implementar** `lbug_store.rs` conforme interface acima. Pontos críticos: `drop(conn); drop(db);` explícitos antes do swap; swap com `std::fs::rename` (mesmo filesystem por construção); órfãos: `read_dir(dest)` removendo entradas `tmp-*`; COPY usa caminhos absolutos com `display()`.

- [ ] **Step 4: GREEN** — background: `cargo test -p cartoengram-store 2>&1 | tee /tmp/task5-green.txt | tail -6` (expected: 13 passed no store).

- [ ] **Step 5: Commit** — `git commit -m "feat(store): persist com COPY bulk, atomic swap e proteção do índice anterior"`

---

### Task 6: CLI — persist default, `list`, log de files_failed

**Files:**
- Modify: `crates/cli/Cargo.toml` (dep `cartoengram-store`)
- Modify: `crates/cli/src/main.rs`
- Modify: `crates/ingest/src/parse.rs` (log de rel_path em Failed)
- Create: `crates/cli/tests/persist_cli.rs`

**Interfaces:**
- `analyze`: após `analyze()`, monta `PersistContext { repo_root: path canonicalizado, dest_dir: <path>/.cartoengram, repo_name: file_name do root, last_commit: git_head(root) }`, chama `persist`, cronometra; imprime `persist=<ms>` na linha de tempos, bloco `db:` no texto e chaves `persist_ms`/`db` no `--json`; cortesia `.gitignore` (append `".cartoengram/"` se o arquivo existe e não contém).
- `list`: lê `list_repos(registry_dir())`, imprime `name  path  lastCommit(7)  files/nodes/edges  indexedAt` alinhados; vazio → mensagem amigável.
- `parse.rs`: `FileResult::Failed` ganha o rel_path: `eprintln!("cartoengram: falha ao processar {}", file.rel_path);` no ponto de tally (mover o rel_path para a variante: `Failed(String)`).

- [ ] **Step 1: Testes (falhando)** — `crates/cli/tests/persist_cli.rs`:

```rust
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_cartoengram"))
}

#[test]
fn analyze_persists_by_default_and_reports_db() {
    let repo = tempfile::tempdir().unwrap();
    // copia a fixture para um tempdir (não sujar a fixture com .cartoengram/)
    for f in ["a.py", "lib.ts", "comp.tsx", "app.js", "main.rs"] {
        std::fs::copy(fixture().join(f), repo.path().join(f)).unwrap();
    }
    let home = tempfile::tempdir().unwrap();
    let out = bin()
        .env("CARTOENGRAM_HOME", home.path())
        .arg("analyze")
        .arg(repo.path())
        .arg("--json")
        .output()
        .unwrap();
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["persist_ms"].as_u64().is_some());
    assert!(v["db"]["nodes_copied"].as_u64().unwrap() > 0);
    assert!(repo.path().join(".cartoengram/lbug").is_dir());
    assert!(repo.path().join(".cartoengram/cartoengram.json").is_file());

    // list mostra o repo
    let l = bin().env("CARTOENGRAM_HOME", home.path()).arg("list").output().unwrap();
    assert!(l.status.success());
    let stdout = String::from_utf8_lossy(&l.stdout);
    assert!(stdout.contains(&repo.path().file_name().unwrap().to_string_lossy().to_string()));
}

#[test]
fn gitignore_courtesy_appends_once() {
    let repo = tempfile::tempdir().unwrap();
    std::fs::copy(fixture().join("a.py"), repo.path().join("a.py")).unwrap();
    std::fs::write(repo.path().join(".gitignore"), "target/\n").unwrap();
    let home = tempfile::tempdir().unwrap();
    for _ in 0..2 {
        assert!(bin()
            .env("CARTOENGRAM_HOME", home.path())
            .arg("analyze")
            .arg(repo.path())
            .status()
            .unwrap()
            .success());
    }
    let gi = std::fs::read_to_string(repo.path().join(".gitignore")).unwrap();
    assert_eq!(gi.matches(".cartoengram/").count(), 1, "append idempotente");
}
```

- [ ] **Step 2: RED** — background: `cargo test -p cartoengram-cli --test persist_cli 2>&1 | tee /tmp/task6-red.txt | tail -20`.

- [ ] **Step 3: Implementar** — CLI + `parse.rs` conforme interface. `registry_dir()` já honra `CARTOENGRAM_HOME`. Nenhuma mudança nos testes existentes do CLI (eles continuam passando: persist na fixture original NÃO ocorre nos testes antigos porque... ATENÇÃO: ocorre sim — `analyze_json_reports_counts` roda na fixture real e agora criaria `.cartoengram/` dentro de `crates/ingest/tests/fixture/`! Ajuste obrigatório neste task: os 3 testes antigos que usam `fixture()` passam a copiar a fixture para tempdir (mesmo helper `copy_fixture() -> TempDir` movido para um `mod util` compartilhado no arquivo) e a definir `CARTOENGRAM_HOME` para um tempdir. O golden test do ingest NÃO muda (usa a lib, não o CLI). Adicionar `.cartoengram/` ao `.gitignore` RAIZ do cartoengram também, por segurança.)

- [ ] **Step 4: GREEN** — background: `cargo test 2>&1 | tee /tmp/task6-green.txt | grep -E 'test result'` (expected: todas as seções ok; cli agora 7 testes).

- [ ] **Step 5: Commit** — `git commit -m "feat(cli): persist default no analyze, comando list e log de files_failed"`

---

### Task 7: Aceitação SP2

**Files:**
- Create: `docs/superpowers/specs/2026-07-07-sp2-aceitacao.md`

Sem código novo. Pré-condição: Tasks 1-6 concluídos, tree limpa.

- [ ] **Step 1:** `cargo build --release` (background).
- [ ] **Step 2:** `/usr/bin/time -v ./target/release/cartoengram analyze ~/apps/community/GitNexus --json > /tmp/sp2-gitnexus.json 2>/tmp/sp2-time.txt` — registrar: wall total, `persist_ms`, pico RSS (time -v), `du -sh ~/apps/community/GitNexus/.cartoengram`. Critérios: persist < 10 s; RSS < 500 MB.
- [ ] **Step 3:** 3 queries Cypher manuais documentadas (via teste-ad-hoc ou pequeno exemplo com o crate lbug): contagem de Functions, um caminho CALLS, content de um símbolo conhecido. Colar query + resultado no doc.
- [ ] **Step 4:** `cartoengram list` mostrando o GitNexus; segundo `analyze` no GitNexus (re-persist/swap em índice quente) sem erro.
- [ ] **Step 5:** Doc de resultados (máquina, commit, números, PASS/FAIL por critério; honestidade: FAIL é FAIL) + `git commit -m "docs(sp2): resultados de aceitação"`.

---

## Self-Review (executado na escrita do plano)

1. **Spec coverage:** §2 decisões → Tasks 5/6 (default, content, registry, COPY); §4 arquitetura → Tasks 1-5; §5 schema/mapeamento → Tasks 2/3; §6 fluxo/swap → Task 5; §7 erros → Tasks 4 (registry corrompido), 5 (fail_before_swap preserva índice), 6 (log files_failed); §8 testes/aceitação → Tasks 5/6/7; §9 riscos → Task 1 (spike fail-fast), Global Constraints (builds em background).
2. **Placeholder scan:** o pin `lbug = "*"` é resolvido obrigatoriamente no Task 1 Step 1 (instrução explícita); API do lbug pode divergir dos docs — o spike existe para isso e os Tasks 2-5 declaram consumir "a API validada no Task 1"; sem outros TBDs.
3. **Type consistency:** `PersistContext`/`PersistStats`/`IndexMeta`/`CsvOutput` usados com os mesmos campos nos Tasks 4-6; `table_for_label` (Task 2) consumido no Task 3; `fail_before_swap` declarado no Task 5 e usado no teste do mesmo task; colisão detectada e resolvida no próprio plano: testes antigos do CLI sujariam a fixture com `.cartoengram/` — Task 6 Step 3 os migra para cópia em tempdir.
