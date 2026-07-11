//! SP5 Task 6: `cartoengram query` — híbrida quando o índice tem vetores,
//! BM25-only com nota acionável quando não tem.

use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

fn model_cache() -> PathBuf {
    let home = std::env::var_os("HOME").unwrap();
    PathBuf::from(home).join(".cartoengram/models")
}

fn bin(home: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_cartoengram"));
    c.env("CARTOENGRAM_HOME", home)
        .env("CARTOENGRAM_MODEL_CACHE", model_cache());
    c
}

fn setup(tmp: &Path, embeddings: bool) -> PathBuf {
    let repo = tmp.join("fixa");
    std::fs::create_dir_all(&repo).unwrap();
    for f in ["a.py", "lib.ts", "comp.tsx", "app.js", "main.rs"] {
        std::fs::copy(fixture().join(f), repo.join(f)).unwrap();
    }
    let home = tmp.join("home");
    let mut cmd = bin(&home);
    cmd.arg("analyze").arg(&repo);
    if embeddings {
        cmd.arg("--embeddings");
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    home
}

#[test]
fn query_hybrid_json_and_text() {
    let tmp = tempfile::tempdir().unwrap();
    let home = setup(tmp.path(), true);

    // --json: payload da spec §5.4, fontes híbridas
    let out = bin(&home)
        .args(["query", "helper function that doubles a value", "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["note"].as_str().unwrap().contains("hybrid"), "{v}");
    let symbols = v["symbols"].as_array().unwrap();
    assert!(!symbols.is_empty(), "{v}");
    // pelo menos um resultado veio do lado semântico (modelo real)
    assert!(
        symbols.iter().any(|s| {
            s["sources"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x == "semantic")
        }),
        "{v}"
    );

    // texto: rank legível + kind filtra
    let out = bin(&home)
        .args(["query", "greet", "--kind", "Method"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("(Method)"), "{text}");
    assert!(!text.contains("(Function)"), "{text}");
}

#[test]
fn query_without_vectors_is_bm25_only_with_note() {
    let tmp = tempfile::tempdir().unwrap();
    let home = setup(tmp.path(), false);

    let out = bin(&home)
        .args(["query", "top", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["note"].as_str().unwrap().contains("BM25-only"), "{v}");
    assert_eq!(v["symbols"][0]["name"], "top");
    assert_eq!(v["symbols"][0]["sources"], serde_json::json!(["bm25"]));
}
