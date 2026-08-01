use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_cartoengram"))
}

/// Copia a fixture (só arquivos, sem subdiretórios) para um `TempDir` novo —
/// evita que `analyze` (que agora persiste por padrão) crie `.cartoengram/`
/// dentro de `crates/ingest/tests/fixture/` e polua o repositório entre
/// execuções de teste.
fn copy_fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for entry in std::fs::read_dir(fixture()).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), dir.path().join(entry.file_name())).unwrap();
    }
    dir
}

#[test]
fn analyze_json_reports_counts() {
    let repo = copy_fixture();
    let home = tempfile::tempdir().unwrap();
    let out = bin()
        .env("CARTOENGRAM_HOME", home.path())
        .arg("analyze")
        .arg(repo.path())
        .arg("--json")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let labels: Vec<(String, u64)> = v["report"]["nodes_by_label"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p[0].as_str().unwrap().to_string(), p[1].as_u64().unwrap()))
        .collect();
    assert!(labels.contains(&("File".to_string(), 5)));
    assert!(labels.contains(&("Method".to_string(), 4)));
    let edges: Vec<(String, u64)> = v["report"]["edges_by_type"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p[0].as_str().unwrap().to_string(), p[1].as_u64().unwrap()))
        .collect();
    // SP3 Task 12: `build.rs` não monta mais CALLS (nem same-file nem
    // cross-file) — a pipeline de resolução real (Tasks 5-11, orquestrada
    // por `pipeline::analyze`) substitui o tier-1 por nome. Nesta fixture
    // (sem imports entre arquivos), a resolução real produz 8 CALLS: 6
    // free-calls/receiver-bound same-file (top->helper, greet->top,
    // run->format, greet->decorate, shout->decorate, tick->log) + 1
    // `new App()` (boot->App, via free-call scope-chain + Class→Class
    // fallback, já que App não tem constructor explícito) + 1 HOTFIX
    // (fast-follow SP3 #2, struct-literal Rust: `Engine { count: 0 }` em
    // `main.rs` agora também é um call site implícito, main->Struct:Engine,
    // via free-call scope-chain — mesmo mecanismo do `new App()` acima,
    // ver `crates/ingest/src/languages.rs`/`parse.rs`). O antigo
    // `boot->run` (`new App().run()`) NÃO resolve mais — receiver composto
    // com `(` não é um dos 8 casos suportados por `receiver_calls`
    // (YAGNI documentado ali) nem alcançável pelo resolvedor genérico
    // (Passo 1 não encontra "run" léxicamente fora da classe App; Passo 2
    // não reconhece "new App()" como identificador) — mesmo diff já
    // refletido em `crates/ingest/tests/golden/edges.jsonl`.
    assert!(edges.contains(&("CALLS".to_string(), 8)));
}

#[test]
fn analyze_reports_insight_and_persists_it() {
    // SP6 Task 5: a fase de insight roda por padrão (sem flag) e o report
    // traz o bloco `insight` + `insight_ms`. A fixture tem a cadeia
    // greet→top→helper (3 steps, minSteps=3) → >=1 processo detectável, e
    // o cluster de a.py tem >=2 símbolos → >=1 community.
    let repo = copy_fixture();
    let home = tempfile::tempdir().unwrap();
    let out = bin()
        .env("CARTOENGRAM_HOME", home.path())
        .arg("analyze")
        .arg(repo.path())
        .arg("--json")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let ins = &v["insight"];
    assert!(ins["communities"].as_u64().unwrap() >= 1, "{v}");
    assert!(ins["processes"].as_u64().unwrap() >= 1, "{v}");
    assert!(ins["entry_points"].as_u64().unwrap() >= 1, "{v}");
    ins["modularity"].as_f64().expect("modularity numérica");
    v["insight_ms"].as_u64().expect("insight_ms presente");
    // e as rows atravessaram o persist (contadores do PersistStats)
    assert!(
        v["db"]["insight_nodes_copied"].as_u64().unwrap() >= 2,
        "{v}"
    );
    assert!(
        v["db"]["insight_edges_copied"].as_u64().unwrap() >= 3,
        "{v}"
    );

    // report texto também menciona o bloco
    let out = bin()
        .env("CARTOENGRAM_HOME", home.path())
        .arg("analyze")
        .arg(repo.path())
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("insight: communities="), "{text}");
}

#[test]
fn analyze_reports_surface_and_persists_it() {
    // SP7 T6: a fase de surface roda por padrão e o report traz o bloco
    // `surface {routes, tools, fetch_edges}` + `surface_ms`; as rows
    // atravessam o persist (contadores surface_* do PersistStats).
    let repo = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(repo.path().join("app/api/users")).unwrap();
    std::fs::write(
        repo.path().join("app/api/users/route.ts"),
        "export function GET() { return Response.json([]); }\n",
    )
    .unwrap();
    std::fs::write(
        repo.path().join("consumer.ts"),
        "export function load() { return fetch('/api/users'); }\n",
    )
    .unwrap();
    std::fs::write(
        repo.path().join("backend_app.py"),
        "@app.route('/hello')\ndef hello():\n    return 'hi'\n",
    )
    .unwrap();
    std::fs::create_dir_all(repo.path().join("src/mcp")).unwrap();
    std::fs::write(
        repo.path().join("src/mcp/tools.ts"),
        "export const TOOLS = [{ name: 'query_codebase', description: 'Busca', inputSchema: {} }];\n",
    )
    .unwrap();

    let home = tempfile::tempdir().unwrap();
    let out = bin()
        .env("CARTOENGRAM_HOME", home.path())
        .arg("analyze")
        .arg(repo.path())
        .arg("--json")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let surface = &v["surface"];
    assert_eq!(surface["routes"].as_u64(), Some(2), "{v}");
    assert_eq!(surface["tools"].as_u64(), Some(1), "{v}");
    assert_eq!(surface["fetch_edges"].as_u64(), Some(1), "{v}");
    v["surface_ms"].as_u64().expect("surface_ms presente");
    assert_eq!(v["db"]["surface_nodes_copied"].as_u64(), Some(3), "{v}");
    // 2 HANDLES_ROUTE + 1 HANDLES_TOOL + 1 FETCHES (ENTRY_POINT_OF depende
    // de processo real — este repo mínimo não tem cadeia de 3 calls).
    assert_eq!(v["db"]["surface_edges_copied"].as_u64(), Some(4), "{v}");

    // report texto também menciona o bloco
    let out = bin()
        .env("CARTOENGRAM_HOME", home.path())
        .arg("analyze")
        .arg(repo.path())
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("surface: routes=2 tools=1 fetch_edges=1"),
        "{text}"
    );
}

#[test]
fn out_dir_is_deterministic_across_runs_and_threads() {
    let repo = copy_fixture();
    let home = tempfile::tempdir().unwrap();
    let d1 = tempfile::tempdir().unwrap();
    let d2 = tempfile::tempdir().unwrap();
    assert!(
        bin()
            .env("CARTOENGRAM_HOME", home.path())
            .arg("analyze")
            .arg(repo.path())
            .arg("--out")
            .arg(d1.path())
            .status()
            .unwrap()
            .success()
    );
    assert!(
        bin()
            .env("CARTOENGRAM_HOME", home.path())
            .arg("analyze")
            .arg(repo.path())
            .arg("--out")
            .arg(d2.path())
            .arg("--threads")
            .arg("1")
            .status()
            .unwrap()
            .success()
    );
    for f in ["nodes.jsonl", "edges.jsonl"] {
        let a = std::fs::read(d1.path().join(f)).unwrap();
        let b = std::fs::read(d2.path().join(f)).unwrap();
        assert_eq!(a, b, "{f} divergiu entre execuções/threads");
    }
}

#[test]
fn missing_path_exits_1() {
    let out = bin()
        .arg("analyze")
        .arg("/caminho/inexistente")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&out.stderr).is_empty());
}

#[test]
fn bad_usage_exits_2() {
    let out = bin()
        .arg("analyze")
        .arg("--flag-inexistente")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn analyze_defaults_to_cwd() {
    let repo = copy_fixture();
    let home = tempfile::tempdir().unwrap();
    let out = bin()
        .current_dir(repo.path())
        .env("CARTOENGRAM_HOME", home.path())
        .arg("analyze")
        .arg("--json")
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let labels = v["report"]["nodes_by_label"].as_array().unwrap();
    assert!(labels.iter().any(|p| p[0] == "File" && p[1] == 5));
}
