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
    // SP3 Task 10: `new App()` (em app.js) agora também é um `RefSite::Call`
    // (extensão de `new_expression` em languages.rs/parse.rs) — o pass SP1
    // (build.rs, tier-1 same-file, ainda ativo até a Task 12) passa a
    // enxergar mais 1 aresta CALLS (boot -> App), subindo de 8 para 9. Mesmo
    // efeito já refletido em `crates/ingest/tests/golden/edges.jsonl`.
    assert!(edges.contains(&("CALLS".to_string(), 9)));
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
