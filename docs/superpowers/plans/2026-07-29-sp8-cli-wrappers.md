# SP8 — CLI wrappers das tools MCP núcleo: Plano de execução

> **Para workers agênticos:** SUB-SKILL OBRIGATÓRIA: use
> superpowers:subagent-driven-development (recomendado) ou
> superpowers:executing-plans para implementar task a task. Os steps usam
> checkbox (`- [ ]`) para rastreamento.

Spec: `../specs/2026-07-12-sp8-cli-wrappers-design.md` (aprovada 2026-07-12).

**Goal:** expor `context`, `impact`, `trace`, `cypher` e `detect_changes` —
hoje só acessíveis via MCP stdio — como subcomandos diretos de `cartoengram`,
com payload byte-idêntico ao do MCP.

**Architecture:** um módulo-ponte novo `crates/mcp/src/cli_bridge.rs` reexporta
os 5 structs `*Args` (hoje públicos dentro do módulo privado `tools`) e oferece
5 funções **síncronas** que criam um runtime tokio efêmero (mesmo padrão de
`run_stdio_server`) e chamam `tools::x::run()` por dentro. O crate `cli`
continua 100% síncrono e sem lógica de negócio: cada braço do `match` só monta
o struct de args a partir do clap e imprime `to_string_pretty` do `Value`.

**Tech Stack:** Rust 2024 (rust-version 1.85), clap 4 (derive), serde_json,
tokio (isolado no crate `mcp`), rmcp 2.2.0 (não tocado por este ciclo).

## Global Constraints

- **Zero lógica de negócio nova no `cli`**: cada subcomando só traduz flags →
  struct de args e imprime. Toda validação (direction, relationTypes, kind,
  ranges de maxDepth/limit, scope, `to`/`from` obrigatórios) fica onde já está,
  no `tools::*::run` — a CLI **não** redefine nem duplica nenhuma delas.
- **Saída**: sempre `serde_json::to_string_pretty(&value)` do `Value` devolvido
  por `run()`, em stdout. Sem flag `--json`, sem envelope `content[]`, sem o
  next-step hint do protocolo.
- **Erros**: `anyhow::Result` propaga até `main()`, que já imprime
  `erro: {e:#}` em stderr e sai com código 1. Nunca simular `{is_error:true}`
  com exit 0.
- **Nenhuma dependência nova** em `crates/cli` nem em `crates/mcp` — incluindo
  dev-dependencies. O teste de paridade fala JSON-RPC **cru** por stdin/stdout,
  como `crates/cli/tests/mcp_cli.rs` já faz (não usa client rmcp).
- **`mod tools;` continua privado** no crate `mcp`. `cli_bridge` é o único
  portão público para os tools.
- **`Cmd::Query` não migra** neste ciclo (spec §6.3) — segue usando
  `HybridEngine` direto.
- **`route_map`/`tool_map` estão fora** deste ciclo (spec §1).
- Commits com `--no-gpg-sign`; helpers de teste que usam git rodam com
  `-c commit.gpgsign=false` + `--no-verify`.
- TDD por task: escrever o teste → ver falhar → implementar o mínimo → ver
  passar → commit.

**Nota de arquitetura registrada (não é uma task):** `crates/cli/src/main.rs`
passa de ~752 para ~900 linhas com este ciclo. Manter tudo lá é o padrão
estabelecido do arquivo (todas as variantes de `Cmd` e todos os braços do
`match` convivem num arquivo só); um split em `crates/cli/src/commands/` é o
próximo passo natural **se** o arquivo crescer de novo, e não deve ser feito
aqui.

---

### Task 1: ponte síncrona `cli_bridge` no crate `mcp`

**Files:**
- Create: `crates/mcp/src/cli_bridge.rs`
- Modify: `crates/mcp/src/lib.rs:9-13` (adicionar `pub mod cli_bridge;`)
- Test: `crates/mcp/tests/cli_bridge.rs` (novo)

**Interfaces:**
- Consumes: `crate::repos::RepoManager::new(PathBuf, PathBuf)`;
  `crate::tools::{context,cypher,impact,trace,detect_changes}::run(&RepoManager, Args)`.
- Produces (consumido pela Task 2-4):
  - `cartoengram_mcp::cli_bridge::{ContextArgs, ImpactArgs, TraceArgs, CypherArgs, DetectChangesArgs}`
    (reexports dos structs de `tools`, todos os campos `pub`).
  - `pub fn context(registry_dir: PathBuf, cwd: PathBuf, args: ContextArgs) -> anyhow::Result<serde_json::Value>`
  - `pub fn impact(registry_dir: PathBuf, cwd: PathBuf, args: ImpactArgs) -> anyhow::Result<serde_json::Value>`
  - `pub fn trace(registry_dir: PathBuf, cwd: PathBuf, args: TraceArgs) -> anyhow::Result<serde_json::Value>`
  - `pub fn cypher(registry_dir: PathBuf, cwd: PathBuf, args: CypherArgs) -> anyhow::Result<serde_json::Value>`
  - `pub fn detect_changes(registry_dir: PathBuf, cwd: PathBuf, args: DetectChangesArgs) -> anyhow::Result<serde_json::Value>`

Campos exatos de cada struct (o implementador da CLI precisa preencher
**todos** — nenhum deriva `Default`):

| Struct | Campos |
|---|---|
| `ContextArgs` | `name: Option<String>`, `uid: Option<String>`, `file_path: Option<String>`, `kind: Option<String>`, `include_content: Option<bool>`, `repo: Option<String>` |
| `ImpactArgs` | `target: Option<String>`, `target_uid: Option<String>`, `direction: String`, `file_path: Option<String>`, `kind: Option<String>`, `max_depth: Option<u32>`, `relation_types: Option<Vec<String>>`, `min_confidence: Option<f64>`, `limit: Option<u32>`, `offset: Option<u32>`, `summary_only: Option<bool>`, `repo: Option<String>` |
| `TraceArgs` | `from: Option<String>`, `from_uid: Option<String>`, `from_file: Option<String>`, `to: Option<String>`, `to_uid: Option<String>`, `to_file: Option<String>`, `max_depth: Option<u32>`, `repo: Option<String>` |
| `CypherArgs` | `statement: String`, `repo: Option<String>` |
| `DetectChangesArgs` | `scope: Option<String>`, `base_ref: Option<String>`, `repo: Option<String>` |

- [ ] **Step 1: escrever os testes que falham**

Criar `crates/mcp/tests/cli_bridge.rs`:

```rust
//! SP8 Task 1: ponte síncrona `cli_bridge` — as 5 funções rodam de um
//! `#[test]` comum (criam o próprio runtime tokio; um `#[tokio::test]`
//! entraria em pânico com "Cannot start a runtime from within a runtime").

mod common;

use cartoengram_mcp::cli_bridge;
use std::path::Path;

/// Helper git com o padrão do repo (sem assinatura, sem hooks).
fn git(root: &Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(root)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

#[test]
fn bridge_runs_context_impact_trace_and_cypher_synchronously() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    let root = tmp.path().join("fixa");
    common::index_repo(&root, &registry, "fixa");
    let cwd = tmp.path().to_path_buf();

    // context: top chama helper (a.py da fixture)
    let v = cli_bridge::context(
        registry.clone(),
        cwd.clone(),
        cli_bridge::ContextArgs {
            name: Some("top".into()),
            uid: None,
            file_path: None,
            kind: None,
            include_content: None,
            repo: None,
        },
    )
    .unwrap();
    assert_eq!(v["symbol"]["name"], "top", "{v}");
    assert!(
        v["outgoing"]["calls"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["name"] == "helper"),
        "{v}"
    );

    // impact upstream de helper: top aparece na profundidade 1
    let v = cli_bridge::impact(
        registry.clone(),
        cwd.clone(),
        cli_bridge::ImpactArgs {
            target: Some("helper".into()),
            target_uid: None,
            direction: "upstream".into(),
            file_path: None,
            kind: None,
            max_depth: None,
            relation_types: None,
            min_confidence: None,
            limit: None,
            offset: None,
            summary_only: None,
            repo: None,
        },
    )
    .unwrap();
    assert_eq!(v["target"]["name"], "helper", "{v}");
    assert!(
        v["byDepth"]["1"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "top"),
        "{v}"
    );

    // trace top -> helper: 1 hop de CALLS
    let v = cli_bridge::trace(
        registry.clone(),
        cwd.clone(),
        cli_bridge::TraceArgs {
            from: Some("top".into()),
            from_uid: None,
            from_file: None,
            to: Some("helper".into()),
            to_uid: None,
            to_file: None,
            max_depth: None,
            repo: None,
        },
    )
    .unwrap();
    assert_eq!(v["found"], true, "{v}");
    assert_eq!(v["edges"][0]["type"], "CALLS", "{v}");

    // cypher: markdown + row_count
    let v = cli_bridge::cypher(
        registry.clone(),
        cwd.clone(),
        cli_bridge::CypherArgs {
            statement: "MATCH (n:Function) RETURN n.name ORDER BY n.name".into(),
            repo: None,
        },
    )
    .unwrap();
    assert!(v["row_count"].as_u64().unwrap() >= 1, "{v}");
    assert!(v["markdown"].as_str().unwrap().contains("helper"), "{v}");

    // erro de domínio propaga como Err (não vira payload nem panic)
    let e = cli_bridge::context(
        registry,
        cwd,
        cli_bridge::ContextArgs {
            name: None,
            uid: Some("Bogus:x.py:y@1".into()),
            file_path: None,
            kind: None,
            include_content: None,
            repo: None,
        },
    );
    assert!(e.is_err(), "uid com prefixo inválido deveria falhar");
}

#[test]
fn bridge_detect_changes_reads_the_worktree() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    let root = tmp.path().join("fixa");

    // repo git ANTES do index (lastCommit = HEAD no cartoengram.json)
    std::fs::create_dir_all(&root).unwrap();
    for f in common::FIXTURE_FILES {
        std::fs::copy(common::fixture().join(f), root.join(f)).unwrap();
    }
    git(&root, &["init", "-q"]);
    git(&root, &["add", "."]);
    git(&root, &["commit", "--no-verify", "-q", "-m", "c1"]);
    common::index_repo(&root, &registry, "fixa");

    // edição não-commitada no corpo de `top`
    let a_py = std::fs::read_to_string(root.join("a.py")).unwrap();
    std::fs::write(
        root.join("a.py"),
        a_py.replace("    return helper(x)", "    return helper(x + 0)"),
    )
    .unwrap();

    let v = cli_bridge::detect_changes(
        registry.clone(),
        tmp.path().to_path_buf(),
        cli_bridge::DetectChangesArgs {
            scope: None,
            base_ref: None,
            repo: None,
        },
    )
    .unwrap();
    assert_eq!(v["staleness"]["isStale"], false, "{v}");
    assert_eq!(v["changed_files"][0]["path"], "a.py", "{v}");
    assert!(
        v["changed_symbols"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "top"),
        "{v}"
    );

    // compare sem base_ref → Err do tool
    let e = cli_bridge::detect_changes(
        registry,
        tmp.path().to_path_buf(),
        cli_bridge::DetectChangesArgs {
            scope: Some("compare".into()),
            base_ref: None,
            repo: None,
        },
    );
    assert!(e.is_err(), "compare sem base_ref deveria falhar");
}
```

- [ ] **Step 2: rodar os testes e ver falhar**

```bash
cargo test -p cartoengram-mcp --test cli_bridge
```
Esperado: FALHA de compilação — `could not find 'cli_bridge' in 'cartoengram_mcp'`.

- [ ] **Step 3: implementar `cli_bridge.rs`**

Criar `crates/mcp/src/cli_bridge.rs`:

```rust
//! Ponte síncrona CLI → tools MCP (SP8).
//!
//! Mesmo contrato de `run_stdio_server`: o runtime tokio nasce e morre aqui
//! dentro, a API que o crate `cli` consome é 100% síncrona. Cada função só
//! delega para o `tools::x::run` correspondente — o payload é o MESMO `Value`
//! que o servidor MCP serializa, byte a byte, sem envelope nem hint.
//!
//! `RepoManager` é reconstruído a cada invocação (processo CLI one-shot; sem
//! cache de engine entre comandos, ao contrário do servidor de vida longa).

use crate::repos::RepoManager;
use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;

pub use crate::tools::context::ContextArgs;
pub use crate::tools::cypher::CypherArgs;
pub use crate::tools::detect_changes::DetectChangesArgs;
pub use crate::tools::impact::ImpactArgs;
pub use crate::tools::trace::TraceArgs;

/// Runtime efêmero + `RepoManager` novo, e roda o future do tool até o fim.
fn run_sync<F, Fut>(
    registry_dir: PathBuf,
    cwd: PathBuf,
    f: F,
) -> anyhow::Result<serde_json::Value>
where
    F: FnOnce(Arc<RepoManager>) -> Fut,
    Fut: Future<Output = anyhow::Result<serde_json::Value>>,
{
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async move {
        let mgr = Arc::new(RepoManager::new(registry_dir, cwd));
        f(mgr).await
    })
}

pub fn context(
    registry_dir: PathBuf,
    cwd: PathBuf,
    args: ContextArgs,
) -> anyhow::Result<serde_json::Value> {
    run_sync(registry_dir, cwd, |mgr| async move {
        crate::tools::context::run(&mgr, args).await
    })
}

pub fn impact(
    registry_dir: PathBuf,
    cwd: PathBuf,
    args: ImpactArgs,
) -> anyhow::Result<serde_json::Value> {
    run_sync(registry_dir, cwd, |mgr| async move {
        crate::tools::impact::run(&mgr, args).await
    })
}

pub fn trace(
    registry_dir: PathBuf,
    cwd: PathBuf,
    args: TraceArgs,
) -> anyhow::Result<serde_json::Value> {
    run_sync(registry_dir, cwd, |mgr| async move {
        crate::tools::trace::run(&mgr, args).await
    })
}

pub fn cypher(
    registry_dir: PathBuf,
    cwd: PathBuf,
    args: CypherArgs,
) -> anyhow::Result<serde_json::Value> {
    run_sync(registry_dir, cwd, |mgr| async move {
        crate::tools::cypher::run(&mgr, args).await
    })
}

pub fn detect_changes(
    registry_dir: PathBuf,
    cwd: PathBuf,
    args: DetectChangesArgs,
) -> anyhow::Result<serde_json::Value> {
    run_sync(registry_dir, cwd, |mgr| async move {
        crate::tools::detect_changes::run(&mgr, args).await
    })
}
```

Em `crates/mcp/src/lib.rs`, adicionar a declaração do módulo junto das outras
(ordem alfabética, antes de `repos`):

```rust
pub mod cli_bridge;
pub mod repos;
```

- [ ] **Step 4: rodar os testes e ver passar**

```bash
cargo test -p cartoengram-mcp --test cli_bridge
```
Esperado: 2 testes PASS.

Se `&mgr` não coagir para `&RepoManager` (deref de `Arc`), usar `&*mgr`
explicitamente — não trocar a assinatura dos `run()`.

- [ ] **Step 5: rodar a suíte do crate para garantir zero regressão**

```bash
cargo test -p cartoengram-mcp
```
Esperado: todos os testes existentes continuam PASS.

- [ ] **Step 6: commit**

```bash
git add crates/mcp/src/cli_bridge.rs crates/mcp/src/lib.rs crates/mcp/tests/cli_bridge.rs
git commit --no-gpg-sign -m "feat(mcp): cli_bridge — ponte síncrona para os 5 tools núcleo"
```

---

### Task 2: subcomandos `context` e `cypher`

**Files:**
- Modify: `crates/cli/src/main.rs` (2 variantes novas em `enum Cmd` + 2 braços
  no `match` de `run()` + helpers `cwd()`/`print_json()`)
- Test: `crates/cli/tests/tool_wrappers.rs` (novo)

**Interfaces:**
- Consumes: `cartoengram_mcp::cli_bridge::{context, cypher, ContextArgs, CypherArgs}` (Task 1).
- Produces (usado pelas Tasks 3-5):
  - `fn cwd() -> PathBuf` — `current_dir()` com fallback `"."` (mesma expressão
    já usada em `Cmd::Query` e em `run_stdio_server`).
  - `fn print_json(v: &serde_json::Value) -> anyhow::Result<()>` — imprime
    `to_string_pretty` em stdout com quebra de linha final.
  - No arquivo de teste: `fn fixture() -> PathBuf`, `fn bin(home: &Path) -> Command`,
    `fn setup(tmp: &Path) -> (PathBuf, PathBuf)` (devolve `(home, repo_root)`),
    `fn json_of(out: &Output) -> serde_json::Value`.

- [ ] **Step 1: escrever os testes que falham**

Criar `crates/cli/tests/tool_wrappers.rs`:

```rust
//! SP8: subcomandos que embrulham as tools MCP núcleo — caixa-preta pelo
//! binário real (mesmo padrão de query_cli.rs). O alvo aqui é o mapeamento
//! CLI→Args e a forma da saída; os contratos profundos de cada tool já estão
//! cobertos em crates/mcp/tests/.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

fn bin(home: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_cartoengram"));
    c.env("CARTOENGRAM_HOME", home);
    c
}

fn copy_fixture(repo: &Path) {
    std::fs::create_dir_all(repo).unwrap();
    for f in ["a.py", "lib.ts", "comp.tsx", "app.js", "main.rs"] {
        std::fs::copy(fixture().join(f), repo.join(f)).unwrap();
    }
}

/// Copia a fixture para `<tmp>/fixa` e indexa pelo binário; devolve
/// `(CARTOENGRAM_HOME, raiz do repo)`.
fn setup(tmp: &Path) -> (PathBuf, PathBuf) {
    let repo = tmp.join("fixa");
    copy_fixture(&repo);
    let home = tmp.join("home");
    let out = bin(&home).arg("analyze").arg(&repo).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    (home, repo)
}

fn json_of(out: &Output) -> serde_json::Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("stdout não é JSON: {e}\n{}", String::from_utf8_lossy(&out.stdout)))
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn context_prints_the_tool_payload_as_pretty_json() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, _repo) = setup(tmp.path());

    let out = bin(&home).args(["context", "top"]).output().unwrap();
    let v = json_of(&out);
    assert_eq!(v["symbol"]["name"], "top", "{v}");
    assert_eq!(v["symbol"]["kind"], "Function", "{v}");
    assert!(
        v["outgoing"]["calls"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["name"] == "helper"),
        "{v}"
    );

    // pretty-printed (indent 2), não uma linha só
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.starts_with("{\n  \""), "não veio pretty: {text}");

    // --content injeta o fonte do símbolo
    let v = json_of(&bin(&home).args(["context", "top", "--content"]).output().unwrap());
    assert!(
        v["symbol"]["content"].as_str().unwrap().contains("def top"),
        "{v}"
    );

    // nome ambíguo (greet: Function em lib.ts + Method em a.py) → candidatos,
    // exit 0: é payload de domínio, não erro
    let v = json_of(&bin(&home).args(["context", "greet"]).output().unwrap());
    assert!(v["candidates"].as_array().unwrap().len() >= 2, "{v}");

    // --kind desambigua
    let v = json_of(
        &bin(&home)
            .args(["context", "greet", "--kind", "Method"])
            .output()
            .unwrap(),
    );
    assert_eq!(v["symbol"]["kind"], "Method", "{v}");

    // --uid sozinho (sem posicional) funciona
    let uid = v["symbol"]["uid"].as_str().unwrap().to_string();
    let v = json_of(&bin(&home).args(["context", "--uid", &uid]).output().unwrap());
    assert_eq!(v["symbol"]["uid"], uid, "{v}");

    // sem nome e sem uid → erro do tool em stderr, exit != 0
    let out = bin(&home).args(["context"]).output().unwrap();
    assert!(!out.status.success(), "deveria falhar: {out:?}");
    assert!(stderr(&out).contains("pass `name`"), "{}", stderr(&out));
}

#[test]
fn cypher_returns_markdown_and_row_count_and_requires_a_statement() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, _repo) = setup(tmp.path());

    let v = json_of(
        &bin(&home)
            .args(["cypher", "MATCH (n:Function) RETURN n.name ORDER BY n.name"])
            .output()
            .unwrap(),
    );
    assert!(v["row_count"].as_u64().unwrap() >= 1, "{v}");
    let md = v["markdown"].as_str().unwrap();
    assert!(md.starts_with("| "), "{md}");
    assert!(md.contains("helper"), "{md}");

    // sem STATEMENT → clap barra antes de tocar o índice
    let out = bin(&home).args(["cypher"]).output().unwrap();
    assert!(!out.status.success(), "deveria falhar: {out:?}");
    assert!(stderr(&out).contains("STATEMENT"), "{}", stderr(&out));
}
```

- [ ] **Step 2: rodar os testes e ver falhar**

```bash
cargo test -p cartoengram-cli --test tool_wrappers
```
Esperado: FALHA — `error: unrecognized subcommand 'context'` (os asserts de
`status.success()` estouram com o stderr do clap).

- [ ] **Step 3: implementar os 2 subcomandos**

Em `crates/cli/src/main.rs`, adicionar as variantes ao `enum Cmd` logo depois
de `Query` (antes de `List`):

```rust
    /// Visão 360° de um símbolo (mesmo payload da tool MCP `context`).
    Context {
        /// Nome do símbolo (ex.: "validateUser"). Omita se usar --uid.
        name: Option<String>,
        /// UID do símbolo vindo de outra saída (lookup sem ambiguidade).
        #[arg(long)]
        uid: Option<String>,
        /// Sufixo de path para desambiguar nomes comuns.
        #[arg(long)]
        file_path: Option<String>,
        /// Filtra por kind (ex.: Function, Class, Method).
        #[arg(long)]
        kind: Option<String>,
        /// Inclui o código-fonte completo do símbolo.
        #[arg(long)]
        content: bool,
        /// Repositório indexado (nome ou path). Omita se houver só um.
        #[arg(long)]
        repo: Option<String>,
    },
    /// Executa uma query Cypher crua contra o índice (conexão read-only).
    Cypher {
        /// Statement Cypher.
        statement: String,
        /// Repositório indexado (nome ou path). Omita se houver só um.
        #[arg(long)]
        repo: Option<String>,
    },
```

Adicionar os dois helpers perto de `print_list`:

```rust
/// Diretório corrente (participa da resolução de repo); fallback ".".
fn cwd() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Saída canônica dos wrappers de tool: o MESMO `Value` do MCP, pretty.
fn print_json(v: &serde_json::Value) -> anyhow::Result<()> {
    println!("{}", serde_json::to_string_pretty(v)?);
    Ok(())
}
```

Adicionar os braços ao `match cli.cmd` (depois de `Cmd::Query`):

```rust
        Cmd::Context {
            name,
            uid,
            file_path,
            kind,
            content,
            repo,
        } => {
            let v = cartoengram_mcp::cli_bridge::context(
                registry_dir(),
                cwd(),
                cartoengram_mcp::cli_bridge::ContextArgs {
                    name,
                    uid,
                    file_path,
                    kind,
                    include_content: Some(content),
                    repo,
                },
            )?;
            print_json(&v)?;
        }
        Cmd::Cypher { statement, repo } => {
            let v = cartoengram_mcp::cli_bridge::cypher(
                registry_dir(),
                cwd(),
                cartoengram_mcp::cli_bridge::CypherArgs { statement, repo },
            )?;
            print_json(&v)?;
        }
```

E trocar, dentro de `Cmd::Query`, a linha
`let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));`
por `let cwd = cwd();` (mesmo comportamento, sem duplicação).

- [ ] **Step 4: rodar os testes e ver passar**

```bash
cargo test -p cartoengram-cli --test tool_wrappers
```
Esperado: 2 testes PASS.

- [ ] **Step 5: commit**

```bash
git add crates/cli/src/main.rs crates/cli/tests/tool_wrappers.rs
git commit --no-gpg-sign -m "feat(cli): subcomandos context e cypher sobre o cli_bridge"
```

---

### Task 3: subcomandos `impact` e `trace`

**Files:**
- Modify: `crates/cli/src/main.rs` (2 variantes + 2 braços)
- Test: `crates/cli/tests/tool_wrappers.rs` (2 testes novos)

**Interfaces:**
- Consumes: `cli_bridge::{impact, trace, ImpactArgs, TraceArgs}` (Task 1);
  `setup`/`bin`/`json_of`/`stderr` (Task 2).
- Produces: nada consumido por tasks posteriores além do arquivo de teste.

**Decisão de design a respeitar (posicionais vs uid no `trace`):** os dois
posicionais do `trace` são preenchidos por ordem, então `trace --from-uid X
helper` faria `from = "helper"` (não `to`). O contrato exposto é: **ou os dois
posicionais, ou os dois `--*-uid`** — o `long_about` do subcomando diz isso, e
o próprio tool já falha com mensagem clara quando falta um dos lados. Não
inventar mecanismo de desambiguação novo.

- [ ] **Step 1: escrever os testes que falham**

Acrescentar a `crates/cli/tests/tool_wrappers.rs`:

```rust
#[test]
fn impact_defaults_to_upstream_and_maps_every_flag() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, _repo) = setup(tmp.path());

    // default é upstream: quem depende de helper → top na profundidade 1
    let v = json_of(&bin(&home).args(["impact", "helper"]).output().unwrap());
    assert_eq!(v["target"]["name"], "helper", "{v}");
    assert_eq!(v["risk"], "LOW", "{v}");
    assert!(
        v["byDepth"]["1"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "top"),
        "{v}"
    );
    assert!(v["affected_processes"].is_array(), "{v}");

    // downstream inverte: o que top usa → helper
    let v = json_of(
        &bin(&home)
            .args(["impact", "top", "--direction", "downstream"])
            .output()
            .unwrap(),
    );
    assert!(
        v["byDepth"]["1"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "helper"),
        "{v}"
    );

    // --summary-only omite byDepth mas mantém os counts
    let v = json_of(
        &bin(&home)
            .args(["impact", "helper", "--summary-only"])
            .output()
            .unwrap(),
    );
    assert!(v["byDepth"].is_null(), "{v}");
    assert!(v["byDepthCounts"].is_object(), "{v}");

    // --relation-types: lista por vírgula, com trim por item
    let v = json_of(
        &bin(&home)
            .args(["impact", "helper", "--relation-types", "CALLS, IMPORTS"])
            .output()
            .unwrap(),
    );
    assert_eq!(v["target"]["name"], "helper", "{v}");

    // tipo inválido → erro do tool (a CLI não valida por conta própria)
    let out = bin(&home)
        .args(["impact", "helper", "--relation-types", "CALLS,NOPE"])
        .output()
        .unwrap();
    assert!(!out.status.success(), "deveria falhar: {out:?}");
    assert!(
        stderr(&out).contains("unknown relation type 'NOPE'"),
        "{}",
        stderr(&out)
    );

    // direction inválido → erro do tool
    let out = bin(&home)
        .args(["impact", "helper", "--direction", "sideways"])
        .output()
        .unwrap();
    assert!(!out.status.success(), "deveria falhar: {out:?}");
    assert!(stderr(&out).contains("direction must be"), "{}", stderr(&out));

    // maxDepth fora do range → erro do tool (range validado lá, não aqui)
    let out = bin(&home)
        .args(["impact", "helper", "--max-depth", "99"])
        .output()
        .unwrap();
    assert!(!out.status.success(), "deveria falhar: {out:?}");
    assert!(stderr(&out).contains("maxDepth"), "{}", stderr(&out));
}

#[test]
fn trace_finds_the_shortest_path_and_accepts_uid_endpoints() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, _repo) = setup(tmp.path());

    // top -> helper: 1 hop de CALLS
    let v = json_of(&bin(&home).args(["trace", "top", "helper"]).output().unwrap());
    assert_eq!(v["found"], true, "{v}");
    let hops: Vec<&str> = v["hops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["name"].as_str().unwrap())
        .collect();
    assert_eq!(hops, vec!["top", "helper"], "{v}");
    assert_eq!(v["edges"][0]["type"], "CALLS", "{v}");

    // os dois endpoints por uid, sem posicional nenhum
    let from = json_of(&bin(&home).args(["context", "top"]).output().unwrap())["symbol"]["uid"]
        .as_str()
        .unwrap()
        .to_string();
    let to = json_of(&bin(&home).args(["context", "helper"]).output().unwrap())["symbol"]["uid"]
        .as_str()
        .unwrap()
        .to_string();
    let v = json_of(
        &bin(&home)
            .args(["trace", "--from-uid", &from, "--to-uid", &to])
            .output()
            .unwrap(),
    );
    assert_eq!(v["found"], true, "{v}");

    // só a origem → erro claro do tool
    let out = bin(&home).args(["trace", "top"]).output().unwrap();
    assert!(!out.status.success(), "deveria falhar: {out:?}");
    assert!(stderr(&out).contains("pass `to`"), "{}", stderr(&out));
}
```

- [ ] **Step 2: rodar os testes e ver falhar**

```bash
cargo test -p cartoengram-cli --test tool_wrappers
```
Esperado: `unrecognized subcommand 'impact'` / `'trace'` nos 2 testes novos;
os 2 da Task 2 continuam PASS.

- [ ] **Step 3: implementar os 2 subcomandos**

Em `enum Cmd`, depois de `Cypher`:

```rust
    /// Raio de impacto de um símbolo (BFS por níveis sobre o grafo).
    Impact {
        /// Nome do símbolo alvo. Omita se usar --target-uid.
        target: Option<String>,
        /// upstream (quem depende disto) ou downstream (do que isto depende).
        #[arg(long, default_value = "upstream")]
        direction: String,
        /// UID do símbolo alvo (lookup sem ambiguidade).
        #[arg(long)]
        target_uid: Option<String>,
        /// Sufixo de path para desambiguar nomes comuns.
        #[arg(long)]
        file_path: Option<String>,
        /// Filtra por kind (ex.: Function, Class, Method).
        #[arg(long)]
        kind: Option<String>,
        /// Profundidade máxima da travessia (default 3, 1..=32).
        #[arg(long)]
        max_depth: Option<u32>,
        /// Tipos de aresta separados por vírgula
        /// (default: CALLS,IMPORTS,EXTENDS,IMPLEMENTS).
        #[arg(long)]
        relation_types: Option<String>,
        /// Confiança mínima da aresta, 0–1 (default 0).
        #[arg(long)]
        min_confidence: Option<f64>,
        /// Máximo de símbolos por nível em byDepth (default 100).
        #[arg(long)]
        limit: Option<u32>,
        /// Símbolos a pular por nível antes do limite (default 0).
        #[arg(long)]
        offset: Option<u32>,
        /// Omite byDepth; use byDepthCounts para os totais por nível.
        #[arg(long)]
        summary_only: bool,
        /// Repositório indexado (nome ou path). Omita se houver só um.
        #[arg(long)]
        repo: Option<String>,
    },
    /// Menor caminho direcionado entre dois símbolos (CALLS + HAS_METHOD).
    #[command(long_about = "Menor caminho direcionado entre dois símbolos \
        (CALLS + HAS_METHOD).\n\nUse OS DOIS posicionais (`trace ORIGEM \
        DESTINO`) ou OS DOIS uids (`--from-uid ... --to-uid ...`): os \
        posicionais são preenchidos por ordem, então misturar as duas formas \
        atribuiria o posicional à origem.")]
    Trace {
        /// Nome do símbolo de origem.
        from: Option<String>,
        /// Nome do símbolo de destino.
        to: Option<String>,
        /// UID da origem (lookup sem ambiguidade).
        #[arg(long)]
        from_uid: Option<String>,
        /// Sufixo de path para desambiguar a origem.
        #[arg(long)]
        from_file: Option<String>,
        /// UID do destino (lookup sem ambiguidade).
        #[arg(long)]
        to_uid: Option<String>,
        /// Sufixo de path para desambiguar o destino.
        #[arg(long)]
        to_file: Option<String>,
        /// Comprimento máximo do caminho em hops (default 10, 1..=30).
        #[arg(long)]
        max_depth: Option<u32>,
        /// Repositório indexado (nome ou path). Omita se houver só um.
        #[arg(long)]
        repo: Option<String>,
    },
```

Braços no `match`:

```rust
        Cmd::Impact {
            target,
            direction,
            target_uid,
            file_path,
            kind,
            max_depth,
            relation_types,
            min_confidence,
            limit,
            offset,
            summary_only,
            repo,
        } => {
            // lista por vírgula com trim por item; vazios caem fora para que
            // `--relation-types ""` chegue como lista vazia e receba a
            // mensagem certa do tool ("relationTypes must not be empty").
            let relation_types = relation_types.map(|s| {
                s.split(',')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            });
            let v = cartoengram_mcp::cli_bridge::impact(
                registry_dir(),
                cwd(),
                cartoengram_mcp::cli_bridge::ImpactArgs {
                    target,
                    target_uid,
                    direction,
                    file_path,
                    kind,
                    max_depth,
                    relation_types,
                    min_confidence,
                    limit,
                    offset,
                    summary_only: Some(summary_only),
                    repo,
                },
            )?;
            print_json(&v)?;
        }
        Cmd::Trace {
            from,
            to,
            from_uid,
            from_file,
            to_uid,
            to_file,
            max_depth,
            repo,
        } => {
            let v = cartoengram_mcp::cli_bridge::trace(
                registry_dir(),
                cwd(),
                cartoengram_mcp::cli_bridge::TraceArgs {
                    from,
                    from_uid,
                    from_file,
                    to,
                    to_uid,
                    to_file,
                    max_depth,
                    repo,
                },
            )?;
            print_json(&v)?;
        }
```

- [ ] **Step 4: rodar os testes e ver passar**

```bash
cargo test -p cartoengram-cli --test tool_wrappers
```
Esperado: 4 testes PASS.

- [ ] **Step 5: commit**

```bash
git add crates/cli/src/main.rs crates/cli/tests/tool_wrappers.rs
git commit --no-gpg-sign -m "feat(cli): subcomandos impact e trace sobre o cli_bridge"
```

---

### Task 4: subcomando `detect-changes`

**Files:**
- Modify: `crates/cli/src/main.rs` (1 variante + 1 braço)
- Test: `crates/cli/tests/tool_wrappers.rs` (1 teste novo + helpers `git`/`setup_git`)

**Interfaces:**
- Consumes: `cli_bridge::{detect_changes, DetectChangesArgs}` (Task 1);
  `copy_fixture`/`bin`/`json_of`/`stderr` (Task 2).
- Produces: `fn setup_git(tmp: &Path) -> (PathBuf, PathBuf)` no arquivo de
  teste — como `setup`, mas com `git init` + commit **antes** do analyze, para
  que o índice registre `lastCommit = HEAD` (senão `staleness.isStale` não é
  afirmável).

- [ ] **Step 1: escrever o teste que falha**

Acrescentar a `crates/cli/tests/tool_wrappers.rs`:

```rust
/// git com o padrão do repo: sem assinatura e sem hooks.
fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(root)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

/// Como `setup`, mas com o repo commitado ANTES do analyze (lastCommit = HEAD).
fn setup_git(tmp: &Path) -> (PathBuf, PathBuf) {
    let repo = tmp.join("fixa");
    copy_fixture(&repo);
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--no-verify", "-q", "-m", "c1"]);
    let home = tmp.join("home");
    let out = bin(&home).arg("analyze").arg(&repo).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    (home, repo)
}

#[test]
fn detect_changes_maps_the_worktree_diff_and_guards_compare() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, repo) = setup_git(tmp.path());

    // edição não-commitada no corpo de `top`
    let a_py = std::fs::read_to_string(repo.join("a.py")).unwrap();
    std::fs::write(
        repo.join("a.py"),
        a_py.replace("    return helper(x)", "    return helper(x + 0)"),
    )
    .unwrap();

    let v = json_of(&bin(&home).args(["detect-changes"]).output().unwrap());
    assert_eq!(v["staleness"]["isStale"], false, "{v}");
    assert_eq!(v["changed_files"][0]["path"], "a.py", "{v}");
    assert!(
        v["changed_symbols"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "top"),
        "{v}"
    );
    assert!(v["affected_processes"].is_array(), "{v}");

    // --scope staged: nada staged ainda → zero arquivos, sem erro
    let v = json_of(
        &bin(&home)
            .args(["detect-changes", "--scope", "staged"])
            .output()
            .unwrap(),
    );
    assert!(v["changed_files"].as_array().unwrap().is_empty(), "{v}");

    // --scope compare SEM --base-ref → clap barra antes de tocar o índice
    let out = bin(&home)
        .args(["detect-changes", "--scope", "compare"])
        .output()
        .unwrap();
    assert!(!out.status.success(), "deveria falhar: {out:?}");
    assert!(stderr(&out).contains("--base-ref"), "{}", stderr(&out));

    // scope desconhecido → erro do tool
    let out = bin(&home)
        .args(["detect-changes", "--scope", "nope"])
        .output()
        .unwrap();
    assert!(!out.status.success(), "deveria falhar: {out:?}");
    assert!(stderr(&out).contains("scope must be"), "{}", stderr(&out));
}
```

- [ ] **Step 2: rodar o teste e ver falhar**

```bash
cargo test -p cartoengram-cli --test tool_wrappers detect_changes
```
Esperado: `unrecognized subcommand 'detect-changes'`.

- [ ] **Step 3: implementar o subcomando**

Em `enum Cmd`, depois de `Trace` (clap converte `DetectChanges` para
`detect-changes` automaticamente):

```rust
    /// Mudanças git não commitadas → símbolos afetados + callers diretos.
    DetectChanges {
        /// O que analisar: unstaged (default), staged, all ou compare.
        #[arg(long, default_value = "unstaged")]
        scope: String,
        /// Branch/commit base do escopo `compare` (ex.: main).
        #[arg(long, required_if_eq("scope", "compare"))]
        base_ref: Option<String>,
        /// Repositório indexado (nome ou path). Omita se houver só um.
        #[arg(long)]
        repo: Option<String>,
    },
```

Braço no `match`:

```rust
        Cmd::DetectChanges {
            scope,
            base_ref,
            repo,
        } => {
            let v = cartoengram_mcp::cli_bridge::detect_changes(
                registry_dir(),
                cwd(),
                cartoengram_mcp::cli_bridge::DetectChangesArgs {
                    scope: Some(scope),
                    base_ref,
                    repo,
                },
            )?;
            print_json(&v)?;
        }
```

- [ ] **Step 4: rodar os testes e ver passar**

```bash
cargo test -p cartoengram-cli --test tool_wrappers
```
Esperado: 5 testes PASS.

- [ ] **Step 5: commit**

```bash
git add crates/cli/src/main.rs crates/cli/tests/tool_wrappers.rs
git commit --no-gpg-sign -m "feat(cli): subcomando detect-changes sobre o cli_bridge"
```

---

### Task 5: tripwire de paridade CLI vs MCP + fechamento de docs

**Files:**
- Test: `crates/cli/tests/tool_wrappers.rs` (helper `mcp_payload` + 1 teste)
- Modify: `docs/status/pontos-abertos-pos-sp5.md` (§4 e a recomendação de
  sequência: marcar os wrappers como feitos)

**Interfaces:**
- Consumes: `setup`/`bin`/`json_of` (Task 2); os 5 subcomandos (Tasks 2-4).
- Produces: `fn mcp_payload(home: &Path, cwd: &Path, tool: &str, args: serde_json::Value) -> String`
  — sobe `cartoengram mcp` como subprocesso, faz o handshake JSON-RPC, chama a
  tool e devolve só o payload (o texto **antes** do separador `\n\n---\n` do
  next-step hint).

- [ ] **Step 1: escrever o teste que falha**

Acrescentar a `crates/cli/tests/tool_wrappers.rs` — os três `use` novos vão
para o topo do arquivo, junto dos da Task 2:

```rust
use std::io::{BufRead, BufReader, Write};
use std::process::Stdio;
use std::time::{Duration, Instant};

/// Chama uma tool pelo servidor MCP real (JSON-RPC cru por stdin/stdout, como
/// em mcp_cli.rs — nenhuma dependência nova) e devolve só o payload, sem o
/// next-step hint que o protocolo anexa.
fn mcp_payload(home: &Path, cwd: &Path, tool: &str, args: serde_json::Value) -> String {
    let mut child = bin(home)
        .current_dir(cwd)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();

    let send = |stdin: &mut std::process::ChildStdin, msg: serde_json::Value| {
        let mut s = msg.to_string();
        s.push('\n');
        stdin.write_all(s.as_bytes()).unwrap();
        stdin.flush().unwrap();
    };
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "parity-test", "version": "0"}
        }}),
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {"name": tool, "arguments": args}}),
    );

    let deadline = Instant::now() + Duration::from_secs(60);
    let mut payload = None;
    for line in BufReader::new(stdout).lines() {
        if Instant::now() > deadline {
            break;
        }
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let v: serde_json::Value = serde_json::from_str(&line)
            .unwrap_or_else(|e| panic!("stdout poluído (não-JSON): {e}\n{line}"));
        if v["id"].as_u64() == Some(2) {
            let text = v["result"]["content"][0]["text"]
                .as_str()
                .unwrap_or_else(|| panic!("resposta sem texto: {v}"));
            payload = Some(text.split("\n\n---\n").next().unwrap().to_string());
            break;
        }
    }
    drop(stdin);
    let _ = child.wait();
    payload.expect("servidor MCP não respondeu ao tools/call")
}

#[test]
fn cli_payload_is_byte_identical_to_the_mcp_payload() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, repo) = setup(tmp.path());

    // mesmo cwd nos dois lados: ele participa da resolução de repo
    let cases: Vec<(&str, Vec<&str>, serde_json::Value)> = vec![
        (
            "context",
            vec!["context", "top"],
            serde_json::json!({"name": "top"}),
        ),
        (
            "impact",
            vec!["impact", "helper", "--direction", "upstream"],
            serde_json::json!({"target": "helper", "direction": "upstream"}),
        ),
        (
            "trace",
            vec!["trace", "top", "helper"],
            serde_json::json!({"from": "top", "to": "helper"}),
        ),
        (
            "cypher",
            vec!["cypher", "MATCH (n:Function) RETURN n.name ORDER BY n.name"],
            serde_json::json!({"statement": "MATCH (n:Function) RETURN n.name ORDER BY n.name"}),
        ),
    ];

    for (tool, cli_args, mcp_args) in cases {
        let out = bin(&home).current_dir(&repo).args(&cli_args).output().unwrap();
        assert!(
            out.status.success(),
            "{tool}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let via_cli = String::from_utf8_lossy(&out.stdout).trim_end().to_string();
        let via_mcp = mcp_payload(&home, &repo, tool, mcp_args);
        assert_eq!(via_cli, via_mcp, "{tool}: CLI e MCP divergiram");
    }
}
```

- [ ] **Step 2: rodar o teste e ver falhar**

Antes de qualquer implementação incorreta, confirmar que o teste é capaz de
falhar: rodar com um dos comandos deliberadamente errado, p.ex. trocando
`vec!["impact", "helper", "--direction", "upstream"]` por
`vec!["impact", "helper", "--direction", "downstream"]`.

```bash
cargo test -p cartoengram-cli --test tool_wrappers cli_payload_is_byte_identical
```
Esperado: FALHA com `impact: CLI e MCP divergiram`. Reverter a alteração
deliberada em seguida.

- [ ] **Step 3: rodar o teste de verdade e ver passar**

```bash
cargo test -p cartoengram-cli --test tool_wrappers cli_payload_is_byte_identical
```
Esperado: PASS — nenhuma mudança de código é necessária se as Tasks 1-4 estão
corretas. **Se falhar**, o defeito está no mapeamento CLI→Args de alguma task
anterior (não "conserte" o teste: conserte o mapeamento).

- [ ] **Step 4: rodar a suíte inteira do workspace**

```bash
cargo test --workspace
```
Esperado: tudo PASS, incluindo `mcp_cli.rs` (as 9 tools do MCP seguem as
mesmas — este ciclo não adiciona nem remove tool nenhuma).

- [ ] **Step 5: rodar clippy e fmt**

```bash
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```
Esperado: sem warnings, sem diffs.

- [ ] **Step 6: verificar o `--help` na mão (evidência de ergonomia)**

```bash
cargo run -q -p cartoengram-cli -- --help
cargo run -q -p cartoengram-cli -- trace --help
```
Esperado: `--help` da raiz lista `context`, `cypher`, `impact`, `trace`,
`detect-changes` (kebab-case) junto de `analyze`/`query`/`list`/`mcp`; o help
do `trace` traz o `long_about` sobre posicionais vs uids.

- [ ] **Step 7: fechar o item nos pontos abertos**

Em `docs/status/pontos-abertos-pos-sp5.md`, na seção
`## 4. Ergonomia CLI`, marcar a primeira metade como concluída (mesmo padrão
visual do 5.7 — texto original riscado com `~~`, seguido de
`✅ **FEITO (2026-07-29)**` e o ponteiro para a spec do SP8), preservando o
resto do item (`status`/`clean`/`remove`/`doctor`/`index`/`check` continuam
pendentes). Ajustar o item 4 da "Recomendação de sequência" para refletir que
sobrou só o `check` + os subcomandos de gestão.

- [ ] **Step 8: commit**

```bash
git add crates/cli/tests/tool_wrappers.rs docs/status/pontos-abertos-pos-sp5.md
git commit --no-gpg-sign -m "test(cli): tripwire de paridade CLI vs MCP + fecha §4 dos pontos abertos"
```

---

## Cobertura da spec

| Requisito da spec | Onde |
|---|---|
| §2.1 escopo: só os 5 tools núcleo | Tasks 1-4 (nenhuma task toca `route_map`/`tool_map`) |
| §2.2 kebab-case (`detect-changes`) | Task 4 (variante `DetectChanges`, teste assere o nome) |
| §2.3 saída sempre JSON pretty, sem `--json` | Task 2 (`print_json`, assert `starts_with("{\n  \"")`) |
| §2.4 args posicionais + `--direction` default `upstream` | Tasks 2-4; default testado na Task 3 |
| §3.1 ponte síncrona em `cli_bridge.rs`, runtime efêmero, `RepoManager` novo | Task 1 |
| §3.1 reexport dos 5 `*Args` de dentro do `mod tools` privado | Task 1 (`pub use`) |
| §3.2 5 variantes de `Cmd`, erro via `anyhow` → stderr + exit 1 | Tasks 2-4 (asserts de `!status.success()` + stderr) |
| §4 tabela de mapeamento CLI → Args (todos os flags) | Tasks 2-4 (um flag por campo, sem exceção) |
| §4 `--relation-types` lista por vírgula com trim | Task 3 (impl + teste com `"CALLS, IMPORTS"`) |
| §4 `cypher` STATEMENT obrigatório | Task 2 (campo `String`, teste do erro do clap) |
| §4 `--base-ref` exigido quando `--scope compare` | Task 4 (`required_if_eq`, teste) |
| §4 regras herdadas não redefinidas na CLI | Tasks 2-4: todo teste de validação assere a **mensagem do tool** |
| §5 1-2 testes por comando (feliz + erro) | Tasks 2-4 (5 testes, todos com caso de erro) |
| §5 não redemonstrar contratos profundos dos tools | asserts limitados a forma do payload e mapeamento |
| §5 1 teste de paridade CLI vs MCP | Task 5 |
| §6.1 reexport não puxa ruído de schemars pro `cli` | Global Constraint "nenhuma dependência nova" + Task 5 Step 4/5 |
| §6.2 runtime efêmero por invocação | Task 1 (doc do módulo) |
| §6.3 `Cmd::Query` fora do ciclo | Global Constraints |

## Handoff de execução

Duas opções de execução:

1. **Subagent-driven (recomendado)** — um subagente novo por task, com review
   entre elas.
2. **Inline** — executar as tasks nesta sessão com checkpoints
   (superpowers:executing-plans).
