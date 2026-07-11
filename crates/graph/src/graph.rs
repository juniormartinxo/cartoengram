use crate::interner::{Interner, StrId};
use crate::schema::{EdgeType, NodeLabel};
use hashbrown::HashMap;
use serde::Serialize;

/// Índice denso na arena de nós.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct NodeId(pub(crate) u32);

impl NodeId {
    /// Posição do nó em `KnowledgeGraph::nodes()` (SP6: consumido pelo
    /// crate insight para indexação paralela).
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// 28 bytes efetivos (6×u32 + u16 + u8, padding para 28). CI: `<= 32`.
#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub uid: StrId,
    pub name: StrId,
    pub file: StrId,
    pub lang: StrId,
    pub start_line: u32,
    pub end_line: u32,
    pub label: NodeLabel,
    pub flags: u16,
}

/// 16 bytes exatos (2×u32 + u32 + u8 + u8, padding para 16). CI: `== 16`.
#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub source: NodeId,
    pub target: NodeId,
    pub reason: StrId,
    pub ty: EdgeType,
    pub confidence: u8,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct MemStats {
    pub nodes_bytes: usize,
    pub edges_bytes: usize,
    pub interner_bytes: usize,
    pub uid_index_bytes: usize,
    pub type_index_bytes: usize,
    pub total_bytes: usize,
}

pub struct KnowledgeGraph {
    strings: Interner,
    nodes: Vec<Node>,
    node_by_uid: HashMap<StrId, NodeId>,
    edges: Vec<Edge>,
    edges_by_type: Vec<Vec<u32>>,
}

impl KnowledgeGraph {
    pub fn new() -> Self {
        KnowledgeGraph {
            strings: Interner::new(),
            nodes: Vec::new(),
            node_by_uid: HashMap::new(),
            edges: Vec::new(),
            edges_by_type: vec![Vec::new(); EdgeType::COUNT],
        }
    }

    pub fn intern(&mut self, s: &str) -> StrId {
        self.strings.intern(s)
    }

    pub fn strings(&self) -> &Interner {
        &self.strings
    }

    /// Dedupe por uid: re-inserção do mesmo uid é no-op (mantém o primeiro).
    pub fn add_node(&mut self, node: Node) -> NodeId {
        if let Some(&existing) = self.node_by_uid.get(&node.uid) {
            return existing;
        }
        let id = NodeId(u32::try_from(self.nodes.len()).expect("mais de 4 bilhões de nós"));
        self.nodes.push(node);
        self.node_by_uid.insert(node.uid, id);
        id
    }

    pub fn node_id_by_uid(&self, uid: StrId) -> Option<NodeId> {
        self.node_by_uid.get(&uid).copied()
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.0 as usize]
    }

    /// Ids na ordem de inserção (paralela a `nodes()`).
    pub fn node_ids(&self) -> impl Iterator<Item = NodeId> + '_ {
        (0..self.nodes.len() as u32).map(NodeId)
    }

    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// Duplicatas permitidas (múltiplos call sites — spec §5).
    pub fn add_edge(&mut self, edge: Edge) {
        let idx = u32::try_from(self.edges.len()).expect("mais de 4 bilhões de arestas");
        self.edges_by_type[edge.ty.index()].push(idx);
        self.edges.push(edge);
    }

    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    pub fn edges_of_type(&self, ty: EdgeType) -> impl Iterator<Item = &Edge> {
        self.edges_by_type[ty.index()]
            .iter()
            .map(|&i| &self.edges[i as usize])
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    pub fn mem_stats(&self) -> MemStats {
        let nodes_bytes = self.nodes.capacity() * std::mem::size_of::<Node>();
        let edges_bytes = self.edges.capacity() * std::mem::size_of::<Edge>();
        let interner_bytes = self.strings.mem_bytes();
        let uid_index_bytes =
            self.node_by_uid.capacity() * (std::mem::size_of::<(StrId, NodeId)>() + 1);
        let type_index_bytes = self.edges_by_type.capacity() * std::mem::size_of::<Vec<u32>>()
            + self
                .edges_by_type
                .iter()
                .map(|v| v.capacity() * std::mem::size_of::<u32>())
                .sum::<usize>();
        MemStats {
            nodes_bytes,
            edges_bytes,
            interner_bytes,
            uid_index_bytes,
            type_index_bytes,
            total_bytes: nodes_bytes
                + edges_bytes
                + interner_bytes
                + uid_index_bytes
                + type_index_bytes,
        }
    }
}

impl Default for KnowledgeGraph {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EdgeType, NodeLabel};
    use std::mem::size_of;

    fn node(g: &mut KnowledgeGraph, uid: &str, label: NodeLabel) -> NodeId {
        let uid = g.intern(uid);
        let name = g.intern("x");
        let file = g.intern("f.rs");
        let lang = g.intern("rust");
        g.add_node(Node {
            uid,
            name,
            file,
            lang,
            start_line: 1,
            end_line: 2,
            label,
            flags: 0,
        })
    }

    #[test]
    fn packed_layout_holds() {
        assert_eq!(size_of::<Edge>(), 16, "Edge deve ter exatamente 16 bytes");
        assert!(size_of::<Node>() <= 32, "Node deve caber em 32 bytes");
    }

    #[test]
    fn add_node_dedupes_by_uid() {
        let mut g = KnowledgeGraph::new();
        let a = node(&mut g, "File:a.rs", NodeLabel::File);
        let b = node(&mut g, "File:a.rs", NodeLabel::File);
        assert_eq!(a, b);
        assert_eq!(g.node_count(), 1);
        let uid = g.intern("File:a.rs");
        assert_eq!(g.node_id_by_uid(uid), Some(a));
    }

    #[test]
    fn edges_indexed_by_type() {
        let mut g = KnowledgeGraph::new();
        let a = node(&mut g, "File:a.rs", NodeLabel::File);
        let b = node(&mut g, "Function:a.rs:x@1", NodeLabel::Function);
        let reason = g.intern("parse");
        g.add_edge(Edge {
            source: a,
            target: b,
            reason,
            ty: EdgeType::Defines,
            confidence: 100,
        });
        g.add_edge(Edge {
            source: b,
            target: b,
            reason,
            ty: EdgeType::Calls,
            confidence: 95,
        });
        assert_eq!(g.edge_count(), 2);
        assert_eq!(g.edges_of_type(EdgeType::Defines).count(), 1);
        assert_eq!(g.edges_of_type(EdgeType::Calls).count(), 1);
        assert_eq!(g.edges_of_type(EdgeType::Imports).count(), 0);
    }

    #[test]
    fn mem_stats_totals() {
        let mut g = KnowledgeGraph::new();
        let a = node(&mut g, "File:a.rs", NodeLabel::File);
        let reason = g.intern("structure");
        g.add_edge(Edge {
            source: a,
            target: a,
            reason,
            ty: EdgeType::Contains,
            confidence: 100,
        });
        let m = g.mem_stats();
        assert!(m.nodes_bytes > 0);
        assert!(m.edges_bytes > 0);
        assert!(m.interner_bytes > 0);
        assert_eq!(
            m.total_bytes,
            m.nodes_bytes
                + m.edges_bytes
                + m.interner_bytes
                + m.uid_index_bytes
                + m.type_index_bytes
        );
    }
}
