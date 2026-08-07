//! SP6 Task 2 — o teste-JUIZ do porte: a partição do Leiden Rust deve ser
//! IDÊNTICA (nó a nó, mesmo seed 0xc0de) à do vendored do oráculo rodando
//! via node. Dois modos: sem `CARTOENGRAM_REQUIRE_EQUIVALENCE=1`, a falta de
//! `node` ou do repo do GitNexus faz o teste PULAR com aviso em stderr; com a
//! var ligada, faz o teste FALHAR — porque as supressões de lint em
//! `crates/insight` dependem deste teste como controle compensatório, e sem
//! ele ficam sem verificação. O path do oráculo vem de
//! `CARTOENGRAM_GITNEXUS_DIR`, com default
//! `$HOME/apps/community/GitNexus/gitnexus`. O determinismo interno
//! (`leiden_is_internally_deterministic`) roda sempre, nos dois modos.

use cartoengram_insight::{LEIDEN_SEED, LeidenOpts, run_leiden};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// O que fazer com o teste-juiz. `Skip` só é alcançável sem require.
#[derive(Debug, PartialEq)]
enum Decision {
    Run,
    Skip(String),
    Fail(String),
}

/// Path do oráculo a partir dos valores JÁ LIDOS pelo chamador — pura.
///
/// Recebe a variável e o `HOME` como parâmetros em vez de ler `std::env`
/// internamente por um motivo concreto: o Rust roda os testes de um binário
/// em threads do MESMO processo, então env var é estado global compartilhado
/// e um teste que a mutasse contaminaria os outros. Com a leitura no
/// chamador, nenhum teste toca env.
///
/// Var ausente OU vazia ⇒ default HOME-relativo (mesma convenção de
/// `crates/bench/src/corpus.rs:14`). `CARTOENGRAM_GITNEXUS_DIR=` é acidente
/// comum de shell, e tratá-la como path válido produziria uma sondagem em
/// `vendor/leiden/index.cjs` relativo ao CWD — falha com diagnóstico confuso.
fn oracle_dir_from(var: Option<&str>, home: &str) -> PathBuf {
    match var {
        Some(s) if !s.is_empty() => PathBuf::from(s),
        _ => PathBuf::from(home).join("apps/community/GitNexus/gitnexus"),
    }
}

/// Decisão PURA — nenhum I/O, nenhuma leitura de env. É a tabela da spec
/// §4.1.1. `oracle_dir` entra só para a mensagem citar o path sondado
/// (requisito da §4.1.2) sem quebrar a pureza.
fn decide(vendored: bool, node: bool, require: bool, oracle_dir: &Path) -> Decision {
    if vendored && node {
        return Decision::Run;
    }
    let faltou = match (vendored, node) {
        (false, true) => format!(
            "o Leiden vendorizado do oráculo não foi encontrado em\n  {}",
            oracle_dir.join("vendor/leiden/index.cjs").display()
        ),
        (true, false) => "o `node` não foi encontrado no PATH".to_string(),
        (false, false) => format!(
            "nem o `node` no PATH nem o Leiden vendorizado do oráculo em\n  {}",
            oracle_dir.join("vendor/leiden/index.cjs").display()
        ),
        (true, true) => unreachable!("Run já retornou acima quando vendored && node"),
    };
    if require {
        Decision::Fail(format!(
            "equivalência EXIGIDA (CARTOENGRAM_REQUIRE_EQUIVALENCE=1) mas {faltou}\n\
             Aponte CARTOENGRAM_GITNEXUS_DIR para o checkout do GitNexus, ou desligue o\n\
             require para pular. Atenção: as supressões de lint (#[allow(...)]) em\n\
             crates/insight são justificadas por este teste ser o controle compensatório —\n\
             desligar o require deixa essas supressões sem verificação."
        ))
    } else {
        Decision::Skip(faltou)
    }
}

/// Path do oráculo resolvido do ambiente. Usado pela sondagem, pelo spawn do
/// `node` e pelo `analyze` do teste de escala real — um ponto só.
fn oracle_dir() -> PathBuf {
    let var = std::env::var("CARTOENGRAM_GITNEXUS_DIR").ok();
    let home = std::env::var("HOME").unwrap_or_default();
    oracle_dir_from(var.as_deref(), &home)
}

/// Regra da var de modo a partir do valor JÁ LIDO pelo chamador — pura, pelo
/// mesmo motivo de `oracle_dir_from`: env é estado global compartilhado entre
/// as threads de teste do mesmo binário. Exatamente `"1"` liga; qualquer
/// outro valor (`"true"`, `"yes"`, `"0"`, string vazia) ou ausência não liga
/// (spec §3).
fn require_from(var: Option<&str>) -> bool {
    var == Some("1")
}

/// Casca IMPURA: lê env, sonda disco e `node --version`, delega a `decide`.
fn oracle_decision() -> Decision {
    let dir = oracle_dir();
    let vendored = dir.join("vendor/leiden/index.cjs").exists();
    let node = Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    let require = require_from(
        std::env::var("CARTOENGRAM_REQUIRE_EQUIVALENCE")
            .ok()
            .as_deref(),
    );
    decide(vendored, node, require, &dir)
}

/// Roda o vendored via node; retorna (communities por nó, count, modularity).
fn run_vendored(nodes: usize, edges: &[(u32, u32)], resolution: f64) -> (Vec<u32>, usize, f64) {
    let runner = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/vendored_runner.mjs");
    let input = serde_json::json!({
        "nodes": nodes,
        "edges": edges.iter().map(|(a, b)| vec![*a, *b]).collect::<Vec<_>>(),
        "resolution": resolution,
    });
    let mut child = Command::new("node")
        .arg(&runner)
        .env("GITNEXUS_DIR", oracle_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn node");
    use std::io::Write;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().expect("node output");
    assert!(out.status.success(), "runner falhou");
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let mut communities = vec![0u32; nodes];
    for (k, c) in v["communities"].as_object().unwrap() {
        communities[k.parse::<usize>().unwrap()] = c.as_u64().unwrap() as u32;
    }
    (
        communities,
        v["count"].as_u64().unwrap() as usize,
        v["modularity"].as_f64().unwrap(),
    )
}

fn assert_equivalent(nodes: usize, edges: &[(u32, u32)], resolution: f64, label: &str) {
    let rust = run_leiden(
        nodes,
        edges,
        &LeidenOpts {
            resolution,
            seed: LEIDEN_SEED,
        },
    );
    let (js_communities, js_count, js_modularity) = run_vendored(nodes, edges, resolution);
    assert_eq!(
        rust.communities, js_communities,
        "[{label}] partição diverge do vendored"
    );
    assert_eq!(rust.count, js_count, "[{label}] count");
    assert!(
        (rust.modularity - js_modularity).abs() < 1e-9,
        "[{label}] modularity: rust {} vs js {}",
        rust.modularity,
        js_modularity
    );
}

/// Grafo pseudo-aleatório determinístico (LCG fixo — mesmo grafo sempre).
fn random_graph(nodes: usize, target_edges: usize) -> Vec<(u32, u32)> {
    let mut state = 0x1234_5678u64;
    let mut next = move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as u32
    };
    let mut seen = std::collections::HashSet::new();
    let mut edges = Vec::new();
    while edges.len() < target_edges {
        let a = next() % nodes as u32;
        let b = next() % nodes as u32;
        if a == b {
            continue;
        }
        let key = (a.min(b), a.max(b));
        if seen.insert(key) {
            edges.push((a, b));
        }
    }
    edges
}

#[test]
fn leiden_is_internally_deterministic() {
    let edges = random_graph(120, 360);
    let opts = LeidenOpts {
        resolution: 1.0,
        seed: LEIDEN_SEED,
    };
    let a = run_leiden(120, &edges, &opts);
    let b = run_leiden(120, &edges, &opts);
    assert_eq!(a.communities, b.communities);
    assert_eq!(a.modularity, b.modularity);
    assert!(
        a.count >= 2,
        "grafo aleatório não colapsa numa comunidade só"
    );
}

#[test]
fn equivalence_with_vendored_leiden() {
    match oracle_decision() {
        Decision::Run => {}
        Decision::Skip(why) => {
            eprintln!("AVISO: {why} — equivalência PULADA");
            return;
        }
        Decision::Fail(why) => panic!("{why}"),
    }

    // 1. dois K4 ligados por uma ponte
    let mut edges: Vec<(u32, u32)> = Vec::new();
    for c in [0u32, 4] {
        for i in 0..4 {
            for j in (i + 1)..4 {
                edges.push((c + i, c + j));
            }
        }
    }
    edges.push((3, 4));
    assert_equivalent(8, &edges, 1.0, "2xK4+ponte");

    // 2. grafo pseudo-aleatório médio
    let edges = random_graph(200, 600);
    assert_equivalent(200, &edges, 1.0, "random-200");

    // 3. resolution 2.0 (o large-mode do oráculo)
    let edges = random_graph(150, 500);
    assert_equivalent(150, &edges, 2.0, "random-150-r2");
}

/// Aceitação SP6 (Task 7): o teste-juiz em ESCALA REAL — o grafo de
/// clustering do GitNexus inteiro (analyze real) vai para o porte E para o
/// vendored via node; a partição tem que ser idêntica nó a nó.
/// `ignored` por custo (analyze completo); roda com `--ignored` na aceitação.
#[test]
#[ignore = "escala real (analyze do GitNexus + node) — roda na aceitação SP6"]
fn equivalence_on_the_real_gitnexus_graph() {
    match oracle_decision() {
        Decision::Run => {}
        Decision::Skip(why) => {
            eprintln!("AVISO: {why} — equivalência real PULADA");
            return;
        }
        Decision::Fail(why) => panic!("{why}"),
    }
    let (graph, _) = cartoengram_ingest::analyze(
        &oracle_dir(),
        &cartoengram_ingest::AnalyzeOptions::default(),
    )
    .expect("analyze do GitNexus real");
    let cg = cartoengram_insight::clustering_graph(&graph);
    eprintln!(
        "grafo real: {} membros, {} arestas, resolution {}",
        cg.members.len(),
        cg.edges.len(),
        cg.resolution
    );
    assert!(cg.members.len() > 1000, "corpus real esperado");
    assert_equivalent(cg.members.len(), &cg.edges, cg.resolution, "gitnexus-real");
}

// ─────────────────────────────────────────────────────────────────────
// Testes da decisão do juiz (spec §5). Nenhum deles lê env, disco ou
// processo — todos operam sobre `decide`/`oracle_dir_from`, que são puras.
// ─────────────────────────────────────────────────────────────────────

#[test]
fn decide_cobre_as_8_celulas_da_tabela() {
    let dir = std::path::Path::new("/tmp/oraculo");

    // vendored ✔ node ✔ — Run em ambos os modos
    assert_eq!(decide(true, true, false, dir), Decision::Run, "✔✔✖");
    assert_eq!(decide(true, true, true, dir), Decision::Run, "✔✔✔");

    // vendored ✖ node ✔ — a célula da §5.9
    assert!(
        matches!(decide(false, true, false, dir), Decision::Skip(_)),
        "✖✔✖"
    );
    assert!(
        matches!(decide(false, true, true, dir), Decision::Fail(_)),
        "✖✔✔"
    );

    // vendored ✔ node ✖
    assert!(
        matches!(decide(true, false, false, dir), Decision::Skip(_)),
        "✔✖✖"
    );
    assert!(
        matches!(decide(true, false, true, dir), Decision::Fail(_)),
        "✔✖✔"
    );

    // ambos ausentes
    assert!(
        matches!(decide(false, false, false, dir), Decision::Skip(_)),
        "✖✖✖"
    );
    assert!(
        matches!(decide(false, false, true, dir), Decision::Fail(_)),
        "✖✖✔"
    );
}

#[test]
fn fail_cita_o_path_sondado_e_o_nome_da_var() {
    let dir = std::path::Path::new("/nao/existe");
    let Decision::Fail(msg) = decide(false, true, true, dir) else {
        panic!("esperava Fail");
    };
    assert!(
        msg.contains("/nao/existe"),
        "mensagem sem o path sondado: {msg}"
    );
    assert!(
        msg.contains("CARTOENGRAM_GITNEXUS_DIR"),
        "mensagem sem o nome da var de path: {msg}"
    );
    assert!(
        msg.contains("CARTOENGRAM_REQUIRE_EQUIVALENCE"),
        "mensagem sem o nome da var de modo: {msg}"
    );
    assert!(
        msg.contains("crates/insight") && msg.contains("controle compensatório"),
        "mensagem sem o que se perde ao desligar o require: {msg}"
    );
    assert!(
        !msg.contains("docs/status"),
        "mensagem não pode depender de arquivo fora do repositório: {msg}"
    );
}

#[test]
fn skip_distingue_sem_vendored_de_sem_node() {
    let dir = std::path::Path::new("/tmp/oraculo");

    let Decision::Skip(sem_vendored) = decide(false, true, false, dir) else {
        panic!("esperava Skip");
    };
    let Decision::Skip(sem_node) = decide(true, false, false, dir) else {
        panic!("esperava Skip");
    };

    assert!(sem_vendored.contains("vendor/leiden"), "{sem_vendored}");
    assert!(
        !sem_vendored.contains("node"),
        "não devia culpar node: {sem_vendored}"
    );
    assert!(sem_node.contains("node"), "{sem_node}");
    assert_ne!(sem_vendored, sem_node, "razão não pode ser string única");
}

#[test]
fn oracle_dir_from_usa_o_override_quando_presente() {
    assert_eq!(
        oracle_dir_from(Some("/x"), "/home/qualquer"),
        std::path::PathBuf::from("/x")
    );
}

#[test]
fn oracle_dir_from_sem_override_usa_o_default_relativo_ao_home() {
    assert_eq!(
        oracle_dir_from(None, "/home/alguem"),
        std::path::PathBuf::from("/home/alguem/apps/community/GitNexus/gitnexus")
    );
}

#[test]
fn oracle_dir_from_trata_var_vazia_como_ausente() {
    assert_eq!(
        oracle_dir_from(Some(""), "/home/alguem"),
        oracle_dir_from(None, "/home/alguem")
    );
}

#[test]
fn require_from_liga_so_com_exatamente_1() {
    assert!(require_from(Some("1")), "\"1\" devia ligar");
    assert!(!require_from(Some("true")), "\"true\" não devia ligar");
    assert!(!require_from(Some("yes")), "\"yes\" não devia ligar");
    assert!(!require_from(Some("0")), "\"0\" não devia ligar");
    assert!(!require_from(Some("")), "string vazia não devia ligar");
    assert!(!require_from(None), "ausente não devia ligar");
}
