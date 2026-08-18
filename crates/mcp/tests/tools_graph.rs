//! Task 5 (SP4): tools `context` (360° categorizado) e `trace` (shortest path
//! CALLS+HAS_METHOD) com resolução de símbolo compartilhada — spec §5.
//!
//! Asserts derivados do golden do ingest (tests/golden/edges.jsonl):
//! `top`→`helper` CALLS 0.85; `greet` (Method a.py) → `top` CALLS 0.85;
//! `greet` é ambíguo (Method em a.py@8, Function em lib.ts@1).

mod common;

use common::{call, payload, start};

async fn fixture_server() -> (
    tempfile::TempDir,
    common::Client,
    tokio::task::JoinHandle<()>,
) {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    common::index_repo(&tmp.path().join("fixa"), &registry, "fixa");
    let (client, server) = start(&registry, tmp.path()).await;
    (tmp, client, server)
}

#[tokio::test]
async fn context_categorizes_refs_both_directions() {
    let (_tmp, client, server) = fixture_server().await;

    let (err, text) = call(&client, "context", serde_json::json!({"name": "top"})).await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["symbol"]["name"], "top");
    assert_eq!(p["symbol"]["kind"], "Function");

    // outgoing: top -CALLS-> helper (0.85)
    let out_calls = p["outgoing"]["calls"].as_array().unwrap();
    assert_eq!(out_calls.len(), 1, "{p}");
    assert_eq!(out_calls[0]["name"], "helper");
    assert_eq!(out_calls[0]["confidence"], 0.85);

    // incoming: greet -CALLS-> top; DEFINES do File cai em `other` com type
    let in_calls = p["incoming"]["calls"].as_array().unwrap();
    assert_eq!(in_calls.len(), 1);
    assert_eq!(in_calls[0]["name"], "greet");
    let in_other = p["incoming"]["other"].as_array().unwrap();
    assert!(
        in_other.iter().any(|r| r["type"] == "DEFINES"),
        "DEFINES visível em other: {p}"
    );

    // counts consistentes com as categorias
    assert_eq!(p["counts"]["outgoing"]["calls"], 1);
    assert_eq!(p["counts"]["incoming"]["calls"], 1);

    // include_content devolve o span real
    let (err, text) = call(
        &client,
        "context",
        serde_json::json!({"name": "top", "include_content": true}),
    )
    .await;
    assert!(!err);
    let p = payload(&text);
    assert!(p["symbol"]["content"].as_str().unwrap().contains("def top"));

    let _ = client.cancel().await;
    server.abort();
}

/// Hotfix SP8 (bug pré-existente do SP4): as queries outgoing/incoming de
/// `context` não tinham ORDER BY, então a ordem dos refs dentro de cada
/// categoria vazava a ordem de chegada do engine — não-determinística sob
/// concorrência. `top` tem outgoing.other com exatamente 2 arestas de
/// categorias diferentes por natureza (MEMBER_OF→comm_0 e
/// STEP_IN_PROCESS→proc_0_greet, ambas do canal de insight), o que expõe o
/// bug: sem ORDER BY, a ordem entre elas varia entre chamadas. Aqui `m.id`
/// sozinho já desempata as duas rows (nós de tabelas diferentes, ids
/// diferentes) — não é o caso geral (ver `context.rs`, comentário da
/// query, para o caso de rows empatando em `m.id`/`r.type`).
#[tokio::test]
async fn context_outgoing_other_is_deterministically_ordered_by_target_uid() {
    let (_tmp, client, server) = fixture_server().await;

    let (err, text) = call(&client, "context", serde_json::json!({"name": "top"})).await;
    assert!(!err, "{text}");
    let p = payload(&text);

    let other = p["outgoing"]["other"].as_array().unwrap();
    assert_eq!(other.len(), 2, "{p}");
    let uids: Vec<&str> = other.iter().map(|r| r["uid"].as_str().unwrap()).collect();
    assert_eq!(uids, vec!["comm_0", "proc_0_greet"], "{p}");

    let _ = client.cancel().await;
    server.abort();
}

/// Espelho do teste acima para `incoming` (finding menor da review): `lib.ts`
/// define `greet`/`shout`, ambas chamando `decorate` (free-call same-file,
/// scope-chain) — `decorate` tem exatamente 2 arestas em `incoming.calls`,
/// de dois callers distintos (`m.id` diferente já desempata).
#[tokio::test]
async fn context_incoming_calls_is_deterministically_ordered_by_caller_uid() {
    let (_tmp, client, server) = fixture_server().await;

    let (err, text) = call(&client, "context", serde_json::json!({"name": "decorate"})).await;
    assert!(!err, "{text}");
    let p = payload(&text);

    let calls = p["incoming"]["calls"].as_array().unwrap();
    assert_eq!(calls.len(), 2, "{p}");
    let uids: Vec<&str> = calls.iter().map(|r| r["uid"].as_str().unwrap()).collect();
    assert_eq!(
        uids,
        vec!["Function:lib.ts:greet@1", "Function:lib.ts:shout@15"],
        "{p}"
    );

    let _ = client.cancel().await;
    server.abort();
}

#[tokio::test]
async fn context_disambiguates_and_suggests() {
    let (_tmp, client, server) = fixture_server().await;

    // `greet` existe como Method (a.py) e Function (lib.ts) → candidates,
    // nunca escolha silenciosa; desempate determinístico por filePath
    let (err, text) = call(&client, "context", serde_json::json!({"name": "greet"})).await;
    assert!(!err, "{text}");
    let p = payload(&text);
    let cands = p["candidates"].as_array().unwrap();
    assert_eq!(cands.len(), 2, "{p}");
    assert_eq!(cands[0]["symbol"]["filePath"], "a.py");
    assert_eq!(cands[1]["symbol"]["filePath"], "lib.ts");

    // file_path desambigua
    let (err, text) = call(
        &client,
        "context",
        serde_json::json!({"name": "greet", "file_path": "lib.ts"}),
    )
    .await;
    assert!(!err);
    assert_eq!(payload(&text)["symbol"]["kind"], "Function");

    // kind desambigua
    let (err, text) = call(
        &client,
        "context",
        serde_json::json!({"name": "greet", "kind": "Method"}),
    )
    .await;
    assert!(!err);
    assert_eq!(payload(&text)["symbol"]["filePath"], "a.py");

    // uid é lookup direto de zero ambiguidade
    let (err, text) = call(
        &client,
        "context",
        serde_json::json!({"uid": "Function:a.py:top@1"}),
    )
    .await;
    assert!(!err);
    assert_eq!(payload(&text)["symbol"]["name"], "top");

    // não encontrado → suggestions por substring (helpe → helper)
    let (err, text) = call(&client, "context", serde_json::json!({"name": "helpe"})).await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["found"], false);
    assert!(
        p["suggestions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "helper"),
        "{p}"
    );

    let _ = client.cancel().await;
    server.abort();
}

#[tokio::test]
async fn trace_shortest_path_and_no_path() {
    let (_tmp, client, server) = fixture_server().await;

    // greet -CALLS-> top -CALLS-> helper (kind desambigua o from)
    let (err, text) = call(
        &client,
        "trace",
        serde_json::json!({"from": "greet", "from_file": "a.py", "to": "helper"}),
    )
    .await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["found"], true, "{p}");
    let hops = p["hops"].as_array().unwrap();
    assert_eq!(hops.len(), 3);
    assert_eq!(hops[0]["name"], "greet");
    assert_eq!(hops[1]["name"], "top");
    assert_eq!(hops[2]["name"], "helper");
    let edges = p["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 2);
    assert_eq!(edges[0]["type"], "CALLS");
    assert_eq!(edges[0]["confidence"], 0.85);

    // sem caminho na direção pedida → furthest + found false
    let (err, text) = call(
        &client,
        "trace",
        serde_json::json!({"from": "helper", "to": "top"}),
    )
    .await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["found"], false);
    assert_eq!(p["furthest"]["name"], "helper");
    assert_eq!(p["furthest"]["depth"], 0);

    // maxDepth menor que o caminho real → não encontrado
    let (err, text) = call(
        &client,
        "trace",
        serde_json::json!({"from": "greet", "from_file": "a.py", "to": "helper", "maxDepth": 1}),
    )
    .await;
    assert!(!err);
    assert_eq!(payload(&text)["found"], false);

    // to ausente → erro (destination-trace é cross-repo, fora da v1)
    let (err, _) = call(&client, "trace", serde_json::json!({"from": "greet"})).await;
    assert!(err);

    let _ = client.cancel().await;
    server.abort();
}

#[tokio::test]
async fn file_path_que_nao_casa_nao_apaga_simbolo_unico() {
    let (_tmp, client, server) = fixture_server().await;

    // `top` é único no grafo. Um `file_path` que não casa arquivo nenhum é
    // hint ruim, não veredito: a resposta tem de ser a mesma que sem hint.
    let (err, text) = call(
        &client,
        "context",
        serde_json::json!({"name": "top", "file_path": "src/a.py"}),
    )
    .await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["symbol"]["name"], "top", "{p}");
    assert_eq!(p["symbol"]["filePath"], "a.py", "{p}");

    // Nome ambíguo + hint que não casa → candidatos (nunca escolha
    // silenciosa), e a nota NÃO pode mandar tentar de novo com `file_path`,
    // que é exatamente o que acabou de falhar.
    let (err, text) = call(
        &client,
        "context",
        serde_json::json!({"name": "greet", "file_path": "nao/existe"}),
    )
    .await;
    assert!(!err, "{text}");
    let p = payload(&text);
    assert_eq!(p["candidates"].as_array().unwrap().len(), 2, "{p}");
    assert!(
        p["note"].as_str().unwrap().contains("matched no file"),
        "nota deve dizer que o hint não casou: {p}"
    );

    // O relaxamento é do hint, não do nome: nome inexistente segue NotFound.
    let (err, text) = call(
        &client,
        "context",
        serde_json::json!({"name": "helpe", "file_path": "src/a.py"}),
    )
    .await;
    assert!(!err, "{text}");
    assert_eq!(payload(&text)["found"], false);

    let _ = client.cancel().await;
    server.abort();
}
