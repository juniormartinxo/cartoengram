//! Detecção de communities (SP6 Task 3) — espelho do `community-processor.ts`
//! do oráculo: grafo de clustering não-direcionado de CALLS/EXTENDS/IMPLEMENTS
//! entre {Function, Class, Method, Interface} conectados; large-mode (>10k
//! símbolos): confidence ≥0.5 e grau ≥2, resolution 2.0; singletons (<2
//! membros) descartados; heuristicLabel por pasta dominante → prefixo comum →
//! `Cluster_{n}`; cohesion = fração de vizinhos internos (amostra de 50).
//!
//! Divergência consciente (registrada): memberships de comunidades singleton
//! NÃO são emitidos — o oráculo os cria apontando para Community nodes
//! inexistentes (arestas órfãs), que o COPY do lbug rejeitaria.

use crate::leiden::{LeidenOpts, leiden};
use crate::structures::LEIDEN_SEED;
use cartoengram_graph::{EdgeType, KnowledgeGraph, NodeId, NodeLabel};
use std::collections::{HashMap, HashSet};

const LARGE_GRAPH_SYMBOLS: usize = 10_000;
const MIN_CONFIDENCE_LARGE: u8 = 50; // 0.5 na escala u8 0-100
const GENERIC_FOLDERS: &[&str] = &["src", "lib", "core", "utils", "common", "shared", "helpers"];
const COHESION_SAMPLE: usize = 50;

#[derive(Debug, Clone)]
pub struct CommunityRow {
    pub id: String,
    pub heuristic_label: String,
    pub cohesion: f64,
    pub symbol_count: u32,
}

#[derive(Debug, Default)]
pub struct CommunitiesResult {
    pub communities: Vec<CommunityRow>,
    /// (NodeId do membro, id da community — só communities existentes).
    pub memberships: Vec<(NodeId, String)>,
    pub modularity: f64,
    pub nodes_clustered: usize,
}

fn is_symbol_type(label: NodeLabel) -> bool {
    matches!(
        label,
        NodeLabel::Function | NodeLabel::Class | NodeLabel::Method | NodeLabel::Interface
    )
}

fn is_clustering_edge(ty: EdgeType) -> bool {
    matches!(
        ty,
        EdgeType::Calls | EdgeType::Extends | EdgeType::Implements
    )
}

/// Grafo de clustering (spec §4): CALLS/EXTENDS/IMPLEMENTS entre símbolos
/// {Function,Class,Method,Interface} CONECTADOS; em grafos large (>10k
/// símbolos) só arestas com conf≥0.5 e nós com grau≥2, resolution 2.0.
/// Público para o teste de equivalência em ESCALA REAL da aceitação (o
/// mesmo grafo vai para o porte e para o vendored via node).
pub struct ClusteringGraph {
    /// NodeIds dos membros, na ordem de iteração do grafo (= índice local).
    pub members: Vec<NodeId>,
    /// Arestas em índices locais, dedup por par não-ordenado.
    pub edges: Vec<(u32, u32)>,
    pub resolution: f64,
}

pub fn clustering_graph(graph: &KnowledgeGraph) -> ClusteringGraph {
    // pré-check de large-mode: TODOS os símbolos, conectados ou não
    let symbol_count = graph
        .nodes()
        .iter()
        .filter(|n| is_symbol_type(n.label))
        .count();
    let is_large = symbol_count > LARGE_GRAPH_SYMBOLS;

    // 1º passe (arestas): conectividade + grau
    let mut connected: HashSet<NodeId> = HashSet::new();
    let mut degree: HashMap<NodeId, u32> = HashMap::new();
    for e in graph.edges() {
        if !is_clustering_edge(e.ty) || e.source == e.target {
            continue;
        }
        if is_large && e.confidence < MIN_CONFIDENCE_LARGE {
            continue;
        }
        connected.insert(e.source);
        connected.insert(e.target);
        *degree.entry(e.source).or_default() += 1;
        *degree.entry(e.target).or_default() += 1;
    }

    // 2º passe (nós): índice denso local na ordem de iteração do grafo
    let mut local_of: HashMap<NodeId, u32> = HashMap::new();
    let mut members: Vec<NodeId> = Vec::new();
    for (id, n) in graph.node_ids().zip(graph.nodes()) {
        if !is_symbol_type(n.label) || !connected.contains(&id) {
            continue;
        }
        if is_large && degree.get(&id).copied().unwrap_or(0) < 2 {
            continue;
        }
        local_of.insert(id, members.len() as u32);
        members.push(id);
    }

    // 3º passe (arestas): dedup por par, ambos os lados presentes
    let mut seen: HashSet<(u32, u32)> = HashSet::new();
    let mut edges: Vec<(u32, u32)> = Vec::new();
    for e in graph.edges() {
        if !is_clustering_edge(e.ty) || e.source == e.target {
            continue;
        }
        if is_large && e.confidence < MIN_CONFIDENCE_LARGE {
            continue;
        }
        let (Some(&a), Some(&b)) = (local_of.get(&e.source), local_of.get(&e.target)) else {
            continue;
        };
        let key = (a.min(b), a.max(b));
        if seen.insert(key) {
            edges.push((a, b));
        }
    }

    ClusteringGraph {
        members,
        edges,
        resolution: if is_large { 2.0 } else { 1.0 },
    }
}

pub fn detect_communities(graph: &KnowledgeGraph) -> CommunitiesResult {
    let ClusteringGraph {
        members,
        edges,
        resolution,
    } = clustering_graph(graph);
    if members.is_empty() {
        return CommunitiesResult::default();
    }

    let result = leiden(
        members.len(),
        &edges,
        &LeidenOpts {
            resolution,
            seed: LEIDEN_SEED,
        },
    );

    // adjacência local para cohesion (ordem CSR não importa aqui — fração)
    let mut adj: Vec<Vec<u32>> = vec![Vec::new(); members.len()];
    for &(a, b) in &edges {
        adj[a as usize].push(b);
        adj[b as usize].push(a);
    }

    // agrupar por comunidade NA ORDEM dos nós (ordem de inserção, como o
    // Object.entries do JS itera as chaves do mapa de communities)
    let mut by_comm: Vec<(u32, Vec<u32>)> = Vec::new();
    let mut comm_index: HashMap<u32, usize> = HashMap::new();
    for (local, &comm) in result.communities.iter().enumerate() {
        let slot = *comm_index.entry(comm).or_insert_with(|| {
            by_comm.push((comm, Vec::new()));
            by_comm.len() - 1
        });
        by_comm[slot].1.push(local as u32);
    }

    let strings = graph.strings();
    let mut communities: Vec<CommunityRow> = Vec::new();
    let mut existing: HashSet<u32> = HashSet::new();
    for (comm, ids) in &by_comm {
        if ids.len() < 2 {
            continue; // singleton descartado
        }
        existing.insert(*comm);
        let heuristic_label = heuristic_label(graph, &members, ids, *comm, strings);
        communities.push(CommunityRow {
            id: format!("comm_{comm}"),
            heuristic_label,
            cohesion: cohesion(ids, &adj),
            symbol_count: ids.len() as u32,
        });
    }
    // sort estável por tamanho desc (Array.prototype.sort do V8 é estável)
    communities.sort_by(|a, b| b.symbol_count.cmp(&a.symbol_count));

    let memberships: Vec<(NodeId, String)> = result
        .communities
        .iter()
        .enumerate()
        .filter(|(_, c)| existing.contains(c))
        .map(|(local, c)| (members[local], format!("comm_{c}")))
        .collect();

    CommunitiesResult {
        communities,
        memberships,
        modularity: result.modularity,
        nodes_clustered: members.len(),
    }
}

/// Pasta dominante (pai imediato, pulando genéricas) → prefixo comum dos
/// nomes (>2 chars, >2 nomes) → `Cluster_{n}`. Empate da pasta: primeira
/// a atingir o máximo NA ORDEM DE INSERÇÃO (Map do JS).
fn heuristic_label(
    graph: &KnowledgeGraph,
    members: &[NodeId],
    ids: &[u32],
    comm: u32,
    strings: &cartoengram_graph::Interner,
) -> String {
    let mut folder_counts: Vec<(String, u32)> = Vec::new();
    for &local in ids {
        let node = &graph.nodes()[members[local as usize].index()];
        let file_path = strings.get(node.file);
        let parts: Vec<&str> = file_path.split('/').filter(|p| !p.is_empty()).collect();
        if parts.len() >= 2 {
            let folder = parts[parts.len() - 2];
            if !GENERIC_FOLDERS.contains(&folder.to_lowercase().as_str()) {
                match folder_counts.iter_mut().find(|(f, _)| f == folder) {
                    Some((_, c)) => *c += 1,
                    None => folder_counts.push((folder.to_string(), 1)),
                }
            }
        }
    }
    let mut max_count = 0;
    let mut best_folder = "";
    for (folder, count) in &folder_counts {
        if *count > max_count {
            max_count = *count;
            best_folder = folder;
        }
    }
    if !best_folder.is_empty() {
        return capitalize(best_folder);
    }

    let names: Vec<&str> = ids
        .iter()
        .map(|&l| strings.get(graph.nodes()[members[l as usize].index()].name))
        .collect();
    if names.len() > 2 {
        let prefix = common_prefix(&names);
        if prefix.chars().count() > 2 {
            return capitalize(&prefix);
        }
    }
    format!("Cluster_{comm}")
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Prefixo comum via sort + first/last (mesma técnica do oráculo).
fn common_prefix(strings: &[&str]) -> String {
    if strings.is_empty() {
        return String::new();
    }
    let mut sorted: Vec<&str> = strings.to_vec();
    sorted.sort_unstable();
    let first = sorted[0].as_bytes();
    let last = sorted[sorted.len() - 1].as_bytes();
    let mut i = 0;
    while i < first.len() && i < last.len() && first[i] == last[i] {
        i += 1;
    }
    // corta em fronteira UTF-8 válida (nomes de código são ASCII na prática)
    while i > 0 && std::str::from_utf8(&first[..i]).is_err() {
        i -= 1;
    }
    String::from_utf8_lossy(&first[..i]).into_owned()
}

/// Fração de arestas dos primeiros `COHESION_SAMPLE` membros que ficam
/// dentro da comunidade.
fn cohesion(ids: &[u32], adj: &[Vec<u32>]) -> f64 {
    if ids.len() <= 1 {
        return 1.0;
    }
    let member_set: HashSet<u32> = ids.iter().copied().collect();
    let sample = &ids[..ids.len().min(COHESION_SAMPLE)];
    let mut internal = 0u32;
    let mut total = 0u32;
    for &n in sample {
        for &neighbor in &adj[n as usize] {
            total += 1;
            if member_set.contains(&neighbor) {
                internal += 1;
            }
        }
    }
    if total == 0 {
        1.0
    } else {
        (f64::from(internal) / f64::from(total)).min(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cartoengram_graph::{Edge, Node};

    fn add_symbol(g: &mut KnowledgeGraph, name: &str, file: &str, label: NodeLabel) -> NodeId {
        let uid = g.intern(&format!("{label:?}:{file}:{name}"));
        let name = g.intern(name);
        let file = g.intern(file);
        let lang = g.intern("python");
        g.add_node(Node {
            uid,
            name,
            file,
            lang,
            start_line: 1,
            end_line: 1,
            label,
            flags: 0,
        })
    }

    fn call(g: &mut KnowledgeGraph, a: NodeId, b: NodeId) {
        let r = g.intern("t");
        g.add_edge(Edge {
            source: a,
            target: b,
            reason: r,
            ty: EdgeType::Calls,
            confidence: 100,
        });
    }

    /// 2 triângulos de CALLS em pastas distintas + 1 ponte + 1 isolado.
    fn fixture() -> (KnowledgeGraph, Vec<NodeId>) {
        let mut g = KnowledgeGraph::new();
        let a1 = add_symbol(
            &mut g,
            "authLogin",
            "app/auth/login.py",
            NodeLabel::Function,
        );
        let a2 = add_symbol(
            &mut g,
            "authCheck",
            "app/auth/check.py",
            NodeLabel::Function,
        );
        let a3 = add_symbol(
            &mut g,
            "authToken",
            "app/auth/token.py",
            NodeLabel::Function,
        );
        let b1 = add_symbol(
            &mut g,
            "payCharge",
            "app/billing/charge.py",
            NodeLabel::Function,
        );
        let b2 = add_symbol(
            &mut g,
            "payRefund",
            "app/billing/refund.py",
            NodeLabel::Function,
        );
        let b3 = add_symbol(
            &mut g,
            "payInvoice",
            "app/billing/invoice.py",
            NodeLabel::Function,
        );
        let iso = add_symbol(&mut g, "lonely", "app/misc/l.py", NodeLabel::Function);
        for (x, y) in [
            (a1, a2),
            (a2, a3),
            (a1, a3),
            (b1, b2),
            (b2, b3),
            (b1, b3),
            (a3, b1),
        ] {
            call(&mut g, x, y);
        }
        (g, vec![a1, a2, a3, b1, b2, b3, iso])
    }

    #[test]
    fn detects_two_communities_with_folder_labels() {
        let (g, ids) = fixture();
        let r = detect_communities(&g);
        assert_eq!(r.communities.len(), 2, "{:?}", r.communities);
        let labels: Vec<&str> = r
            .communities
            .iter()
            .map(|c| c.heuristic_label.as_str())
            .collect();
        assert!(labels.contains(&"Auth"), "{labels:?}");
        assert!(labels.contains(&"Billing"), "{labels:?}");
        assert!(r.communities.iter().all(|c| c.symbol_count == 3));
        // cohesion alta (triângulo interno, 1 ponte)
        assert!(r.communities.iter().all(|c| c.cohesion >= 0.5));
        // isolado (sem arestas) não vira membership; 6 membros no total
        assert_eq!(r.memberships.len(), 6);
        assert!(!r.memberships.iter().any(|(id, _)| *id == ids[6]));
        assert!(r.modularity > 0.3);
    }

    #[test]
    fn deterministic_and_generic_folders_skipped() {
        let (g, _) = fixture();
        let a = detect_communities(&g);
        let b = detect_communities(&g);
        assert_eq!(
            a.communities.iter().map(|c| &c.id).collect::<Vec<_>>(),
            b.communities.iter().map(|c| &c.id).collect::<Vec<_>>()
        );
        assert_eq!(a.memberships, b.memberships);

        // pastas genéricas puladas → prefixo comum dos nomes
        let mut g = KnowledgeGraph::new();
        let n1 = add_symbol(&mut g, "parseHeader", "src/a.py", NodeLabel::Function);
        let n2 = add_symbol(&mut g, "parseBody", "src/b.py", NodeLabel::Function);
        let n3 = add_symbol(&mut g, "parseFooter", "src/c.py", NodeLabel::Function);
        call(&mut g, n1, n2);
        call(&mut g, n2, n3);
        call(&mut g, n1, n3);
        let r = detect_communities(&g);
        assert_eq!(r.communities.len(), 1);
        assert_eq!(
            r.communities[0].heuristic_label, "Parse",
            "{:?}",
            r.communities
        );
    }

    #[test]
    fn non_symbol_labels_and_non_clustering_edges_ignored() {
        let mut g = KnowledgeGraph::new();
        let f1 = add_symbol(&mut g, "a", "x/m/a.py", NodeLabel::File);
        let f2 = add_symbol(&mut g, "b", "x/m/b.py", NodeLabel::File);
        call(&mut g, f1, f2); // CALLS entre Files: label não-símbolo
        let s1 = add_symbol(&mut g, "s1", "x/m/a.py", NodeLabel::Function);
        let s2 = add_symbol(&mut g, "s2", "x/m/b.py", NodeLabel::Function);
        let r = g.intern("t");
        g.add_edge(Edge {
            source: s1,
            target: s2,
            reason: r,
            ty: EdgeType::Imports, // não é clustering edge
            confidence: 100,
        });
        let out = detect_communities(&g);
        assert!(out.communities.is_empty(), "{:?}", out.communities);
    }
}
