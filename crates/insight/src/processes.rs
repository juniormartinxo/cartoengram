//! Detecção de processes (SP6 Task 4) — porte do `process-processor.ts`:
//! entry points scorados (top 200) → BFS forward sobre CALLS conf≥0.5
//! (depth 10, branching 4, cap 12 traces/entry, ciclos evitados, minSteps 3,
//! cap global maxProcesses*2 traces) → dedup por subset (substring do join
//! "->") e por par entry/terminal (mais longo vence) → top maxProcesses por
//! comprimento → processType intra/cross pelas communities tocadas.
//!
//! `maxProcesses` é DINÂMICO como no caller real do oráculo
//! (`pipeline-phases/processes.ts`): clamp(round(nós_não_File/10), 20, 300)
//! — o default fixo 75 do process-processor nunca é usado em produção
//! (fidelidade conferida na aceitação SP6: GitNexus real → cap 300).

use crate::entry_scoring::{entry_point_score, is_test_file};
use cartoengram_graph::{EdgeType, KnowledgeGraph, NodeId, NodeLabel};
use std::collections::{HashMap, VecDeque};

/// `key` do Route/Tool agrupado por handler uid ou por file path (SP7).
type KeyBuckets<'a> = HashMap<&'a str, Vec<&'a str>>;

pub const MAX_TRACE_DEPTH: usize = 10;
pub const MAX_BRANCHING: usize = 4;
pub const MIN_STEPS: usize = 3;
pub const MAX_ENTRY_POINTS: usize = 200;
const MIN_TRACE_CONFIDENCE: u8 = 50; // 0.5

/// Cap dinâmico do oráculo: `Math.max(20, Math.min(300, round(n/10)))`,
/// onde `n` conta TODO nó com label != File (Folder incluído — fiel ao
/// `forEachNode` do caller).
pub fn max_processes(non_file_nodes: usize) -> usize {
    ((non_file_nodes as f64 / 10.0).round() as usize).clamp(20, 300)
}

#[derive(Debug, Clone)]
pub struct ProcessRow {
    pub id: String,
    pub heuristic_label: String,
    /// "intra_community" | "cross_community"
    pub process_type: &'static str,
    pub step_count: u32,
    pub communities: Vec<String>,
    pub entry_point_uid: String,
    pub terminal_uid: String,
}

#[derive(Debug, Clone)]
pub struct StepRow {
    pub node: NodeId,
    pub process_id: String,
    pub step: u32,
}

#[derive(Debug, Default)]
pub struct ProcessesResult {
    pub processes: Vec<ProcessRow>,
    pub steps: Vec<StepRow>,
    pub entry_points_found: usize,
}

/// Entradas de superfície (SP7) p/ o link ENTRY_POINT_OF — tipo NEUTRO:
/// o crate insight não depende do ingest; o chamador converte o
/// `SurfaceResult` para cá (rota → key = route_node_key; tool → key = nome).
#[derive(Debug, Clone, Default)]
pub struct SurfaceInputs {
    pub routes: Vec<SurfaceEntry>,
    pub tools: Vec<SurfaceEntry>,
}

#[derive(Debug, Clone)]
pub struct SurfaceEntry {
    /// Identidade do node de origem (Route key / nome da Tool).
    pub key: String,
    /// uid do símbolo handler quando resolvido (tier EXATO do two-tier).
    pub handler_uid: Option<String>,
    /// Arquivo do handler (tier fallback per-file).
    pub file_path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Route,
    Tool,
}

/// Uma aresta ENTRY_POINT_OF (Route/Tool → Process, conf 0.85 no persist).
#[derive(Debug, Clone, PartialEq)]
pub struct EntryPointRow {
    pub kind: EntryKind,
    /// Route key ou nome da Tool.
    pub source_key: String,
    pub process_id: String,
}

pub const REASON_ROUTE_ENTRY: &str = "route-handler-entry-point";
pub const REASON_TOOL_ENTRY: &str = "tool-handler-entry-point";

/// Porte do two-tier de `pipeline-phases/processes.ts:108-199`: para cada
/// process, o match EXATO por handler uid (routesByHandlerId) VENCE o
/// fallback por arquivo do entry point (routesWithoutHandlerByFile) —
/// mesma regra p/ tools. Emite na ordem dos processes (rotas antes de
/// tools por process, como o oráculo).
pub fn link_entry_points(
    graph: &KnowledgeGraph,
    processes: &ProcessesResult,
    surface: &SurfaceInputs,
) -> Vec<EntryPointRow> {
    if surface.routes.is_empty() && surface.tools.is_empty() {
        return Vec::new();
    }

    fn bucket_maps<'a>(entries: &'a [SurfaceEntry]) -> (KeyBuckets<'a>, KeyBuckets<'a>) {
        let mut by_handler: HashMap<&str, Vec<&str>> = HashMap::new();
        let mut by_file: HashMap<&str, Vec<&str>> = HashMap::new();
        for e in entries {
            match &e.handler_uid {
                Some(uid) => by_handler.entry(uid).or_default().push(&e.key),
                None => by_file.entry(&e.file_path).or_default().push(&e.key),
            }
        }
        (by_handler, by_file)
    }
    let (routes_by_handler, routes_by_file) = bucket_maps(&surface.routes);
    let (tools_by_handler, tools_by_file) = bucket_maps(&surface.tools);

    // uid → file do entry point (o oráculo consulta o node do grafo).
    let strings = graph.strings();
    let mut file_of_uid: HashMap<&str, &str> = HashMap::new();
    for node in graph.nodes() {
        file_of_uid.insert(strings.get(node.uid), strings.get(node.file));
    }

    let mut out = Vec::new();
    for proc in &processes.processes {
        if proc.entry_point_uid.is_empty() {
            continue;
        }
        let Some(entry_file) = file_of_uid.get(proc.entry_point_uid.as_str()) else {
            continue;
        };
        if entry_file.is_empty() {
            continue;
        }

        // Two-tier: match EXATO por handler uid VENCE o bucket por arquivo.
        let route_keys = routes_by_handler
            .get(proc.entry_point_uid.as_str())
            .or_else(|| routes_by_file.get(entry_file));
        if let Some(keys) = route_keys {
            for key in keys {
                out.push(EntryPointRow {
                    kind: EntryKind::Route,
                    source_key: (*key).to_string(),
                    process_id: proc.id.clone(),
                });
            }
        }
        let tool_keys = tools_by_handler
            .get(proc.entry_point_uid.as_str())
            .or_else(|| tools_by_file.get(entry_file));
        if let Some(keys) = tool_keys {
            for key in keys {
                out.push(EntryPointRow {
                    kind: EntryKind::Tool,
                    source_key: (*key).to_string(),
                    process_id: proc.id.clone(),
                });
            }
        }
    }
    out
}

pub fn detect_processes(
    graph: &KnowledgeGraph,
    memberships: &[(NodeId, String)],
) -> ProcessesResult {
    let membership_map: HashMap<NodeId, &str> = memberships
        .iter()
        .map(|(id, c)| (*id, c.as_str()))
        .collect();

    // adjacências CALLS (conf≥0.5), forward e reverse
    let mut calls: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
    let mut reverse: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
    for e in graph.edges() {
        if e.ty == EdgeType::Calls && e.confidence >= MIN_TRACE_CONFIDENCE {
            calls.entry(e.source).or_default().push(e.target);
            reverse.entry(e.target).or_default().push(e.source);
        }
    }

    let strings = graph.strings();

    // entry points: Function/Method fora de test files, com callees, score>0
    let mut candidates: Vec<(NodeId, f64)> = Vec::new();
    for (id, node) in graph.node_ids().zip(graph.nodes()) {
        if !matches!(node.label, NodeLabel::Function | NodeLabel::Method) {
            continue;
        }
        let file_path = strings.get(node.file);
        if is_test_file(file_path) {
            continue;
        }
        let callees = calls.get(&id).map_or(0, Vec::len);
        if callees == 0 {
            continue;
        }
        let callers = reverse.get(&id).map_or(0, Vec::len);
        let exported = node.flags & cartoengram_graph::FLAG_EXPORTED != 0;
        let score = entry_point_score(strings.get(node.name), exported, callers, callees);
        if score > 0.0 {
            candidates.push((id, score));
        }
    }
    // sort estável por score desc (ordem de entrada = ordem dos nós)
    candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let entry_points: Vec<NodeId> = candidates
        .iter()
        .take(MAX_ENTRY_POINTS)
        .map(|(id, _)| *id)
        .collect();
    let entry_points_found = candidates.len().min(MAX_ENTRY_POINTS);

    // cap dinâmico do caller real (nós não-File do grafo inteiro)
    let non_file = graph
        .nodes()
        .iter()
        .filter(|n| n.label != NodeLabel::File)
        .count();
    let max_processes = max_processes(non_file);

    // traces (cap global = maxProcesses * 2, como no oráculo)
    let mut all_traces: Vec<Vec<NodeId>> = Vec::new();
    for &entry in &entry_points {
        if all_traces.len() >= max_processes * 2 {
            break;
        }
        for t in trace_from(entry, &calls) {
            if t.len() >= MIN_STEPS {
                all_traces.push(t);
            }
        }
    }

    let unique = dedup_subsets(all_traces);
    let by_endpoints = dedup_endpoints(unique);
    let mut limited = by_endpoints;
    // Ordenação decrescente por comprimento, na forma do comparador do JS
    // que o porte espelha. A sugestão do clippy (`sort_by_key(Reverse(len))`)
    // é equivalente em comportamento — mantemos a forma de comparador para
    // preservar a correspondência 1:1 com o oráculo.
    #[allow(clippy::unnecessary_sort_by)]
    {
        limited.sort_by(|a, b| b.len().cmp(&a.len()));
    }
    limited.truncate(max_processes);

    // materialização
    let mut processes = Vec::with_capacity(limited.len());
    let mut steps = Vec::new();
    for (idx, trace) in limited.iter().enumerate() {
        let entry = trace[0];
        let terminal = trace[trace.len() - 1];

        let mut communities: Vec<String> = Vec::new();
        for id in trace {
            if let Some(c) = membership_map.get(id) {
                if !communities.iter().any(|x| x == c) {
                    communities.push((*c).to_string());
                }
            }
        }
        let process_type = if communities.len() > 1 {
            "cross_community"
        } else {
            "intra_community"
        };

        let entry_name = strings.get(graph.node(entry).name);
        let terminal_name = strings.get(graph.node(terminal).name);
        let heuristic_label = format!("{} → {}", capitalize(entry_name), capitalize(terminal_name));
        let process_id = format!("proc_{idx}_{}", sanitize_id(entry_name));

        for (step_idx, id) in trace.iter().enumerate() {
            steps.push(StepRow {
                node: *id,
                process_id: process_id.clone(),
                step: step_idx as u32 + 1,
            });
        }
        processes.push(ProcessRow {
            id: process_id,
            heuristic_label,
            process_type,
            step_count: trace.len() as u32,
            communities,
            entry_point_uid: strings.get(graph.node(entry).uid).to_string(),
            terminal_uid: strings.get(graph.node(terminal).uid).to_string(),
        });
    }

    ProcessesResult {
        processes,
        steps,
        entry_points_found,
    }
}

/// BFS com path tracking (fila FIFO, cap `MAX_BRANCHING*3` traces por entry,
/// ciclos evitados por `path.contains`).
// Os ramos "sem callees" e "profundidade máxima" têm o mesmo corpo porque o
// process-processor.ts trata dois casos conceituais distintos com a mesma
// ação. Colapsar em `||` perderia a correspondência 1:1 com o oráculo.
#[allow(clippy::if_same_then_else)]
fn trace_from(entry: NodeId, calls: &HashMap<NodeId, Vec<NodeId>>) -> Vec<Vec<NodeId>> {
    let mut traces: Vec<Vec<NodeId>> = Vec::new();
    let mut queue: VecDeque<(NodeId, Vec<NodeId>)> = VecDeque::new();
    queue.push_back((entry, vec![entry]));

    while let Some((current, path)) = queue.pop_front() {
        if traces.len() >= MAX_BRANCHING * 3 {
            break;
        }
        let callees = calls.get(&current).map_or(&[][..], Vec::as_slice);
        if callees.is_empty() {
            if path.len() >= MIN_STEPS {
                traces.push(path);
            }
        } else if path.len() >= MAX_TRACE_DEPTH {
            if path.len() >= MIN_STEPS {
                traces.push(path);
            }
        } else {
            let mut added_branch = false;
            for &callee in callees.iter().take(MAX_BRANCHING) {
                if !path.contains(&callee) {
                    let mut next = path.clone();
                    next.push(callee);
                    queue.push_back((callee, next));
                    added_branch = true;
                }
            }
            if !added_branch && path.len() >= MIN_STEPS {
                traces.push(path);
            }
        }
    }
    traces
}

/// Remove traces que são SUBSTRING do join "->" de um trace maior (a mesma
/// semântica textual do oráculo, ids formatados como índices).
// Ordenação decrescente por comprimento, na forma do comparador do JS
// que o porte espelha. A sugestão do clippy (`sort_by_key(Reverse(len))`)
// é equivalente em comportamento — mantemos a forma de comparador para
// preservar a correspondência 1:1 com o oráculo.
#[allow(clippy::unnecessary_sort_by)]
fn dedup_subsets(traces: Vec<Vec<NodeId>>) -> Vec<Vec<NodeId>> {
    let mut sorted = traces;
    sorted.sort_by(|a, b| b.len().cmp(&a.len()));
    let mut unique: Vec<(Vec<NodeId>, String)> = Vec::new();
    for trace in sorted {
        let key = join_key(&trace);
        if !unique.iter().any(|(_, existing)| existing.contains(&key)) {
            unique.push((trace, key));
        }
    }
    unique.into_iter().map(|(t, _)| t).collect()
}

/// Mantém o trace mais LONGO por par (entry, terminal).
// Ordenação decrescente por comprimento, na forma do comparador do JS
// que o porte espelha. A sugestão do clippy (`sort_by_key(Reverse(len))`)
// é equivalente em comportamento — mantemos a forma de comparador para
// preservar a correspondência 1:1 com o oráculo.
#[allow(clippy::unnecessary_sort_by)]
fn dedup_endpoints(traces: Vec<Vec<NodeId>>) -> Vec<Vec<NodeId>> {
    let mut sorted = traces;
    sorted.sort_by(|a, b| b.len().cmp(&a.len()));
    let mut seen: HashMap<(NodeId, NodeId), ()> = HashMap::new();
    let mut out = Vec::new();
    for trace in sorted {
        let key = (trace[0], trace[trace.len() - 1]);
        if seen.insert(key, ()).is_none() {
            out.push(trace);
        }
    }
    out
}

fn join_key(trace: &[NodeId]) -> String {
    trace
        .iter()
        .map(|id| id.index().to_string())
        .collect::<Vec<_>>()
        .join("->")
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// `sanitizeId` do oráculo: `[^a-zA-Z0-9]`→`_`, 20 chars, lowercase.
fn sanitize_id(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(20)
        .collect::<String>()
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cartoengram_graph::{Edge, FLAG_EXPORTED, Node};

    fn add(g: &mut KnowledgeGraph, name: &str, file: &str, exported: bool) -> NodeId {
        let uid = g.intern(&format!("Function:{file}:{name}"));
        let name = g.intern(name);
        let file = g.intern(file);
        let lang = g.intern("typescript");
        g.add_node(Node {
            uid,
            name,
            file,
            lang,
            start_line: 1,
            end_line: 1,
            label: NodeLabel::Function,
            flags: if exported { FLAG_EXPORTED } else { 0 },
        })
    }

    fn call(g: &mut KnowledgeGraph, a: NodeId, b: NodeId, conf: u8) {
        let r = g.intern("t");
        g.add_edge(Edge {
            source: a,
            target: b,
            reason: r,
            ty: EdgeType::Calls,
            confidence: conf,
        });
    }

    /// handleRequest → validate → save → notify (cadeia de 4)
    /// + lowConf ligado com confidence 0.3 (excluído do trace)
    /// + test file com cadeia (excluído dos entries)
    fn fixture() -> KnowledgeGraph {
        let mut g = KnowledgeGraph::new();
        let h = add(&mut g, "handleRequest", "src/api/handler.ts", true);
        let v = add(&mut g, "validate", "src/api/validate.ts", false);
        let s = add(&mut g, "save", "src/db/save.ts", false);
        let n = add(&mut g, "notify", "src/notify/mail.ts", false);
        call(&mut g, h, v, 85);
        call(&mut g, v, s, 85);
        call(&mut g, s, n, 85);
        let low = add(&mut g, "lowConf", "src/api/low.ts", false);
        call(&mut g, h, low, 30); // abaixo de MIN_TRACE_CONFIDENCE
        let t1 = add(&mut g, "handleTest", "src/__tests__/t.ts", true);
        let t2 = add(&mut g, "helperTest", "src/__tests__/u.ts", false);
        call(&mut g, t1, t2, 85);
        g
    }

    fn entry(key: &str, handler_uid: Option<&str>, file: &str) -> SurfaceEntry {
        SurfaceEntry {
            key: key.to_string(),
            handler_uid: handler_uid.map(str::to_string),
            file_path: file.to_string(),
        }
    }

    #[test]
    fn entry_points_exact_handler_wins_over_file_fallback() {
        // O process da fixture tem entry handleRequest
        // (uid Function:src/api/handler.ts:handleRequest). Rota com handler
        // EXATO nesse uid vence — a rota per-file do MESMO arquivo não
        // linka (exact ?? fallback do oráculo). Tools sem handler usam o
        // fallback por arquivo.
        let g = fixture();
        let r = detect_processes(&g, &[]);
        assert_eq!(r.processes.len(), 1);
        let proc_id = r.processes[0].id.clone();

        let surface = SurfaceInputs {
            routes: vec![
                entry(
                    "GET /users",
                    Some("Function:src/api/handler.ts:handleRequest"),
                    "outro/arquivo.ts",
                ),
                entry("/plain", None, "src/api/handler.ts"),
            ],
            tools: vec![entry("query_codebase", None, "src/api/handler.ts")],
        };
        let rows = link_entry_points(&g, &r, &surface);
        assert_eq!(
            rows,
            vec![
                EntryPointRow {
                    kind: EntryKind::Route,
                    source_key: "GET /users".to_string(),
                    process_id: proc_id.clone(),
                },
                EntryPointRow {
                    kind: EntryKind::Tool,
                    source_key: "query_codebase".to_string(),
                    process_id: proc_id.clone(),
                },
            ]
        );
    }

    #[test]
    fn entry_points_fall_back_to_file_bucket_without_exact_handler() {
        let g = fixture();
        let r = detect_processes(&g, &[]);
        let proc_id = r.processes[0].id.clone();

        let surface = SurfaceInputs {
            routes: vec![
                entry("/plain", None, "src/api/handler.ts"),
                entry("POST /plain", None, "src/api/handler.ts"),
                entry("/de-outro-arquivo", None, "src/db/save.ts"),
            ],
            tools: Vec::new(),
        };
        let rows = link_entry_points(&g, &r, &surface);
        // As duas rotas do arquivo do entry linkam; a do arquivo de um
        // step INTERMEDIÁRIO (save.ts) não — o bucket é o arquivo do
        // ENTRY POINT, não de qualquer step.
        assert_eq!(
            rows.iter()
                .map(|e| e.source_key.as_str())
                .collect::<Vec<_>>(),
            vec!["/plain", "POST /plain"]
        );
        assert_eq!(rows[0].process_id, proc_id);
    }

    #[test]
    fn entry_points_empty_surface_short_circuits() {
        let g = fixture();
        let r = detect_processes(&g, &[]);
        assert!(link_entry_points(&g, &r, &SurfaceInputs::default()).is_empty());
    }

    #[test]
    fn detects_process_from_scored_entry_point() {
        let g = fixture();
        let r = detect_processes(&g, &[]);
        assert_eq!(r.processes.len(), 1, "{:?}", r.processes);
        let p = &r.processes[0];
        assert_eq!(p.step_count, 4);
        assert_eq!(p.heuristic_label, "HandleRequest → Notify");
        assert_eq!(p.process_type, "intra_community");
        assert!(p.id.starts_with("proc_0_handlerequest"), "{}", p.id);
        assert!(p.entry_point_uid.contains("handleRequest"));
        assert!(p.terminal_uid.contains("notify"));
        // steps 1-indexed na ordem do trace
        let steps: Vec<u32> = r
            .steps
            .iter()
            .filter(|s| s.process_id == p.id)
            .map(|s| s.step)
            .collect();
        assert_eq!(steps, vec![1, 2, 3, 4]);
        // test files não viram entry points
        assert!(
            r.processes
                .iter()
                .all(|p| !p.entry_point_uid.contains("__tests__"))
        );
    }

    #[test]
    fn cross_community_and_min_steps() {
        let g = fixture();
        // memberships: handleRequest/validate numa community, save/notify noutra
        let ids: Vec<NodeId> = g.node_ids().collect();
        let memberships = vec![
            (ids[0], "comm_0".to_string()),
            (ids[1], "comm_0".to_string()),
            (ids[2], "comm_1".to_string()),
            (ids[3], "comm_1".to_string()),
        ];
        let r = detect_processes(&g, &memberships);
        assert_eq!(r.processes[0].process_type, "cross_community");
        assert_eq!(r.processes[0].communities, vec!["comm_0", "comm_1"]);

        // cadeia de 2 (A→B) não vira processo (minSteps 3)
        let mut g2 = KnowledgeGraph::new();
        let a = add(&mut g2, "handleX", "src/a.ts", true);
        let b = add(&mut g2, "doY", "src/b.ts", false);
        call(&mut g2, a, b, 85);
        let r2 = detect_processes(&g2, &[]);
        assert!(r2.processes.is_empty(), "{:?}", r2.processes);
    }

    #[test]
    fn cycles_are_avoided_and_dedup_by_endpoints() {
        let mut g = KnowledgeGraph::new();
        let a = add(&mut g, "handleLoop", "src/a.ts", true);
        let b = add(&mut g, "stepB", "src/b.ts", false);
        let c = add(&mut g, "stepC", "src/c.ts", false);
        call(&mut g, a, b, 85);
        call(&mut g, b, c, 85);
        call(&mut g, c, a, 85); // ciclo de volta ao entry
        let r = detect_processes(&g, &[]);
        // o ciclo não trava; cada nó do ciclo vira entry (todos têm callees)
        // e gera um trace de 3 com ENDPOINTS distintos (a→c, b→a, c→b) — o
        // dedup por endpoints não colapsa pares diferentes (fiel ao oráculo)
        assert_eq!(r.processes.len(), 3, "{:?}", r.processes);
        assert!(r.processes.iter().all(|p| p.step_count == 3));
    }
}
