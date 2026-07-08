use crate::parse::{FileFacts, RefKind};
use cartoengram_graph::{Edge, EdgeType, FLAG_EXPORTED, KnowledgeGraph, Node, NodeId};
use hashbrown::HashMap;

#[derive(Debug, Default, Clone, Copy)]
pub struct BuildCounters {
    pub unresolved_calls: u32,
    pub calls_without_enclosing: u32,
}

/// Merge determinístico (spec §7): DEFINES + CALLS tier-1 por arquivo.
/// `facts` deve estar em ordem de rel_path (garantido por scan + parse_files).
pub fn build_graph(graph: &mut KnowledgeGraph, facts: &[FileFacts]) -> BuildCounters {
    let mut counters = BuildCounters::default();
    let reason_parse = graph.intern("parse");
    let reason_tier1 = graph.intern("tier-1");
    for f in facts {
        let file_uid = graph.intern(&format!("File:{}", f.rel_path));
        let Some(file_id) = graph.node_id_by_uid(file_uid) else {
            // Arquivo sem nó File (não deve ocorrer: structure roda antes). Pula.
            continue;
        };
        let lang_id = graph.intern(f.lang.name());
        let rel_id = graph.intern(&f.rel_path);
        // 1. Nós de definição + DEFINES.
        let mut def_ids: Vec<NodeId> = Vec::with_capacity(f.defs.len());
        let mut by_name: HashMap<&str, NodeId> = HashMap::new();
        for d in &f.defs {
            let uid = format!(
                "{}:{}:{}@{}",
                d.label.as_str(),
                f.rel_path,
                d.name,
                d.start_line
            );
            let uid = graph.intern(&uid);
            let name = graph.intern(&d.name);
            let id = graph.add_node(Node {
                uid,
                name,
                file: rel_id,
                lang: lang_id,
                start_line: d.start_line,
                end_line: d.end_line,
                label: d.label,
                flags: if d.exported { FLAG_EXPORTED } else { 0 },
            });
            graph.add_edge(Edge {
                source: file_id,
                target: id,
                reason: reason_parse,
                ty: EdgeType::Defines,
                confidence: 100,
            });
            def_ids.push(id);
            // Primeira def com o nome vence (defs ordenados por start_line).
            by_name.entry(d.name.as_str()).or_insert(id);
        }
        // 2. CALLS tier-1: caller = menor span contendo a linha; callee por nome.
        // Filtro `kind == Call` (SP3 Task 3): `f.refs` agora também carrega
        // Read/Write (ACCESSES sites, capturados a partir desta task) — sem
        // este filtro, um Write/Read por nome (ex.: `self.count = 1`)
        // resolveria contra um DefFact qualquer com esse nome (incl. o
        // Property "count") e geraria uma aresta CALLS espúria. Resolução
        // real de ACCESSES fica para tasks futuras (9/10); aqui só evita a
        // regressão nos refs que já existiam (Call).
        for c in f.refs.iter().filter(|c| c.kind == RefKind::Call) {
            let mut caller: Option<(u32, NodeId)> = None; // (span, id)
            for (d, &id) in f.defs.iter().zip(&def_ids) {
                if d.start_line <= c.line && c.line <= d.end_line {
                    let span = d.end_line - d.start_line;
                    if caller.is_none_or(|(best, _)| span < best) {
                        caller = Some((span, id));
                    }
                }
            }
            let Some((_, caller_id)) = caller else {
                counters.calls_without_enclosing += 1;
                continue;
            };
            let Some(&callee_id) = by_name.get(c.name.as_str()) else {
                counters.unresolved_calls += 1;
                continue;
            };
            graph.add_edge(Edge {
                source: caller_id,
                target: callee_id,
                reason: reason_tier1,
                ty: EdgeType::Calls,
                confidence: 95,
            });
        }
    }
    counters
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Lang;
    use crate::parse::{DefFact, FileFacts, RefKind, RefSite};
    use crate::scan::ScannedFile;
    use crate::structure::build_structure;
    use cartoengram_graph::{EdgeType, KnowledgeGraph, NodeLabel};

    fn scanned(rel: &str, lang: Lang) -> ScannedFile {
        ScannedFile {
            rel_path: rel.to_string(),
            abs_path: std::path::PathBuf::from(rel),
            lang,
            size: 0,
        }
    }

    fn def(label: NodeLabel, name: &str, start: u32, end: u32) -> DefFact {
        DefFact {
            label,
            name: name.to_string(),
            start_line: start,
            end_line: end,
            exported: true,
            arg_count: None,
            start_byte: 0,
            end_byte: 0,
            heritage: Vec::new(),
        }
    }

    fn refsite(name: &str, line: u32) -> RefSite {
        RefSite {
            kind: RefKind::Call,
            name: name.to_string(),
            receiver: None,
            arg_count: None,
            line,
            start_byte: 0,
            end_byte: 0,
        }
    }

    #[test]
    fn structure_creates_folders_files_contains_once() {
        let mut g = KnowledgeGraph::new();
        let files = vec![
            scanned("src/core/a.rs", Lang::Rust),
            scanned("src/core/b.rs", Lang::Rust),
        ];
        build_structure(&mut g, &files);
        // Folder:. , Folder:src, Folder:src/core, File×2
        assert_eq!(g.node_count(), 5);
        assert_eq!(g.edges_of_type(EdgeType::Contains).count(), 4);
        let uid = g.intern("Folder:src/core");
        assert!(g.node_id_by_uid(uid).is_some());
    }

    #[test]
    fn build_emits_defines_and_tier1_calls() {
        let mut g = KnowledgeGraph::new();
        let files = vec![scanned("a.py", Lang::Python)];
        build_structure(&mut g, &files);
        let facts = vec![FileFacts {
            rel_path: "a.py".to_string(),
            lang: Lang::Python,
            loc: 10,
            defs: vec![
                def(NodeLabel::Function, "top", 1, 2),
                def(NodeLabel::Function, "helper", 4, 5),
                def(NodeLabel::Method, "greet", 8, 9),
            ],
            refs: vec![
                refsite("helper", 2),
                refsite("top", 9),
                refsite("unknown_fn", 9),
                refsite("orphan", 7),
            ],
            imports: Vec::new(),
            scopes: Vec::new(),
            impl_blocks: Vec::new(),
            syntax_errors: false,
        }];
        let counters = build_graph(&mut g, &facts);
        assert_eq!(g.edges_of_type(EdgeType::Defines).count(), 3);
        let calls: Vec<(String, String)> = g
            .edges_of_type(EdgeType::Calls)
            .map(|e| {
                let s = g.strings();
                (
                    s.get(g.node(e.source).uid).to_string(),
                    s.get(g.node(e.target).uid).to_string(),
                )
            })
            .collect();
        assert_eq!(
            calls,
            vec![
                (
                    "Function:a.py:top@1".to_string(),
                    "Function:a.py:helper@4".to_string()
                ),
                (
                    "Method:a.py:greet@8".to_string(),
                    "Function:a.py:top@1".to_string()
                ),
            ]
        );
        // unknown_fn: com enclosing (greet) mas sem alvo → unresolved.
        // orphan: linha 7, sem def contendo → sem aresta + calls_without_enclosing.
        assert_eq!(counters.unresolved_calls, 1);
        assert_eq!(counters.calls_without_enclosing, 1);
        let e = g.edges_of_type(EdgeType::Calls).next().unwrap();
        assert_eq!(e.confidence, 95);
        assert_eq!(g.strings().get(e.reason), "tier-1");
    }

    #[test]
    fn read_write_refs_do_not_produce_calls_edges() {
        // SP3 Task 3: refs agora podem ser Read/Write (ACCESSES), não só
        // Call. Sem o filtro `kind == RefKind::Call` em build_graph, um
        // Write/Read de "count" resolveria por nome contra o DefFact
        // Property "count" e geraria uma aresta CALLS espúria — regressão
        // real (ver brief da Task 3), não hipotética.
        let mut g = KnowledgeGraph::new();
        let files = vec![scanned("a.py", Lang::Python)];
        build_structure(&mut g, &files);
        let mut write_ref = refsite("count", 2);
        write_ref.kind = RefKind::Write;
        let mut read_ref = refsite("count", 3);
        read_ref.kind = RefKind::Read;
        let facts = vec![FileFacts {
            rel_path: "a.py".to_string(),
            lang: Lang::Python,
            loc: 5,
            defs: vec![
                def(NodeLabel::Method, "greet", 1, 4),
                def(NodeLabel::Property, "count", 1, 1),
            ],
            refs: vec![write_ref, read_ref],
            imports: Vec::new(),
            scopes: Vec::new(),
            impl_blocks: Vec::new(),
            syntax_errors: false,
        }];
        let counters = build_graph(&mut g, &facts);
        assert_eq!(g.edges_of_type(EdgeType::Calls).count(), 0);
        assert_eq!(counters.unresolved_calls, 0);
        assert_eq!(counters.calls_without_enclosing, 0);
    }

    #[test]
    fn innermost_enclosing_wins() {
        let mut g = KnowledgeGraph::new();
        let files = vec![scanned("n.py", Lang::Python)];
        build_structure(&mut g, &files);
        let facts = vec![FileFacts {
            rel_path: "n.py".to_string(),
            lang: Lang::Python,
            loc: 10,
            defs: vec![
                def(NodeLabel::Function, "outer", 1, 8),
                def(NodeLabel::Function, "inner", 2, 5),
                def(NodeLabel::Function, "leaf", 9, 10),
            ],
            refs: vec![refsite("leaf", 3)],
            imports: Vec::new(),
            scopes: Vec::new(),
            impl_blocks: Vec::new(),
            syntax_errors: false,
        }];
        build_graph(&mut g, &facts);
        let e = g.edges_of_type(EdgeType::Calls).next().unwrap();
        assert_eq!(
            g.strings().get(g.node(e.source).uid),
            "Function:n.py:inner@2"
        );
    }
}
