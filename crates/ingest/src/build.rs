use crate::parse::FileFacts;
use cartoengram_graph::{
    Edge, EdgeType, FLAG_EXPORTED, KnowledgeGraph, Node, NodeId, NodeLabel, StrId,
};

/// Merge determinístico (spec §7): DEFINES a partir de `facts`.
///
/// **SP3 Task 12**: o CALLS same-file tier-1 (SP1/Task 3, resolução por nome
/// dentro do próprio arquivo) foi REMOVIDO desta fase — superseded pelas
/// fases de resolução de `pipeline::analyze` (`resolve::heritage` →
/// `resolve::dispatch` → `resolve::receiver_calls` → `resolve::free_calls` →
/// `resolve::lookup`), que resolvem CALLS de verdade, same-file E
/// cross-file, com evidência muito mais rica (MRO, imports, aridade) do que
/// o "por nome, no mesmo arquivo" desta fase. `build_graph` continua
/// responsável só por DEFINES (nós de def + arestas File→def).
///
/// `facts` deve estar em ordem de rel_path (garantido por scan + parse_files).
///
/// Retorna, além dos nós já adicionados a `graph`, um `Vec<NodeId>` FLAT com
/// o `NodeId` de CADA def, na MESMA ordem/convenção de índice GLOBAL de def
/// usada por todo o pipeline de resolução SP3
/// (`resolve::heritage::file_def_offsets`: arquivo em ordem, def em ordem
/// dentro do arquivo — `global_id(file, local_idx) = offset[file] +
/// local_idx`). Este é o mapa `global_def_index -> NodeId` que
/// `pipeline::analyze` usa para traduzir os índices abstratos das saídas de
/// resolução (`ResolvedEdge`/`ReceiverEdge`/`FreeCallEdge`/`LookupEdge`/
/// `MroMetaEdge`) em arestas de verdade do `KnowledgeGraph`.
pub fn build_graph(graph: &mut KnowledgeGraph, facts: &[FileFacts]) -> Vec<NodeId> {
    let reason_parse = graph.intern("parse");
    let reason_structure = graph.intern("structure");
    let mut def_ids: Vec<NodeId> = Vec::new();
    for f in facts {
        let file_base = def_ids.len();
        let file_uid = graph.intern(&format!("File:{}", f.rel_path));
        let Some(file_id) = graph.node_id_by_uid(file_uid) else {
            // Achado de revisão Important #2 (pós-Task 12): um `continue`
            // silencioso aqui já era o comportamento do SP1 (antes desta
            // task, um arquivo sem nó `File` só perdia CALLS same-file
            // DAQUELE arquivo — falha localizada). Desde a Task 12,
            // `def_ids` é o `Vec<NodeId>` FLAT COMPARTILHADO que TODOS os 6
            // módulos de resolução (heritage/dispatch/receiver_calls/
            // free_calls/lookup/mro_meta) usam pra traduzir índice GLOBAL
            // de def -> NodeId — pular um arquivo aqui desalinharia esse
            // índice pra TODO arquivo SEGUINTE (silenciosamente: as
            // arestas resolvidas apontariam pro `NodeId` ERRADO, não pra
            // nenhum erro visível). `structure::build_structure` roda
            // ANTES desta função e cria um nó `File` para TODO
            // `ScannedFile` incondicionalmente (sem `if`/skip nenhum) — um
            // `rel_path` de `facts` sem nó `File` correspondente não
            // deveria ser fisicamente alcançável. Dado o custo de uma
            // violação silenciosa (corrupção de TODOS os índices
            // subsequentes, sem panic nem erro visível) vs. o custo de um
            // panic explícito (nunca deveria dispar, e se dispar é
            // exatamente o comportamento desejado — parar em vez de
            // corromper), a proteção explícita vale mais que a
            // continuação silenciosa.
            panic!(
                "invariante violado: rel_path '{}' não tem nó File correspondente \
                 (build_structure deveria ter criado um nó File para TODO \
                 ScannedFile, incondicionalmente) — continuar silenciosamente \
                 aqui desalinharia o índice GLOBAL de def compartilhado por \
                 TODAS as fases de resolução SP3 (heritage/dispatch/\
                 receiver_calls/free_calls/lookup/mro_meta) para este e \
                 TODOS os arquivos seguintes",
                f.rel_path
            );
        };
        let lang_id = graph.intern(f.lang.name());
        let rel_id = graph.intern(&f.rel_path);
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
        }
        emit_membership(graph, f, &def_ids[file_base..], reason_structure);
    }
    def_ids
}

/// Labels que podem CONTER membros (alvos de HAS_METHOD/HAS_PROPERTY).
fn is_member_container(label: NodeLabel) -> bool {
    matches!(
        label,
        NodeLabel::Class
            | NodeLabel::Struct
            | NodeLabel::Interface
            | NodeLabel::Trait
            | NodeLabel::Enum
    )
}

/// HAS_METHOD/HAS_PROPERTY por span-containment no MESMO arquivo (hotfix
/// 2026-07-11 — §1.2 dos pontos abertos pós-SP5: os tipos existiam no
/// DDL/enum sem nenhum emissor). Cada `Method`/`Constructor` liga ao MENOR
/// def container que o contém (aninhamento: a classe mais interna vence);
/// `Property` idem com HAS_PROPERTY. Rust: métodos vivem em `impl` blocks
/// (irmãos do struct, sem containment) — o fallback resolve `self_name` do
/// `ImplBlock` que contém o membro para um container def do MESMO arquivo
/// e ancora nele (nunca no Impl; sem tipo resolvível → sem aresta,
/// documentado no plano do hotfix).
fn emit_membership(graph: &mut KnowledgeGraph, f: &FileFacts, ids: &[NodeId], reason: StrId) {
    let containers: Vec<usize> = f
        .defs
        .iter()
        .enumerate()
        .filter(|(_, d)| is_member_container(d.label))
        .map(|(i, _)| i)
        .collect();
    if containers.is_empty() && f.impl_blocks.is_empty() {
        return;
    }

    for (mi, m) in f.defs.iter().enumerate() {
        let ty = match m.label {
            NodeLabel::Method | NodeLabel::Constructor => EdgeType::HasMethod,
            NodeLabel::Property => EdgeType::HasProperty,
            _ => continue,
        };

        // menor container por span (containment estrito, mesmo arquivo)
        let mut best: Option<usize> = None;
        for &ci in &containers {
            if ci == mi {
                continue;
            }
            let c = &f.defs[ci];
            if c.start_byte <= m.start_byte && m.end_byte <= c.end_byte {
                let better = match best {
                    Some(b) => {
                        let cur = &f.defs[b];
                        (c.end_byte - c.start_byte) < (cur.end_byte - cur.start_byte)
                    }
                    None => true,
                };
                if better {
                    best = Some(ci);
                }
            }
        }
        // Rust: membro dentro de um `impl` (sem container direto) ancora no
        // TIPO do impl, se ele for um def container deste arquivo.
        if best.is_none() {
            if let Some(ib) = f
                .impl_blocks
                .iter()
                .find(|b| b.start_byte <= m.start_byte && m.end_byte <= b.end_byte)
            {
                best = f
                    .defs
                    .iter()
                    .enumerate()
                    .find(|(_, d)| is_member_container(d.label) && d.name == ib.self_name)
                    .map(|(i, _)| i);
            }
        }

        if let Some(ci) = best {
            graph.add_edge(Edge {
                source: ids[ci],
                target: ids[mi],
                reason,
                ty,
                confidence: 100,
            });
        }
    }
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
    fn build_emits_defines_only_and_returns_flat_node_id_map_in_global_def_order() {
        // SP3 Task 12: CALLS não é mais montado por `build_graph` (nem
        // same-file nem cross-file) — só DEFINES. `refs` (incluindo um
        // `Call` que colidiria por nome com uma def de OUTRO arquivo, se o
        // pass tier-1 ainda existisse) é ignorado por completo.
        let mut g = KnowledgeGraph::new();
        let files = vec![scanned("a.py", Lang::Python), scanned("b.py", Lang::Python)];
        build_structure(&mut g, &files);
        let facts = vec![
            FileFacts {
                rel_path: "a.py".to_string(),
                lang: Lang::Python,
                loc: 10,
                defs: vec![
                    def(NodeLabel::Function, "top", 1, 2),
                    def(NodeLabel::Function, "helper", 4, 5),
                ],
                refs: vec![refsite("helper", 2), refsite("greet", 9)],
                imports: Vec::new(),
                scopes: Vec::new(),
                impl_blocks: Vec::new(),
                decorators: Vec::new(),
                fetch_calls: Vec::new(),
                syntax_errors: false,
                jsx_call_sites: 0,
            },
            FileFacts {
                rel_path: "b.py".to_string(),
                lang: Lang::Python,
                loc: 5,
                defs: vec![def(NodeLabel::Method, "greet", 8, 9)],
                refs: Vec::new(),
                imports: Vec::new(),
                scopes: Vec::new(),
                impl_blocks: Vec::new(),
                decorators: Vec::new(),
                fetch_calls: Vec::new(),
                syntax_errors: false,
                jsx_call_sites: 0,
            },
        ];
        let def_ids = build_graph(&mut g, &facts);

        assert_eq!(g.edges_of_type(EdgeType::Defines).count(), 3);
        assert_eq!(
            g.edges_of_type(EdgeType::Calls).count(),
            0,
            "CALLS foi removido de build_graph (SP3 Task 12) — mesmo com um \
             RefSite::Call presente em `refs`, nenhuma aresta é montada aqui"
        );

        // Índice GLOBAL de def == ordem flat (arquivo em ordem, def em ordem
        // dentro do arquivo) — mesma convenção de
        // `resolve::heritage::file_def_offsets`.
        assert_eq!(def_ids.len(), 3);
        assert_eq!(
            g.strings().get(g.node(def_ids[0]).uid),
            "Function:a.py:top@1"
        );
        assert_eq!(
            g.strings().get(g.node(def_ids[1]).uid),
            "Function:a.py:helper@4"
        );
        assert_eq!(
            g.strings().get(g.node(def_ids[2]).uid),
            "Method:b.py:greet@8"
        );
    }
}
