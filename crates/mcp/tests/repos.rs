//! Task 3 (SP4): RepoManager (resolução via registry + reopen-on-swap) e
//! staleness (lastCommit vs HEAD).

use cartoengram_ingest::{AnalyzeOptions, analyze};
use cartoengram_mcp::repos::RepoManager;
use cartoengram_mcp::staleness;
use cartoengram_store::{PersistContext, persist};
use std::path::{Path, PathBuf};

const FIXTURE_FILES: &[&str] = &["a.py", "lib.ts", "comp.tsx", "app.js", "main.rs"];

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

/// Copia a fixture para `root` e indexa com o layout de produção
/// (`<root>/.cartoengram`), registrando em `registry`.
fn index_repo(root: &Path, registry: &Path, name: &str) {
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

fn count_files(mgr: &RepoManager, repo: Option<&str>) -> serde_json::Value {
    let r = mgr.resolve(repo).unwrap();
    let rows = r
        .handle
        .query("MATCH (f:File) RETURN COUNT(*)")
        .unwrap()
        .rows;
    rows[0][0].clone()
}

#[test]
fn resolve_by_name_path_single_and_cwd() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    let repo_a = tmp.path().join("alpha");
    index_repo(&repo_a, &registry, "alpha");

    // único indexado: resolve(None) acha
    let mgr = RepoManager::new(registry.clone(), tmp.path().to_path_buf());
    assert_eq!(mgr.resolve(None).unwrap().name, "alpha");

    // segundo repo torna None ambíguo — a menos que o cwd desambigue
    let repo_b = tmp.path().join("beta");
    index_repo(&repo_b, &registry, "beta");

    let mgr = RepoManager::new(registry.clone(), tmp.path().to_path_buf());
    // por nome
    assert_eq!(mgr.resolve(Some("beta")).unwrap().name, "beta");
    // por path
    assert_eq!(
        mgr.resolve(Some(repo_a.to_str().unwrap())).unwrap().name,
        "alpha"
    );
    // ambíguo (cwd = tmp, fora de ambos) → erro listando os nomes
    let e = mgr.resolve(None).unwrap_err().to_string();
    assert!(e.contains("alpha") && e.contains("beta"), "{e}");

    // cwd DENTRO de beta (subdir) desambigua
    let sub = repo_b.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    let mgr = RepoManager::new(registry.clone(), sub);
    assert_eq!(mgr.resolve(None).unwrap().name, "beta");

    // nome desconhecido → erro listando os disponíveis
    let e = mgr.resolve(Some("gamma")).unwrap_err().to_string();
    assert!(e.contains("alpha") && e.contains("beta"), "{e}");
}

#[test]
fn orphan_registry_entry_is_actionable_and_registry_untouched() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    let repo = tmp.path().join("gone");
    index_repo(&repo, &registry, "gone");
    std::fs::remove_dir_all(repo.join(".cartoengram")).unwrap();

    let mgr = RepoManager::new(registry.clone(), tmp.path().to_path_buf());
    let e = mgr.resolve(Some("gone")).unwrap_err().to_string();
    assert!(e.contains("analyze"), "{e}");
    // registry intocado (nunca remoção silenciosa)
    assert_eq!(cartoengram_store::list_repos(&registry).unwrap().len(), 1);
}

#[test]
fn reopen_on_swap_detects_new_index() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    let repo = tmp.path().join("swapee");
    index_repo(&repo, &registry, "swapee");

    let mgr = RepoManager::new(registry.clone(), tmp.path().to_path_buf());
    assert_eq!(count_files(&mgr, Some("swapee")), serde_json::json!(5));
    assert_eq!(mgr.reopen_count(), 0);

    // re-persist: atomic swap troca o arquivo lbug por baixo do handle aberto
    index_repo(&repo, &registry, "swapee");

    assert_eq!(count_files(&mgr, Some("swapee")), serde_json::json!(5));
    assert_eq!(mgr.reopen_count(), 1, "swap deveria forçar exatamente 1 reopen");

    // sem novo swap, não há novo reopen
    assert_eq!(count_files(&mgr, Some("swapee")), serde_json::json!(5));
    assert_eq!(mgr.reopen_count(), 1);
}

// ─── staleness ───────────────────────────────────────────────────────────

fn git(root: &Path, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .args(args)
        .current_dir(root)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?} falhou");
}

#[test]
fn staleness_tracks_head_vs_last_commit() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    std::fs::write(root.join("f.txt"), "1").unwrap();
    git(root, &["init", "-q"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "c1"]);
    let head1 = cartoengram_store::git_head(root).unwrap();

    // índice no HEAD → fresco
    let s = staleness::check(root, Some(&head1));
    assert!(!s.is_stale && s.commits_behind.is_none() && s.hint.is_none());

    // um commit à frente → stale, 1 atrás, hint acionável
    std::fs::write(root.join("f.txt"), "2").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "c2"]);
    let s = staleness::check(root, Some(&head1));
    assert!(s.is_stale);
    assert_eq!(s.commits_behind, Some(1));
    assert!(s.hint.as_deref().unwrap().contains("analyze"), "{s:?}");
}

#[test]
fn staleness_quiet_without_git_or_last_commit() {
    let tmp = tempfile::tempdir().unwrap();
    // sem git e sem lastCommit → nunca stale, nunca erro
    let s = staleness::check(tmp.path(), None);
    assert!(!s.is_stale && s.commits_behind.is_none() && s.hint.is_none());
    let s = staleness::check(tmp.path(), Some("abc123"));
    assert!(!s.is_stale, "sem git agora → sem afirmação de staleness");
}
