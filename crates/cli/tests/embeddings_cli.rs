//! SP5 Task 6: fase de embeddings do analyze via binário real — geração
//! opt-in, preservação incremental por contentHash, cap e drop.
//!
//! Usa o MODELO REAL: `CARTOENGRAM_MODEL_CACHE` aponta para o cache fixo da
//! máquina (~/.cartoengram/models), já populado pelo spike — sem redownload.

use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

fn model_cache() -> PathBuf {
    let home = std::env::var_os("HOME").unwrap();
    PathBuf::from(home).join(".cartoengram/models")
}

fn analyze(repo: &Path, home: &Path, extra: &[&str]) -> serde_json::Value {
    let out = Command::new(env!("CARGO_BIN_EXE_cartoengram"))
        .env("CARTOENGRAM_HOME", home)
        .env("CARTOENGRAM_MODEL_CACHE", model_cache())
        .arg("analyze")
        .arg(repo)
        .arg("--json")
        .args(extra)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn embeddings_lifecycle_generate_preserve_incremental_drop_cap() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("fixa");
    std::fs::create_dir_all(&repo).unwrap();
    for f in ["a.py", "lib.ts", "comp.tsx", "app.js", "main.rs"] {
        std::fs::copy(fixture().join(f), repo.join(f)).unwrap();
    }
    let home = tmp.path().join("home");

    // 1. geração opt-in
    let v = analyze(&repo, &home, &["--embeddings"]);
    let generated = v["embeddings"]["generated"].as_u64().unwrap();
    assert!(generated > 0, "{v}");
    assert_eq!(v["embeddings"]["pending"], 0, "{v}");
    assert_eq!(v["embeddings"]["reused"], 0);
    assert_eq!(v["model"], "snowflake-arctic-embed-xs");
    assert_eq!(v["db"]["embeddings_copied"].as_u64().unwrap(), generated);

    // 2. re-analyze SEM flag → preservação total, zero geração
    let v = analyze(&repo, &home, &[]);
    assert_eq!(v["embeddings"]["generated"], 0, "{v}");
    assert_eq!(v["embeddings"]["reused"].as_u64().unwrap(), generated);
    assert_eq!(v["embeddings"]["pending"], 0);

    // 3. edição em 1 arquivo + --embeddings → incremental (poucos gerados)
    let a_py = std::fs::read_to_string(repo.join("a.py")).unwrap();
    std::fs::write(
        repo.join("a.py"),
        a_py.replace("return y * 2", "return y * 3"),
    )
    .unwrap();
    let v = analyze(&repo, &home, &["--embeddings"]);
    let regen = v["embeddings"]["generated"].as_u64().unwrap();
    let reused = v["embeddings"]["reused"].as_u64().unwrap();
    assert!(
        regen > 0 && regen < generated,
        "só o afetado re-embeda: {v}"
    );
    assert!(reused > 0, "o resto reusa: {v}");
    assert_eq!(regen + reused, generated, "total estável: {v}");

    // 4. cap de nós bloqueia geração mas PRESERVA
    std::fs::write(repo.join("a.py"), &a_py).unwrap(); // nova pendência
    let v = analyze(
        &repo,
        &home,
        &["--embeddings", "--embeddings-node-limit", "1"],
    );
    assert_eq!(v["embeddings"]["skipped_by_cap"], true, "{v}");
    assert_eq!(v["embeddings"]["generated"], 0);
    assert!(v["embeddings"]["pending"].as_u64().unwrap() > 0);
    assert!(v["embeddings"]["reused"].as_u64().unwrap() > 0);

    // 5. drop zera tudo
    let v = analyze(&repo, &home, &["--drop-embeddings"]);
    assert_eq!(v["embeddings"]["generated"], 0);
    assert_eq!(v["embeddings"]["reused"], 0);
    assert_eq!(v["db"]["embeddings_copied"], 0);
}
