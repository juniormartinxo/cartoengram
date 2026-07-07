use crate::scan::ScannedFile;
use cartoengram_graph::{Edge, EdgeType, KnowledgeGraph, Node, NodeId, NodeLabel};
use hashbrown::HashMap;

fn add_named_node(
    graph: &mut KnowledgeGraph,
    label: NodeLabel,
    uid: &str,
    name: &str,
    file: &str,
    lang: &str,
) -> NodeId {
    let uid = graph.intern(uid);
    let name = graph.intern(name);
    let file = graph.intern(file);
    let lang = graph.intern(lang);
    graph.add_node(Node {
        uid,
        name,
        file,
        lang,
        start_line: 0,
        end_line: 0,
        label,
        flags: 0,
    })
}

fn contains(graph: &mut KnowledgeGraph, parent: NodeId, child: NodeId) {
    let reason = graph.intern("structure");
    graph.add_edge(Edge {
        source: parent,
        target: child,
        reason,
        ty: EdgeType::Contains,
        confidence: 100,
    });
}

/// Folder raiz `Folder:.` + Folders intermediários + Files + CONTAINS.
/// `files` já vem ordenado por rel_path (scan), então a criação é determinística.
pub fn build_structure(graph: &mut KnowledgeGraph, files: &[ScannedFile]) {
    let root = add_named_node(graph, NodeLabel::Folder, "Folder:.", ".", ".", "");
    let mut dirs: HashMap<String, NodeId> = HashMap::new();
    dirs.insert(".".to_string(), root);
    for f in files {
        let mut parent = root;
        let mut prefix = String::new();
        let mut parts = f.rel_path.split('/').peekable();
        while let Some(part) = parts.next() {
            let is_file = parts.peek().is_none();
            if is_file {
                let file_uid = format!("File:{}", f.rel_path);
                let id = add_named_node(
                    graph,
                    NodeLabel::File,
                    &file_uid,
                    part,
                    &f.rel_path,
                    f.lang.name(),
                );
                contains(graph, parent, id);
            } else {
                if !prefix.is_empty() {
                    prefix.push('/');
                }
                prefix.push_str(part);
                if let Some(&id) = dirs.get(&prefix) {
                    parent = id;
                } else {
                    let dir_uid = format!("Folder:{prefix}");
                    let id = add_named_node(graph, NodeLabel::Folder, &dir_uid, part, &prefix, "");
                    contains(graph, parent, id);
                    dirs.insert(prefix.clone(), id);
                    parent = id;
                }
            }
        }
    }
}
