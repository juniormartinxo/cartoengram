# SP-Bench — Benchmark cartoengram vs GitNexus: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Um binário `cartoengram-bench` que roda `cartoengram analyze` e `gitnexus analyze` nos 5 repos de stress, mede wall-time, pico de RSS e tamanho de índice com a **mesma régua** (`/usr/bin/time -v`) para os dois lados, e emite uma tabela comparativa (texto/JSON/markdown) sempre com a ressalva metodológica de escopo desigual.

**Architecture:** Novo crate `cartoengram-bench` (binário, fora do caminho de produto): `corpus` (os 5 repos) → `runner` (spawn de `/usr/bin/time -v -o <file> <tool>`, captura wall/RSS/exit/stdout) → `extract` (parse best-effort de LOC/nós/arestas do stdout de cada ferramenta) → `report` (tabela texto default, `--json`, `--out md`). **Nenhum crate existente é tocado** — o bench trata os dois binários como caixa-preta.

**Tech Stack:** só deps de workspace já existentes (clap, serde, serde_json, anyhow; tempfile em dev). Sem dependência nova.

**Spec:** `docs/superpowers/specs/2026-07-07-sp-benchmark-design.md`

## Global Constraints

- **Simetria de medição:** os DOIS binários são medidos por `/usr/bin/time -v -o <tmpfile> <bin> analyze ...`. O timing vai para `<tmpfile>` (flag `-o`), mantendo o stdout da ferramenta limpo para o `extract`. RSS-pico = linha `Maximum resident set size (kbytes)` × 1024. Wall = linha `Elapsed (wall clock) time`.
- **Flags fixas por ferramenta:** cartoengram → `analyze <path> --json` (persiste por default; `--json` dá contagens exatas); gitnexus → `analyze <path> --force` (SEM `--embeddings`/`--skills`).
- **Crash é resultado, não erro do bench:** exit ≠ 0 / sinal / OOM da ferramenta vira `status` na tabela (`ok`/`crash`/`oom`); a corrida do corpus CONTINUA. O bench só falha por erro DELE (time ausente, binário ausente, repo ausente).
- **Pré-checagem fail-fast:** na inicialização, validar `/usr/bin/time` (GNU), os dois binários no PATH e a existência dos repos-alvo; ausência → erro acionável (ex.: `apt install time`), exit 1, ANTES de qualquer corrida.
- **Nunca apaga índice do usuário sem avisar.** O bench só lê tamanhos (`du`-like) dos locais-padrão de cada ferramenta; não remove nada.
- **Ressalva sempre presente:** todo formato de saída (texto, json, markdown) carrega a nota §3 do design (GitNexus faz MRO/DI/communities/processes; cartoengram SP1+SP2 não; comparação hoje-vs-hoje).
- **Parsing best-effort com degradação:** LOC/nós/arestas do stdout são contexto, não a métrica dura. Se o formato de uma ferramenta não casar, a célula vira `-` — o bench NUNCA falha por parse de stdout. As métricas duras (wall, RSS, tamanho) vêm de `time -v`/`du` e independem do stdout.
- **Corridas longas:** `gitnexus analyze` no GitNexus/claude-code leva minutos e pode dar OOM; qualquer build/corrida real roda com Bash `run_in_background`, aguardando conclusão — nunca declarar falha por timeout de foreground.
- TDD binding: RED executado no momento natural e capturado VERBATIM via `tee` (incluindo a linha final `error: could not compile`), depois GREEN. Relatório sem transcript real é rejeitado.
- Commits frequentes, mensagens convencionais.

---

### Task 1: crate skeleton + corpus.rs + measure.rs

**Files:**
- Modify: `Cargo.toml` (raiz: member `crates/bench`)
- Create: `crates/bench/Cargo.toml`
- Create: `crates/bench/src/main.rs` (stub que só chama `lib`; ou `src/lib.rs` + `src/main.rs`)
- Create: `crates/bench/src/lib.rs`
- Create: `crates/bench/src/corpus.rs`
- Create: `crates/bench/src/measure.rs`

**Interfaces:**
- Consumes: nada do workspace de produto (bench é observador externo).
- Produces:
  - `corpus`: `pub struct Repo { pub name: &'static str, pub path: PathBuf }`; `pub fn default_corpus() -> Vec<Repo>` — os 5 repos (`GitNexus, zellij, d3, echarts, claude-code`) resolvidos de `~/apps/community/<name>` (via `$HOME`); `pub fn resolve(names: &[String]) -> Vec<Repo>` (subset por `--repos`).
  - `measure`: `pub fn parse_time_v(stderr_or_file: &str) -> TimeMetrics` onde `TimeMetrics { pub wall_secs: f64, pub max_rss_bytes: u64 }`; parse das linhas `Maximum resident set size (kbytes):` (× 1024) e `Elapsed (wall clock) time (h:mm:ss or m:ss):` (aceita `m:ss.ss` e `h:mm:ss`). `pub fn dir_size_bytes(path: &Path) -> u64` — soma recursiva best-effort (path ausente → 0).

**Manifest** `crates/bench/Cargo.toml`:

```toml
[package]
name = "cartoengram-bench"
description = "Benchmark comparativo cartoengram vs GitNexus (tempo, RSS, tamanho de índice)"
version.workspace = true
edition.workspace = true
rust-version.workspace = true

[[bin]]
name = "cartoengram-bench"
path = "src/main.rs"

[dependencies]
anyhow = { workspace = true }
clap = { workspace = true }
serde = { workspace = true }
serde_json = { workspace = true }

[dev-dependencies]
tempfile = { workspace = true }
```

`src/main.rs` inicial: `fn main() { cartoengram_bench::run().unwrap_or_else(|e| { eprintln!("erro: {e:#}"); std::process::exit(1); }); }`
`src/lib.rs` inicial: `pub mod corpus; pub mod measure; pub fn run() -> anyhow::Result<()> { todo!() }` (o `run` real chega no Task 5; `todo!()` não é exercido pelos testes unitários dos Tasks 1-4).

- [ ] **Step 1: Testes (falhando)** — em `measure.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\tCommand being timed: \"/bin/echo hi\"\n\
        \tElapsed (wall clock) time (h:mm:ss or m:ss): 0:02.34\n\
        \tMaximum resident set size (kbytes): 1664\n";

    #[test]
    fn parses_rss_and_wall_from_m_ss() {
        let m = parse_time_v(SAMPLE);
        assert_eq!(m.max_rss_bytes, 1664 * 1024);
        assert!((m.wall_secs - 2.34).abs() < 1e-6, "wall={}", m.wall_secs);
    }

    #[test]
    fn parses_wall_from_h_mm_ss() {
        let s = "\tElapsed (wall clock) time (h:mm:ss or m:ss): 1:02:03\n\
                 \tMaximum resident set size (kbytes): 10\n";
        let m = parse_time_v(s);
        assert!((m.wall_secs - 3723.0).abs() < 1e-6, "wall={}", m.wall_secs);
    }

    #[test]
    fn dir_size_of_missing_is_zero() {
        assert_eq!(dir_size_bytes(std::path::Path::new("/nao/existe/xyz")), 0);
    }

    #[test]
    fn dir_size_sums_files() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a"), b"12345").unwrap();
        std::fs::create_dir(d.path().join("sub")).unwrap();
        std::fs::write(d.path().join("sub/b"), b"123").unwrap();
        assert_eq!(dir_size_bytes(d.path()), 8);
    }
}
```

E em `corpus.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_corpus_has_five_named_repos() {
        let c = default_corpus();
        assert_eq!(c.len(), 5);
        let names: Vec<_> = c.iter().map(|r| r.name).collect();
        for n in ["GitNexus", "zellij", "d3", "echarts", "claude-code"] {
            assert!(names.contains(&n), "faltou {n}");
        }
        // paths terminam em community/<name>
        assert!(c[0].path.ends_with("community/GitNexus") || c.iter().any(|r| r.path.ends_with("community/GitNexus")));
    }

    #[test]
    fn resolve_filters_subset() {
        let c = resolve(&["d3".to_string(), "zellij".to_string()]);
        assert_eq!(c.len(), 2);
    }
}
```

- [ ] **Step 2: RED** — `cargo test -p cartoengram-bench 2>&1 | tee /tmp/bench-task1-red.txt | tail -20` (erro de compilação; capturar linha final).

- [ ] **Step 3: Implementar** — `measure::parse_time_v`: varrer linhas, `trim`, casar por prefixo após `:`. Wall: `split(':')` — 2 componentes = `min:sec` (`sec` pode ter fração), 3 = `h:min:sec`. `dir_size_bytes`: `walkdir` manual com `std::fs::read_dir` recursivo (sem dep nova), somando `metadata.len()` de arquivos; erros ignorados (best-effort). `corpus::default_corpus`: `home = std::env::var("HOME")`; `Repo { name, path: home/apps/community/name }` para os 5.

- [ ] **Step 4: GREEN** — `cargo test -p cartoengram-bench 2>&1 | tee /tmp/bench-task1-green.txt | tail -5` (expected: 6 passed).

- [ ] **Step 5: Commit** — `git add Cargo.toml Cargo.lock crates/bench && git commit -m "feat(bench): crate skeleton, corpus dos 5 repos e parsing de time -v/du"`

---

### Task 2: runner.rs — spawn medido e captura

**Files:**
- Create: `crates/bench/src/runner.rs`
- Modify: `crates/bench/src/lib.rs` (`pub mod runner;`)

**Interfaces:**
- Consumes: `measure::{parse_time_v, TimeMetrics}`.
- Produces:
  - `pub enum RunStatus { Ok, Crash(i32), Oom, Signal(i32) }` (Serialize; `Display` legível: `ok`/`crash`/`oom`/`signal`).
  - `pub struct RunResult { pub wall_secs: f64, pub max_rss_bytes: u64, pub status: RunStatus, pub stdout: String }`
  - `pub fn run_measured(program: &str, args: &[&str]) -> anyhow::Result<RunResult>` — spawn `/usr/bin/time -v -o <tmpfile> <program> <args...>`; herda cwd; captura stdout do filho (String, lossy); stderr do filho descartado/herdado (não polui `time`, que escreve em `-o`); ao término lê `<tmpfile>` → `parse_time_v`; mapeia exit code: `0`→Ok, `137`(OOM killer) ou timeout-esque→Oom, outro código→Crash(code), morte por sinal→Signal(sig). Erro do BENCH (falha ao spawnar `time`, tmpfile ilegível) → `Err`.
  - `pub fn have_gnu_time() -> bool` — `/usr/bin/time --version` roda e menciona resource/GNU (para a pré-checagem do Task 5).

- [ ] **Step 1: Teste (falhando)** — `runner.rs` (usa comandos de brinquedo, sem rodar as ferramentas reais):

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_echo_ok() {
        let r = run_measured("/bin/echo", &["hello-bench"]).unwrap();
        assert!(matches!(r.status, RunStatus::Ok));
        assert!(r.stdout.contains("hello-bench"));
        assert!(r.max_rss_bytes > 0, "rss deveria ser medido");
    }

    #[test]
    fn nonzero_exit_is_crash_not_bench_error() {
        // `false` sai com 1: é resultado da ferramenta, não erro do bench
        let r = run_measured("/bin/sh", &["-c", "exit 3"]).unwrap();
        assert!(matches!(r.status, RunStatus::Crash(3)), "status={:?}", r.status);
    }

    #[test]
    fn have_gnu_time_true_here() {
        assert!(have_gnu_time());
    }
}
```

- [ ] **Step 2: RED** — `cargo test -p cartoengram-bench runner 2>&1 | tee /tmp/bench-task2-red.txt | tail -20`.

- [ ] **Step 3: Implementar** — `std::process::Command::new("/usr/bin/time")`, args `["-v", "-o", tmpfile, program, ...args]`, `.stdout(Stdio::piped())`, `.stderr(Stdio::inherit())` (o progresso da ferramenta aparece pro usuário; `time` não usa stderr por causa do `-o`). `tmpfile` via `tempfile::Builder` no dir temp do SO. `output.status`: `code()` → 0/other; `signal()` (unix) via `std::os::unix::process::ExitStatusExt`. Nota: `/usr/bin/time` propaga o exit code do filho, então `code()==0` ⇒ ferramenta ok. Ler tmpfile, `parse_time_v`. (Se o filho morre por sinal, `time` reporta e o status reflete — mapear 137→Oom.)

- [ ] **Step 4: GREEN** — `cargo test -p cartoengram-bench 2>&1 | tee /tmp/bench-task2-green.txt | tail -5` (expected: 9 passed).

- [ ] **Step 5: Commit** — `git commit -m "feat(bench): runner com time -v, captura de stdout e classificação de status"`

---

### Task 3: extract.rs — LOC/nós/arestas best-effort

**Files:**
- Create: `crates/bench/src/extract.rs`
- Modify: `crates/bench/src/lib.rs` (`pub mod extract;`)

**Interfaces:**
- Produces:
  - `pub struct Counts { pub loc: Option<u64>, pub nodes: Option<u64>, pub edges: Option<u64> }` (Serialize; `None` → `-` na tabela).
  - `pub fn from_cartoengram_json(stdout: &str) -> Counts` — parse do `--json`: `report.loc_total`, soma de `report.nodes_by_label[*][1]`, soma de `report.edges_by_type[*][1]`. Parse falho → tudo `None` (best-effort).
  - `pub fn from_gitnexus_stdout(stdout: &str) -> Counts` — regex/scan best-effort das linhas de sumário do GitNexus (ex.: `LOC`, `nodes`, `edges`/`relations`); qualquer campo não encontrado → `None`.

**Nota de implementação (GitNexus):** o formato exato do sumário do `gitnexus analyze` deve ser inspecionado no Step 3 rodando `gitnexus analyze <repo-pequeno> --force` uma vez e lendo o stdout; escrever o scanner contra o texto REAL e colar 1 amostra do sumário como fixture no teste. Se o sumário não expuser algum número, deixar `None` — não inventar.

- [ ] **Step 1: Testes (falhando)** — `extract.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cartoengram_json_sums_labels_and_edges() {
        let j = r#"{"report":{"loc_total":120,
            "nodes_by_label":[["File",3],["Function",7]],
            "edges_by_type":[["DEFINES",9],["CALLS",4]]},
            "persist_ms":10,"db":{}}"#;
        let c = from_cartoengram_json(j);
        assert_eq!(c.loc, Some(120));
        assert_eq!(c.nodes, Some(10));
        assert_eq!(c.edges, Some(13));
    }

    #[test]
    fn cartoengram_json_garbage_is_all_none() {
        let c = from_cartoengram_json("not json");
        assert!(c.loc.is_none() && c.nodes.is_none() && c.edges.is_none());
    }

    #[test]
    fn gitnexus_scan_extracts_when_present() {
        // fixture substituída pela amostra REAL do Step 3
        let s = "Analysis complete\n  LOC: 5000\n  nodes: 1234\n  relations: 5678\n";
        let c = from_gitnexus_stdout(s);
        assert_eq!(c.nodes, Some(1234));
        assert_eq!(c.edges, Some(5678));
    }
}
```

- [ ] **Step 2: RED** — `cargo test -p cartoengram-bench extract 2>&1 | tee /tmp/bench-task3-red.txt | tail -20`.

- [ ] **Step 3: Implementar** — `from_cartoengram_json`: `serde_json::from_str::<Value>` → navegar; arrays `[["label", n], ...]` somando `[1].as_u64()`. `from_gitnexus_stdout`: rodar o gitnexus real num repo pequeno (ex.: `~/apps/community/d3` ou `zellij`) para ver o sumário; scanner por palavra-chave case-insensitive capturando o primeiro inteiro após `loc`/`nodes`/`edges|relations`. Ajustar a fixture do teste `gitnexus_scan_extracts_when_present` para casar o texto real. Registrar no relatório a amostra usada.

- [ ] **Step 4: GREEN** — `cargo test -p cartoengram-bench 2>&1 | tee /tmp/bench-task3-green.txt | tail -5` (expected: 12 passed).

- [ ] **Step 5: Commit** — `git commit -m "feat(bench): extração best-effort de LOC/nós/arestas dos dois stdouts"`

---

### Task 4: report.rs — tabela texto/json/markdown com ressalva

**Files:**
- Create: `crates/bench/src/report.rs`
- Modify: `crates/bench/src/lib.rs` (`pub mod report;`)

**Interfaces:**
- Consumes: `runner::RunResult/RunStatus`, `extract::Counts`, `corpus::Repo`.
- Produces:
  - `pub struct ToolRow { pub tool: String, pub run: RunResultLite, pub counts: Counts, pub index_bytes: u64 }` (Serialize) onde `RunResultLite { wall_secs, max_rss_bytes, status }` (sem o stdout cru, que é grande).
  - `pub struct RepoReport { pub repo: String, pub source_files: u64, pub rows: Vec<ToolRow> }` (Serialize).
  - `pub struct BenchReport { pub host: String, pub date: String, pub repos: Vec<RepoReport> }` (Serialize).
  - `pub const CAVEAT: &str` — a ressalva §3 (multi-linha).
  - `pub fn render_text(r: &BenchReport) -> String` — tabela por repo + linha "ganho: Xx mais rápido, Yx menos RSS" quando os DOIS lados tiverem status `ok`; `CAVEAT` no rodapé.
  - `pub fn render_markdown(r: &BenchReport) -> String` — mesma info em tabelas markdown + `CAVEAT`.
  - `render_json`: `serde_json::to_string_pretty(r)` + campo `caveat` embutido no struct serializado (adicionar `caveat: &'static str` a `BenchReport` com `#[serde(default)]`/valor fixo, OU serializar um wrapper — DECISÃO: campo `pub caveat: String` preenchido com `CAVEAT` na construção, garantindo presença nos 3 formatos).

- [ ] **Step 1: Testes (falhando)** — `report.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::Counts;
    use crate::runner::RunStatus;

    fn sample() -> BenchReport {
        let row = |tool: &str, wall: f64, rss: u64, status| ToolRow {
            tool: tool.into(),
            run: RunResultLite { wall_secs: wall, max_rss_bytes: rss, status },
            counts: Counts { loc: Some(100), nodes: Some(50), edges: Some(70) },
            index_bytes: 1024 * 1024,
        };
        BenchReport {
            host: "testhost".into(),
            date: "2026-07-07".into(),
            caveat: CAVEAT.into(),
            repos: vec![RepoReport {
                repo: "d3".into(),
                source_files: 15,
                rows: vec![
                    row("cartoengram", 2.0, 400 * 1024 * 1024, RunStatus::Ok),
                    row("gitnexus", 8.0, 1600 * 1024 * 1024, RunStatus::Ok),
                ],
            }],
        }
    }

    #[test]
    fn text_has_both_tools_gain_and_caveat() {
        let t = render_text(&sample());
        assert!(t.contains("cartoengram") && t.contains("gitnexus"));
        assert!(t.contains("4") && t.to_lowercase().contains("mais rápido"), "ganho 4x wall");
        assert!(t.contains("MRO"), "ressalva presente");
    }

    #[test]
    fn crash_status_shows_no_gain_line() {
        let mut r = sample();
        r.repos[0].rows[1].run.status = RunStatus::Oom;
        let t = render_text(&r);
        assert!(t.to_lowercase().contains("oom"));
        // sem os dois ok, não há linha de ganho numérica
        assert!(!t.contains("mais rápido") || t.contains("n/a"));
    }

    #[test]
    fn json_and_md_carry_caveat() {
        let r = sample();
        assert!(render_markdown(&r).contains("MRO"));
        let j = serde_json::to_string(&r).unwrap();
        assert!(j.contains("MRO"));
    }
}
```

- [ ] **Step 2: RED** — `cargo test -p cartoengram-bench report 2>&1 | tee /tmp/bench-task4-red.txt | tail -20`.

- [ ] **Step 3: Implementar** — formatação com `std::fmt::Write`; larguras fixas; RSS em MB (`/1048576`), wall com 1-2 casas, índice em MB; status via `Display`; linha de ganho só quando ambos `Ok` (`gitnexus.wall/cartoengram.wall` e idem RSS, 1 casa + "x"); célula `-` para `Counts::None`. `CAVEAT` textual: as 3 frases do design §3.

- [ ] **Step 4: GREEN** — `cargo test -p cartoengram-bench 2>&1 | tee /tmp/bench-task4-green.txt | tail -5` (expected: 15 passed).

- [ ] **Step 5: Commit** — `git commit -m "feat(bench): relatório texto/json/markdown com linha de ganho e ressalva metodológica"`

---

### Task 5: main.rs — CLI, pré-checagem e orquestração

**Files:**
- Modify: `crates/bench/src/lib.rs` (`run()` real; `pub mod` dos módulos)
- Modify: `crates/bench/src/main.rs` (já chama `run`)
- Create: `crates/bench/tests/cli.rs`

**Interfaces:**
- CLI (clap derive): `cartoengram-bench [--repos <csv>] [--only cartoengram|gitnexus] [--runs N=1] [--json] [--out <arquivo.md>] [--cartoengram-bin <path>] [--gitnexus-bin <path>]`. Defaults: bins resolvidos do PATH (`cartoengram`, `gitnexus`).
- `run()`:
  1. **pré-checagem** (fail-fast, spec Global Constraints): `runner::have_gnu_time()` senão erro `instale GNU time (apt install time)`; cada bin necessário resolvível (`which`-like via `Command::new(bin).arg("--version")` OU `--help`; falha → erro acionável); repos do corpus existentes (ausente → aviso e pula aquele repo, não aborta tudo — a menos que TODOS faltem).
  2. para cada repo × ferramenta selecionada (respeitando `--only`): montar args fixos (§Global), rodar `--runs` vezes descartando a 1ª quando `runs>1` (warm-up), ficar com a de menor wall; `index_bytes` = `dir_size_bytes` do `.cartoengram/` (nosso) ou do índice GitNexus do repo; `counts` via `extract`.
  3. montar `BenchReport` (host = `uname -n`-ish via `std::env::var("HOSTNAME")` ou `hostname` cmd; date = `iso` curto — reusar abordagem simples de data, ou `date +%F` via Command para não reimplementar calendário).
  4. emitir: `--json` → stdout json; senão `render_text` no stdout; `--out` → grava markdown adicionalmente.

- [ ] **Step 1: Teste (falhando)** — `crates/bench/tests/cli.rs` (não roda as ferramentas reais; valida pré-checagem e ajuda):

```rust
use std::process::Command;

fn bin() -> Command { Command::new(env!("CARGO_BIN_EXE_cartoengram-bench")) }

#[test]
fn help_lists_flags() {
    let out = bin().arg("--help").output().unwrap();
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("--repos") && s.contains("--json") && s.contains("--out"));
}

#[test]
fn missing_gitnexus_bin_is_actionable_error() {
    // aponta bins inexistentes e restringe a 1 repo qualquer via --repos d3
    let out = bin()
        .args(["--only", "gitnexus", "--gitnexus-bin", "/nao/existe/gitnexus", "--repos", "d3"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.to_lowercase().contains("gitnexus") || err.contains("/nao/existe"));
}
```

- [ ] **Step 2: RED** — `cargo test -p cartoengram-bench --test cli 2>&1 | tee /tmp/bench-task5-red.txt | tail -20`.

- [ ] **Step 3: Implementar** — clap `Parser`; `run()` conforme interface. Resolver bin: tentar `Command::new(bin).arg("--version").output()`; `Err` (não encontrado) → erro acionável mencionando o bin. Host/date por subprocess simples para evitar dep nova. Pré-checagem de `--only gitnexus` com bin inexistente deve falhar ANTES de tentar rodar.

- [ ] **Step 4: GREEN** — `cargo test -p cartoengram-bench 2>&1 | tee /tmp/bench-task5-green.txt | tail -5` (expected: 17 passed).

- [ ] **Step 5: Commit** — `git commit -m "feat(bench): CLI clap, pré-checagem fail-fast e orquestração do corpus"`

---

### Task 6: Aceitação SP-Bench — corrida real nos 5 repos

**Files:**
- Create: `docs/superpowers/specs/2026-07-07-sp-benchmark-aceitacao.md`

Sem código novo. Pré-condição: Tasks 1-5 concluídos, tree limpa, `cargo build --release`.

- [ ] **Step 1:** `cargo build --release` (background).
- [ ] **Step 2:** Corrida-piloto num repo pequeno para validar ponta a ponta: `./target/release/cartoengram-bench --repos d3` (background). Confirmar tabela com os dois lados e a ressalva.
- [ ] **Step 3:** Corrida completa: `./target/release/cartoengram-bench --out docs/superpowers/specs/2026-07-07-sp-benchmark-resultados.md` (background; pode levar muitos minutos e o GitNexus pode dar OOM em GitNexus/claude-code — isso É o resultado a capturar). Registrar a saída-texto no doc de aceitação.
- [ ] **Step 4:** No doc de aceitação: máquina/commit; tabela final; interpretação honesta (ganho de RSS/tempo onde ambos rodaram; onde o GitNexus deu OOM/crash, registrar como o achado central que motivou o projeto); a ressalva §3 preservada; nota de que d3 é meta-pacote (~15 arquivos-fonte) e por isso números pequenos.
- [ ] **Step 5:** `git add docs/superpowers/specs/2026-07-07-sp-benchmark-*.md && git commit -m "docs(bench): resultados e aceitação do benchmark comparativo"`

---

## Self-Review (executado na escrita do plano)

1. **Spec coverage:** design §2 decisões (ambos os focos, 5 repos, gitnexus real, crate bench, time -v) → Tasks 1-5; §3 ressalva → `CAVEAT` constante presente nos 3 formatos (Task 4) e no doc de aceitação (Task 6); §4 arquitetura (corpus/runner/extract/report) → Tasks 1-4; §5 métricas → Tasks 1 (RSS/tamanho), 2 (wall/status), 3 (loc/nós/arestas); §6 RSS via time -v → Global Constraints + Task 2; §7 fluxo/isolamento → Task 5; §8 saída → Task 4; §9 testes → cada task tem RED/GREEN, aceitação → Task 6; §10 riscos (time ausente, crash como resultado, parse frágil) → Global Constraints + pré-checagem Task 5 + degradação Task 3.
2. **Placeholder scan:** único ponto adiado deliberadamente = o formato exato do sumário do `gitnexus analyze` (Task 3 Step 3 o inspeciona no texto real e cola a fixture; se um número não existir, fica `None` — degradação já especificada, não é TBD pendente). `todo!()` no `run()` do Task 1 é substituído no Task 5 e não é exercido pelos testes unitários intermediários.
3. **Type consistency:** `TimeMetrics` (Task 1) consumido por `runner` (Task 2); `RunResult`/`RunStatus` (Task 2) e `Counts` (Task 3) consumidos por `report` (Task 4); `BenchReport`/`ToolRow`/`RunResultLite`/`CAVEAT` (Task 4) consumidos por `run()` (Task 5). `--only`/`--repos`/`--runs`/`--out` declarados no Task 5 e exercidos no teste do mesmo task. Nenhum crate de produto (graph/ingest/cli/store) é modificado — verificável por `git diff --stat` só tocando `Cargo.toml` (raiz) e `crates/bench/`.
```

