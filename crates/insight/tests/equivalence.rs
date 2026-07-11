//! SP6 Task 2 — o teste-JUIZ do porte: a partição do Leiden Rust deve ser
//! IDÊNTICA (nó a nó, mesmo seed 0xc0de) à do vendored do oráculo rodando
//! via node. Sem `node` no PATH ou sem o repo do GitNexus → skip com aviso
//! (o determinismo interno roda sempre).

use cartoengram_insight::{LEIDEN_SEED, LeidenOpts, run_leiden};
use std::process::{Command, Stdio};

const GITNEXUS_DIR: &str = "/home/junior/apps/community/GitNexus/gitnexus";

fn vendored_available() -> bool {
    std::path::Path::new(GITNEXUS_DIR)
        .join("vendor/leiden/index.cjs")
        .exists()
        && Command::new("node")
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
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
        .env("GITNEXUS_DIR", GITNEXUS_DIR)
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
    if !vendored_available() {
        eprintln!("AVISO: node/vendored indisponível — teste de equivalência PULADO");
        return;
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
    if !vendored_available() {
        eprintln!("AVISO: node/vendored indisponível — equivalência real PULADA");
        return;
    }
    let (graph, _) = cartoengram_ingest::analyze(
        std::path::Path::new(GITNEXUS_DIR),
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
