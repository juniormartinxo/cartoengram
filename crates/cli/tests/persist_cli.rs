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
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["persist_ms"].as_u64().is_some());
    assert!(v["db"]["nodes_copied"].as_u64().unwrap() > 0);
    // O engine lbug guarda a DB como um ARQUIVO único (confirmado empiricamente
    // na Task 5 — não um diretório, ao contrário do que a redação original do
    // brief supunha).
    assert!(repo.path().join(".cartoengram/lbug").is_file());
    assert!(repo.path().join(".cartoengram/cartoengram.json").is_file());

    // list mostra o repo
    let l = bin()
        .env("CARTOENGRAM_HOME", home.path())
        .arg("list")
        .output()
        .unwrap();
    assert!(l.status.success());
    let stdout = String::from_utf8_lossy(&l.stdout);
    assert!(
        stdout.contains(
            &repo
                .path()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_string()
        )
    );
}

#[test]
fn gitignore_courtesy_appends_once() {
    let repo = tempfile::tempdir().unwrap();
    std::fs::copy(fixture().join("a.py"), repo.path().join("a.py")).unwrap();
    std::fs::write(repo.path().join(".gitignore"), "target/\n").unwrap();
    let home = tempfile::tempdir().unwrap();
    for _ in 0..2 {
        assert!(
            bin()
                .env("CARTOENGRAM_HOME", home.path())
                .arg("analyze")
                .arg(repo.path())
                .status()
                .unwrap()
                .success()
        );
    }
    let gi = std::fs::read_to_string(repo.path().join(".gitignore")).unwrap();
    assert_eq!(gi.matches(".cartoengram/").count(), 1, "append idempotente");
}
