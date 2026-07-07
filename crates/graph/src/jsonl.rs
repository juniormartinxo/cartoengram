use crate::FLAG_EXPORTED;
use crate::graph::KnowledgeGraph;
use serde::Serialize;
use std::io::Write;

#[derive(Serialize)]
struct NodeLine<'a> {
    uid: &'a str,
    label: &'a str,
    name: &'a str,
    file: &'a str,
    lang: &'a str,
    start: u32,
    end: u32,
    exported: bool,
}

#[derive(Serialize)]
struct EdgeLine<'a> {
    src: &'a str,
    dst: &'a str,
    #[serde(rename = "type")]
    ty: &'a str,
    confidence: u8,
    reason: &'a str,
}

/// Export determinístico: nós em ordem de NodeId, arestas em ordem de inserção.
pub fn write_jsonl(
    graph: &KnowledgeGraph,
    nodes_out: &mut impl Write,
    edges_out: &mut impl Write,
) -> std::io::Result<()> {
    let s = graph.strings();
    for node in graph.nodes() {
        let line = NodeLine {
            uid: s.get(node.uid),
            label: node.label.as_str(),
            name: s.get(node.name),
            file: s.get(node.file),
            lang: s.get(node.lang),
            start: node.start_line,
            end: node.end_line,
            exported: node.flags & FLAG_EXPORTED != 0,
        };
        serde_json::to_writer(&mut *nodes_out, &line)?;
        nodes_out.write_all(b"\n")?;
    }
    for edge in graph.edges() {
        let line = EdgeLine {
            src: s.get(graph.node(edge.source).uid),
            dst: s.get(graph.node(edge.target).uid),
            ty: edge.ty.as_str(),
            confidence: edge.confidence,
            reason: s.get(edge.reason),
        };
        serde_json::to_writer(&mut *edges_out, &line)?;
        edges_out.write_all(b"\n")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Edge, EdgeType, FLAG_EXPORTED, KnowledgeGraph, Node, NodeLabel};

    #[test]
    fn writes_expected_lines() {
        let mut g = KnowledgeGraph::new();
        let uid_a = g.intern("File:src/a.ts");
        let name_a = g.intern("a.ts");
        let file = g.intern("src/a.ts");
        let lang = g.intern("typescript");
        let a = g.add_node(Node {
            uid: uid_a,
            name: name_a,
            file,
            lang,
            start_line: 0,
            end_line: 0,
            label: NodeLabel::File,
            flags: 0,
        });
        let uid_f = g.intern("Function:src/a.ts:foo@10");
        let name_f = g.intern("foo");
        let f = g.add_node(Node {
            uid: uid_f,
            name: name_f,
            file,
            lang,
            start_line: 10,
            end_line: 18,
            label: NodeLabel::Function,
            flags: FLAG_EXPORTED,
        });
        let reason = g.intern("parse");
        g.add_edge(Edge {
            source: a,
            target: f,
            reason,
            ty: EdgeType::Defines,
            confidence: 100,
        });

        let mut nodes = Vec::new();
        let mut edges = Vec::new();
        write_jsonl(&g, &mut nodes, &mut edges).unwrap();

        let nodes = String::from_utf8(nodes).unwrap();
        let edges = String::from_utf8(edges).unwrap();
        assert_eq!(
            nodes.lines().next().unwrap(),
            r#"{"uid":"File:src/a.ts","label":"File","name":"a.ts","file":"src/a.ts","lang":"typescript","start":0,"end":0,"exported":false}"#
        );
        assert_eq!(
            nodes.lines().nth(1).unwrap(),
            r#"{"uid":"Function:src/a.ts:foo@10","label":"Function","name":"foo","file":"src/a.ts","lang":"typescript","start":10,"end":18,"exported":true}"#
        );
        assert_eq!(
            edges.lines().next().unwrap(),
            r#"{"src":"File:src/a.ts","dst":"Function:src/a.ts:foo@10","type":"DEFINES","confidence":100,"reason":"parse"}"#
        );
        assert_eq!(nodes.lines().count(), 2);
        assert_eq!(edges.lines().count(), 1);
    }
}
