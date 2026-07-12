//! Task 7 (SP4): caixa-preta do subcomando `cartoengram mcp` via processo real
//! — pureza do stdout (só JSON-RPC), handshake, tools/list com as 7 tools e
//! shutdown limpo no fechamento do stdin (Global Constraint do plano).

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_cartoengram"))
}

const EXPECTED_TOOLS: &[&str] = &[
    "query",
    "context",
    "impact",
    "cypher",
    "trace",
    "list_repos",
    "detect_changes",
    // SP7: superfície de API (routes/tools MCP)
    "route_map",
    "tool_map",
];

#[test]
fn mcp_stdio_is_pure_jsonrpc_with_all_nine_tools() {
    let repo = tempfile::tempdir().unwrap();
    for f in ["a.py", "lib.ts", "comp.tsx", "app.js", "main.rs"] {
        std::fs::copy(fixture().join(f), repo.path().join(f)).unwrap();
    }
    let home = tempfile::tempdir().unwrap();

    // indexa via binário (caixa-preta de ponta a ponta)
    let out = bin()
        .env("CARTOENGRAM_HOME", home.path())
        .arg("analyze")
        .arg(repo.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let mut child = bin()
        .env("CARTOENGRAM_HOME", home.path())
        .current_dir(repo.path())
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();

    // reader em thread: cada linha do stdout DEVE parsear como JSON
    let (tx, rx) = mpsc::channel::<String>();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if line.trim().is_empty() {
                continue;
            }
            let _ = tx.send(line);
        }
    });

    let send = |stdin: &mut std::process::ChildStdin, msg: serde_json::Value| {
        let mut s = msg.to_string();
        s.push('\n');
        stdin.write_all(s.as_bytes()).unwrap();
        stdin.flush().unwrap();
    };

    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "blackbox-test", "version": "0"}
        }}),
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "list_repos", "arguments": {}
        }}),
    );

    // coleta respostas 1..=3 com timeout; TODA linha precisa ser JSON válido
    let mut responses: std::collections::HashMap<u64, serde_json::Value> =
        std::collections::HashMap::new();
    let deadline = Instant::now() + Duration::from_secs(30);
    while responses.len() < 3 && Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(line) => {
                let v: serde_json::Value = serde_json::from_str(&line)
                    .unwrap_or_else(|e| panic!("stdout poluído (não-JSON): {e}\n{line}"));
                if let Some(id) = v["id"].as_u64() {
                    responses.insert(id, v);
                }
            }
            Err(_) => break,
        }
    }

    let init = responses.get(&1).expect("sem resposta do initialize");
    assert_eq!(init["result"]["serverInfo"]["name"], "cartoengram");

    let tools = responses.get(&2).expect("sem resposta do tools/list");
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for expected in EXPECTED_TOOLS {
        assert!(
            names.contains(expected),
            "falta a tool {expected}: {names:?}"
        );
    }
    assert_eq!(
        names.len(),
        EXPECTED_TOOLS.len(),
        "tools inesperadas: {names:?}"
    );

    let list = responses.get(&3).expect("sem resposta do list_repos");
    let text = list["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("\"total\": 1"), "{text}");

    // fechar stdin → shutdown limpo com exit 0
    drop(stdin);
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(st) = child.try_wait().unwrap() {
            break st;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("servidor não terminou após EOF no stdin");
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(status.success(), "exit != 0: {status:?}");
    reader.join().unwrap();
}
