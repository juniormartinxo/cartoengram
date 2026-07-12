//! Task 7 (SP4): resources `cartoengram://` — parse de URI, conteúdo YAML e
//! consistência com o DDL real do store (spec §7).

mod common;

use cartoengram_mcp::repos::RepoManager;
use cartoengram_mcp::resources;
use std::path::Path;

fn mgr(registry: &Path, cwd: &Path) -> RepoManager {
    RepoManager::new(registry.to_path_buf(), cwd.to_path_buf())
}

#[test]
fn parse_uri_accepts_valid_and_rejects_unknown() {
    use resources::{ParsedUri, RepoResourceKind};
    assert!(matches!(
        resources::parse_uri("cartoengram://repos").unwrap(),
        ParsedUri::Repos
    ));
    assert!(matches!(
        resources::parse_uri("cartoengram://setup").unwrap(),
        ParsedUri::Setup
    ));
    match resources::parse_uri("cartoengram://repo/fixa/context").unwrap() {
        ParsedUri::Repo {
            name,
            kind: RepoResourceKind::Context,
        } => assert_eq!(name, "fixa"),
        other => panic!("{other:?}"),
    }
    match resources::parse_uri("cartoengram://repo/fixa/schema").unwrap() {
        ParsedUri::Repo {
            name,
            kind: RepoResourceKind::Schema,
        } => assert_eq!(name, "fixa"),
        other => panic!("{other:?}"),
    }
    // SP6: clusters/processes/cluster/{x}/process/{x} agora são válidos
    match resources::parse_uri("cartoengram://repo/fixa/clusters").unwrap() {
        ParsedUri::Repo {
            name,
            kind: RepoResourceKind::Clusters,
        } => assert_eq!(name, "fixa"),
        other => panic!("{other:?}"),
    }
    match resources::parse_uri("cartoengram://repo/fixa/process/Login Flow").unwrap() {
        ParsedUri::Repo {
            name,
            kind: RepoResourceKind::ProcessDetail(detail),
        } => {
            assert_eq!(name, "fixa");
            assert_eq!(detail, "Login Flow");
        }
        other => panic!("{other:?}"),
    }
    for bad in [
        "cartoengram://nope",
        "cartoengram://repo/fixa",
        "cartoengram://repo/fixa/cluster/", // detail vazio
        "gitnexus://repos",
        "not a uri",
    ] {
        let e = resources::parse_uri(bad).unwrap_err().to_string();
        assert!(
            e.contains("cartoengram://repos"),
            "erro deve listar URIs: {e}"
        );
    }
}

#[tokio::test]
async fn repos_and_context_resources_reflect_the_index() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    common::index_repo(&tmp.path().join("fixa"), &registry, "fixa");
    let m = mgr(&registry, tmp.path());

    let repos = resources::read(&m, "cartoengram://repos").await.unwrap();
    assert!(repos.contains("name: \"fixa\""), "{repos}");
    assert!(repos.contains("files: 5"), "{repos}");
    assert!(
        !repos.contains("processes"),
        "sem processes até M5: {repos}"
    );

    let ctx = resources::read(&m, "cartoengram://repo/fixa/context")
        .await
        .unwrap();
    assert!(ctx.contains("project: fixa"), "{ctx}");
    assert!(ctx.contains("files: 5"), "{ctx}");
    assert!(ctx.contains("re_index"), "{ctx}");
    assert!(ctx.contains("cartoengram analyze"), "{ctx}");
    assert!(ctx.contains("tools_available"), "{ctx}");
    // índice fresco (sem git) → sem bloco de staleness
    assert!(!ctx.contains("staleness"), "{ctx}");

    let setup = resources::read(&m, "cartoengram://setup").await.unwrap();
    assert!(setup.contains("| `query` |"), "{setup}");
    assert!(setup.contains("cartoengram://repo/fixa/schema"), "{setup}");
}

#[tokio::test]
async fn context_resource_reports_staleness() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    let root = tmp.path().join("fixa");

    std::fs::create_dir_all(&root).unwrap();
    for f in common::FIXTURE_FILES {
        std::fs::copy(common::fixture().join(f), root.join(f)).unwrap();
    }
    let git = |args: &[&str]| {
        let ok = std::process::Command::new("git")
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(&root)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    };
    git(&["init", "-q"]);
    git(&["add", "."]);
    git(&["commit", "--no-verify", "-q", "-m", "c1"]);
    common::index_repo(&root, &registry, "fixa");
    // commit extra torna o índice stale
    std::fs::write(root.join("extra.txt"), "x").unwrap();
    git(&["add", "."]);
    git(&["commit", "--no-verify", "-q", "-m", "c2"]);

    let m = mgr(&registry, tmp.path());
    let ctx = resources::read(&m, "cartoengram://repo/fixa/context")
        .await
        .unwrap();
    assert!(ctx.contains("staleness:"), "{ctx}");
    assert!(ctx.contains("cartoengram analyze"), "{ctx}");
}

#[test]
fn schema_resource_is_consistent_with_the_real_ddl() {
    let schema = resources::schema_yaml();

    // toda tabela citada no bloco `nodes:` existe no DDL real (anti-drift)
    let ddl_tables: Vec<&str> = cartoengram_store::NODE_TABLE_DDL
        .iter()
        .map(|(name, _)| *name)
        .collect();
    let mut in_nodes = false;
    let mut checked = 0;
    for line in schema.lines() {
        if line.starts_with("nodes:") {
            in_nodes = true;
            continue;
        }
        if in_nodes {
            if let Some(rest) = line.strip_prefix("  - ") {
                let table = rest.split(':').next().unwrap().trim();
                assert!(
                    ddl_tables.contains(&table),
                    "schema resource cita tabela inexistente no DDL: {table}"
                );
                checked += 1;
            } else if !line.starts_with(' ') && !line.is_empty() {
                in_nodes = false;
            }
        }
    }
    assert!(checked >= 20, "poucas tabelas documentadas: {checked}");

    // tipos de aresta EMITIDOS hoje presentes; camadas inexistentes ausentes
    for emitted in [
        "CONTAINS",
        "DEFINES",
        "CALLS",
        "IMPORTS",
        "EXTENDS",
        "IMPLEMENTS",
        "ACCESSES",
        "METHOD_OVERRIDES",
        "METHOD_IMPLEMENTS",
    ] {
        assert!(schema.contains(emitted), "falta {emitted}");
    }
    for absent in ["CFG", "TAINTED", "BasicBlock", "REACHING_DEF"] {
        assert!(!schema.contains(absent), "{absent} não existe na SP4");
    }
    // notas de degradação obrigatórias (SP6: Community/Process populados;
    // SP7: Route/Tool populados também — só Section segue vazia)
    assert!(schema.contains("MEMBER_OF"), "{schema}");
    assert!(schema.contains("STEP_IN_PROCESS"), "{schema}");
    for emitted in ["HANDLES_ROUTE", "HANDLES_TOOL", "FETCHES", "ENTRY_POINT_OF"] {
        assert!(schema.contains(emitted), "falta {emitted}: {schema}");
    }
    assert!(
        !schema.contains("Route: created in the DDL, EMPTY"),
        "Route deixou de estar vazia no SP7: {schema}"
    );
    assert!(
        schema.contains("Section: created in the DDL, EMPTY"),
        "Section continua vazia (markdown não parseado): {schema}"
    );
    assert!(schema.contains("CodeRelation"), "{schema}");
}
