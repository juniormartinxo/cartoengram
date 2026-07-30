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
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout não é JSON: {e}\n{}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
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
    let v = json_of(
        &bin(&home)
            .args(["context", "top", "--content"])
            .output()
            .unwrap(),
    );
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
    let v = json_of(
        &bin(&home)
            .args(["context", "--uid", &uid])
            .output()
            .unwrap(),
    );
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
    assert!(
        stderr(&out).contains("direction must be"),
        "{}",
        stderr(&out)
    );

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
    let v = json_of(
        &bin(&home)
            .args(["trace", "top", "helper"])
            .output()
            .unwrap(),
    );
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
