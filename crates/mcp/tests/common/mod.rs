//! Helpers compartilhados dos testes de integração do crate mcp.

use cartoengram_ingest::{AnalyzeOptions, analyze};
use cartoengram_store::{PersistContext, persist};
use std::path::{Path, PathBuf};

pub const FIXTURE_FILES: &[&str] = &["a.py", "lib.ts", "comp.tsx", "app.js", "main.rs"];

pub fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

/// Copia a fixture para `root` e indexa com o layout de produção
/// (`<root>/.cartoengram`), registrando em `registry`.
pub fn index_repo(root: &Path, registry: &Path, name: &str) {
    std::fs::create_dir_all(root).unwrap();
    for f in FIXTURE_FILES {
        std::fs::copy(fixture().join(f), root.join(f)).unwrap();
    }
    let (graph, _) = analyze(root, &AnalyzeOptions::default()).unwrap();
    persist(
        &graph,
        &PersistContext {
            repo_root: root.to_path_buf(),
            dest_dir: root.join(".cartoengram"),
            repo_name: name.into(),
            last_commit: cartoengram_store::git_head(root),
            registry_dir: registry.to_path_buf(),
            fail_before_swap: false,
        },
    )
    .unwrap();
}
