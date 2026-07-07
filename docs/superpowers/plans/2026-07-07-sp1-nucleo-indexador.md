# SP1 — Núcleo Indexador: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** CLI `cartoengram analyze <path>` que parseia 5 linguagens com tree-sitter em paralelo e monta um grafo compacto em memória (Edge 16 bytes, Node ≤ 32 bytes) com stats + export JSONL determinístico.

**Architecture:** 3 crates (`graph` puro-dados, `ingest` scan/parse/build, `cli` orquestração). Parse paralelo via rayon produz `FileFacts` (dados puros); merge single-threaded determinístico monta o grafo com strings interned. Sem banco de dados (SP2) e sem resolução cross-file (SP3).

**Tech Stack:** Rust edition 2024 (MSRV 1.85), tree-sitter 0.25 + grammars 0.23, rayon, hashbrown, crate `ignore`, clap 4, serde/serde_json.

**Spec:** `docs/superpowers/specs/2026-07-06-sp1-nucleo-indexador-design.md`

## Global Constraints

- Edition 2024, `rust-version = "1.85"`.
- Dependências (spec §10): `tree-sitter = "0.25"`, `streaming-iterator = "0.1"`, `tree-sitter-python = "0.23"`, `tree-sitter-typescript = "0.23"`, `tree-sitter-javascript = "0.23"`, `tree-sitter-rust = "0.23"`, `ignore = "0.4"`, `rayon = "1.10"`, `hashbrown = "0.15"`, `clap = "4"` (derive), `serde = "1"` (derive), `serde_json = "1"`, `anyhow = "1"`; dev: `tempfile = "3"`. Sem rede em runtime, sem telemetria.
- Asserts de layout em teste: `size_of::<Edge>() == 16`, `size_of::<Node>() <= 32`.
- Patologia por-arquivo NUNCA aborta o analyze (spec §8): contadores `skipped_too_large`, `skipped_non_utf8`, `files_with_syntax_errors`, `files_failed`, `unresolved_calls`, `calls_without_enclosing`.
- Confidences: CONTAINS/DEFINES = 100 (reasons `"structure"`/`"parse"`); CALLS tier-1 = 95 (reason `"tier-1"`).
- uid: `Folder:{rel}` · `File:{rel}` · `{Label}:{rel}:{name}@{start_line}`. Folder/File: `start=0,end=0`, `lang=""` para Folder.
- Determinismo: merge em ordem de `rel_path`; JSONL byte-idêntico entre execuções, independente de `--threads`.
- Exit codes: 0 sucesso (mesmo com skips), 1 erro de ambiente, 2 uso incorreto (clap).
- Commits frequentes com mensagens convencionais (`feat:`, `test:`, `chore:`).

---

### Task 1: Workspace + Interner

**Files:**
- Modify: `Cargo.toml` (raiz — substitui o stub)
- Modify: `crates/graph/Cargo.toml`
- Modify: `crates/graph/src/lib.rs` (substitui o stub)
- Create: `crates/graph/src/interner.rs`

**Interfaces:**
- Consumes: nada (primeiro task).
- Produces: `StrId` (Copy, Eq, Hash, Ord); `Interner::new()`, `intern(&mut self, &str) -> StrId`, `get(&self, StrId) -> &str`, `len(&self) -> usize`, `mem_bytes(&self) -> usize`.

- [ ] **Step 1: Substituir manifestos do workspace**

`Cargo.toml` (raiz) — conteúdo completo (membros só com o crate existente; `ingest`/`cli` entram nos Tasks 5/10):

```toml
[workspace]
resolver = "2"
members = ["crates/graph"]

[workspace.package]
version = "0.1.0"
edition = "2024"
rust-version = "1.85"

[workspace.dependencies]
cartoengram-graph = { path = "crates/graph" }
anyhow = "1"
hashbrown = "0.15"
rayon = "1.10"
ignore = "0.4"
clap = { version = "4", features = ["derive"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
tree-sitter = "0.25"
streaming-iterator = "0.1"
tree-sitter-python = "0.23"
tree-sitter-typescript = "0.23"
tree-sitter-javascript = "0.23"
tree-sitter-rust = "0.23"
tempfile = "3"

[profile.release]
lto = "thin"
codegen-units = 1
```

`crates/graph/Cargo.toml`:

```toml
[package]
name = "cartoengram-graph"
description = "Grafo de conhecimento compacto: strings interned, ids u32, nós/arestas empacotados"
version.workspace = true
edition.workspace = true
rust-version.workspace = true

[dependencies]
hashbrown = { workspace = true }
serde = { workspace = true }
serde_json = { workspace = true }
```

`crates/graph/src/lib.rs` (substitui o stub inteiro; módulos comentados entram nos Tasks 2–4):

```rust
//! Grafo de conhecimento compacto.
//!
//! Cada [`Edge`] é uma struct de 16 bytes e cada string vive exatamente uma
//! vez no [`Interner`] — vs ~250–500 bytes/aresta em objetos V8 no GitNexus.

mod interner;
// mod schema;   // Task 2
// mod graph;    // Task 3
// mod jsonl;    // Task 4

pub use interner::{Interner, StrId};
```

- [ ] **Step 2: Escrever os testes do interner (falhando)**

Final de `crates/graph/src/interner.rs` (arquivo começa só com os testes + `use super::*;` — a implementação vem no Step 4):

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intern_dedupes() {
        let mut i = Interner::new();
        let a = i.intern("hello");
        let b = i.intern("hello");
        let c = i.intern("world");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(i.len(), 2);
    }

    #[test]
    fn get_roundtrips() {
        let mut i = Interner::new();
        let a = i.intern("çãó-unicode");
        let b = i.intern("");
        assert_eq!(i.get(a), "çãó-unicode");
        assert_eq!(i.get(b), "");
    }

    #[test]
    fn ids_are_dense_and_ordered() {
        let mut i = Interner::new();
        let a = i.intern("a");
        let b = i.intern("b");
        assert!(a < b);
        assert_eq!(i.len(), 2);
    }

    #[test]
    fn mem_bytes_grows() {
        let mut i = Interner::new();
        let before = i.mem_bytes();
        for n in 0..1000 {
            i.intern(&format!("symbol_number_{n}"));
        }
        assert!(i.mem_bytes() > before);
    }
}
```

- [ ] **Step 3: Rodar e ver falhar**

Run: `cargo test -p cartoengram-graph`
Expected: erro de compilação — `Interner` não definido.

- [ ] **Step 4: Implementar o interner**

Topo de `crates/graph/src/interner.rs` (antes do `#[cfg(test)]`):

```rust
use hashbrown::HashTable;
use std::hash::{BuildHasher, RandomState};

/// Id de string interned — índice denso u32.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct StrId(pub(crate) u32);

/// Interner: um único buffer `String` + spans; cada string única custa
/// seus bytes UTF-8 + 8 bytes de span + ~5 bytes de hash table.
pub struct Interner {
    buf: String,
    spans: Vec<(u32, u32)>,
    table: HashTable<StrId>,
    hasher: RandomState,
}

impl Interner {
    pub fn new() -> Self {
        Interner {
            buf: String::new(),
            spans: Vec::new(),
            table: HashTable::new(),
            hasher: RandomState::new(),
        }
    }

    pub fn intern(&mut self, s: &str) -> StrId {
        let Self { buf, spans, table, hasher } = self;
        let hash = hasher.hash_one(s);
        if let Some(&id) = table.find(hash, |&id| {
            let (a, b) = spans[id.0 as usize];
            &buf[a as usize..b as usize] == s
        }) {
            return id;
        }
        let start = buf.len() as u32;
        buf.push_str(s);
        let id = StrId(u32::try_from(spans.len()).expect("mais de 4 bilhões de strings"));
        spans.push((start, buf.len() as u32));
        table.insert_unique(hash, id, |&id| {
            let (a, b) = spans[id.0 as usize];
            hasher.hash_one(&buf[a as usize..b as usize])
        });
        id
    }

    pub fn get(&self, id: StrId) -> &str {
        let (a, b) = self.spans[id.0 as usize];
        &self.buf[a as usize..b as usize]
    }

    pub fn len(&self) -> usize {
        self.spans.len()
    }

    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    /// Estimativa de bytes residentes (buffer + spans + hash table).
    pub fn mem_bytes(&self) -> usize {
        self.buf.capacity()
            + self.spans.capacity() * size_of::<(u32, u32)>()
            + self.table.capacity() * (size_of::<StrId>() + 1)
    }
}

impl Default for Interner {
    fn default() -> Self {
        Self::new()
    }
}
```

- [ ] **Step 5: Rodar e ver passar**

Run: `cargo test -p cartoengram-graph`
Expected: `test result: ok. 4 passed`

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml crates/graph
git commit -m "feat(graph): workspace SP1 + interner compacto com TDD"
```

---

### Task 2: Schema — NodeLabel e EdgeType

**Files:**
- Create: `crates/graph/src/schema.rs`
- Modify: `crates/graph/src/lib.rs`

**Interfaces:**
- Consumes: nada.
- Produces: `NodeLabel` (enum `u8`, 37 variantes, `as_str() -> &'static str`); `EdgeType` (enum `u8`, 33 variantes, `as_str()`, `const COUNT: usize = 33`, `fn index(self) -> usize`).

- [ ] **Step 1: Testes (falhando)**

Final de `crates/graph/src/schema.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_roundtrip_as_str() {
        assert_eq!(NodeLabel::Function.as_str(), "Function");
        assert_eq!(NodeLabel::BasicBlock.as_str(), "BasicBlock");
        assert_eq!(NodeLabel::Folder.as_str(), "Folder");
    }

    #[test]
    fn edge_types_have_dense_indices() {
        assert_eq!(EdgeType::COUNT, 33);
        assert_eq!(EdgeType::Contains.index(), 0);
        assert_eq!(EdgeType::CallSummary.index(), 32);
        assert_eq!(EdgeType::Calls.as_str(), "CALLS");
        assert_eq!(EdgeType::Contains.as_str(), "CONTAINS");
        assert_eq!(EdgeType::Defines.as_str(), "DEFINES");
    }

    #[test]
    fn enums_are_one_byte() {
        assert_eq!(size_of::<NodeLabel>(), 1);
        assert_eq!(size_of::<EdgeType>(), 1);
    }
}
```

- [ ] **Step 2: Rodar e ver falhar**

Run: `cargo test -p cartoengram-graph schema`
Expected: erro de compilação — módulo/tipos inexistentes (descomente `mod schema;` e adicione `pub use schema::{EdgeType, NodeLabel};` em `lib.rs` primeiro; a falha passa a ser "cannot find `NodeLabel`").

- [ ] **Step 3: Implementar**

Topo de `crates/graph/src/schema.rs`:

```rust
/// Os 37 labels de nó do schema GitNexus (baseline do sucessor — spec §5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum NodeLabel {
    Project, Package, Module, Folder, File, Class, Function, Method,
    Variable, Interface, Enum, Decorator, Import, Type, CodeElement,
    Community, Process, Struct, Macro, Typedef, Union, Namespace, Trait,
    Impl, TypeAlias, Const, Static, Property, Record, Delegate,
    Annotation, Constructor, Template, Section, Route, Tool, BasicBlock,
}

impl NodeLabel {
    pub fn as_str(self) -> &'static str {
        match self {
            NodeLabel::Project => "Project",
            NodeLabel::Package => "Package",
            NodeLabel::Module => "Module",
            NodeLabel::Folder => "Folder",
            NodeLabel::File => "File",
            NodeLabel::Class => "Class",
            NodeLabel::Function => "Function",
            NodeLabel::Method => "Method",
            NodeLabel::Variable => "Variable",
            NodeLabel::Interface => "Interface",
            NodeLabel::Enum => "Enum",
            NodeLabel::Decorator => "Decorator",
            NodeLabel::Import => "Import",
            NodeLabel::Type => "Type",
            NodeLabel::CodeElement => "CodeElement",
            NodeLabel::Community => "Community",
            NodeLabel::Process => "Process",
            NodeLabel::Struct => "Struct",
            NodeLabel::Macro => "Macro",
            NodeLabel::Typedef => "Typedef",
            NodeLabel::Union => "Union",
            NodeLabel::Namespace => "Namespace",
            NodeLabel::Trait => "Trait",
            NodeLabel::Impl => "Impl",
            NodeLabel::TypeAlias => "TypeAlias",
            NodeLabel::Const => "Const",
            NodeLabel::Static => "Static",
            NodeLabel::Property => "Property",
            NodeLabel::Record => "Record",
            NodeLabel::Delegate => "Delegate",
            NodeLabel::Annotation => "Annotation",
            NodeLabel::Constructor => "Constructor",
            NodeLabel::Template => "Template",
            NodeLabel::Section => "Section",
            NodeLabel::Route => "Route",
            NodeLabel::Tool => "Tool",
            NodeLabel::BasicBlock => "BasicBlock",
        }
    }
}

/// Os 33 tipos de aresta do schema GitNexus (spec §5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum EdgeType {
    Contains, Calls, Inherits, MethodOverrides, MethodImplements,
    Imports, Uses, Defines, Decorates, Implements, Extends, HasMethod,
    HasProperty, Accesses, MemberOf, StepInProcess, HandlesRoute,
    Fetches, HandlesTool, EntryPointOf, Wraps, Queries, Injects,
    BindsEventHandler, EmitsEvent, Cfg, ReachingDef, Tainted, Sanitizes,
    TaintPath, Cdg, PostDominate, CallSummary,
}

impl EdgeType {
    pub const COUNT: usize = 33;

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn as_str(self) -> &'static str {
        match self {
            EdgeType::Contains => "CONTAINS",
            EdgeType::Calls => "CALLS",
            EdgeType::Inherits => "INHERITS",
            EdgeType::MethodOverrides => "METHOD_OVERRIDES",
            EdgeType::MethodImplements => "METHOD_IMPLEMENTS",
            EdgeType::Imports => "IMPORTS",
            EdgeType::Uses => "USES",
            EdgeType::Defines => "DEFINES",
            EdgeType::Decorates => "DECORATES",
            EdgeType::Implements => "IMPLEMENTS",
            EdgeType::Extends => "EXTENDS",
            EdgeType::HasMethod => "HAS_METHOD",
            EdgeType::HasProperty => "HAS_PROPERTY",
            EdgeType::Accesses => "ACCESSES",
            EdgeType::MemberOf => "MEMBER_OF",
            EdgeType::StepInProcess => "STEP_IN_PROCESS",
            EdgeType::HandlesRoute => "HANDLES_ROUTE",
            EdgeType::Fetches => "FETCHES",
            EdgeType::HandlesTool => "HANDLES_TOOL",
            EdgeType::EntryPointOf => "ENTRY_POINT_OF",
            EdgeType::Wraps => "WRAPS",
            EdgeType::Queries => "QUERIES",
            EdgeType::Injects => "INJECTS",
            EdgeType::BindsEventHandler => "BINDS_EVENT_HANDLER",
            EdgeType::EmitsEvent => "EMITS_EVENT",
            EdgeType::Cfg => "CFG",
            EdgeType::ReachingDef => "REACHING_DEF",
            EdgeType::Tainted => "TAINTED",
            EdgeType::Sanitizes => "SANITIZES",
            EdgeType::TaintPath => "TAINT_PATH",
            EdgeType::Cdg => "CDG",
            EdgeType::PostDominate => "POST_DOMINATE",
            EdgeType::CallSummary => "CALL_SUMMARY",
        }
    }
}
```

Em `crates/graph/src/lib.rs`, descomentar/adicionar:

```rust
mod schema;
pub use schema::{EdgeType, NodeLabel};
```

- [ ] **Step 4: Rodar e ver passar**

Run: `cargo test -p cartoengram-graph`
Expected: `test result: ok. 7 passed` (4 do interner + 3 do schema)

- [ ] **Step 5: Commit**

```bash
git add crates/graph
git commit -m "feat(graph): schema NodeLabel/EdgeType (baseline GitNexus, enums u8)"
```

---

### Task 3: Graph core — Node, Edge, KnowledgeGraph, MemStats

**Files:**
- Create: `crates/graph/src/graph.rs`
- Modify: `crates/graph/src/lib.rs`

**Interfaces:**
- Consumes: `Interner`, `StrId`, `NodeLabel`, `EdgeType`.
- Produces:
  - `NodeId` (Copy, Eq, Hash, Debug)
  - `Node { uid, name, file, lang: StrId, start_line, end_line: u32, label: NodeLabel, flags: u16 }`
  - `Edge { source, target: NodeId, reason: StrId, ty: EdgeType, confidence: u8 }`
  - `pub const FLAG_EXPORTED: u16 = 1;`
  - `KnowledgeGraph::new()`, `intern(&mut self, &str) -> StrId`, `add_node(Node) -> NodeId` (dedupe por uid), `node_id_by_uid(StrId) -> Option<NodeId>`, `node(NodeId) -> &Node`, `nodes() -> &[Node]`, `add_edge(Edge)`, `edges() -> &[Edge]`, `edges_of_type(EdgeType) -> impl Iterator<Item = &Edge>`, `node_count()`, `edge_count()`, `strings() -> &Interner`, `mem_stats() -> MemStats`
  - `MemStats { nodes_bytes, edges_bytes, interner_bytes, uid_index_bytes, type_index_bytes, total_bytes: usize }` (derive `serde::Serialize`)

- [ ] **Step 1: Testes (falhando)**

Final de `crates/graph/src/graph.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EdgeType, NodeLabel};

    fn node(g: &mut KnowledgeGraph, uid: &str, label: NodeLabel) -> NodeId {
        let uid = g.intern(uid);
        let name = g.intern("x");
        let file = g.intern("f.rs");
        let lang = g.intern("rust");
        g.add_node(Node {
            uid, name, file, lang,
            start_line: 1, end_line: 2,
            label, flags: 0,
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
        g.add_edge(Edge { source: a, target: b, reason, ty: EdgeType::Defines, confidence: 100 });
        g.add_edge(Edge { source: b, target: b, reason, ty: EdgeType::Calls, confidence: 95 });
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
        g.add_edge(Edge { source: a, target: a, reason, ty: EdgeType::Contains, confidence: 100 });
        let m = g.mem_stats();
        assert!(m.nodes_bytes > 0);
        assert!(m.edges_bytes > 0);
        assert!(m.interner_bytes > 0);
        assert_eq!(
            m.total_bytes,
            m.nodes_bytes + m.edges_bytes + m.interner_bytes + m.uid_index_bytes + m.type_index_bytes
        );
    }
}
```

- [ ] **Step 2: Rodar e ver falhar**

Run: `cargo test -p cartoengram-graph graph`
Expected: erro de compilação (tipos inexistentes) após adicionar `mod graph;` + `pub use graph::{Edge, KnowledgeGraph, MemStats, Node, NodeId};` e `pub const FLAG_EXPORTED: u16 = 1;` em `lib.rs`.

- [ ] **Step 3: Implementar**

Topo de `crates/graph/src/graph.rs`:

```rust
use crate::interner::{Interner, StrId};
use crate::schema::{EdgeType, NodeLabel};
use hashbrown::HashMap;
use serde::Serialize;

/// Índice denso na arena de nós.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct NodeId(pub(crate) u32);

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
        self.edges_by_type[ty.index()].iter().map(|&i| &self.edges[i as usize])
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    pub fn mem_stats(&self) -> MemStats {
        let nodes_bytes = self.nodes.capacity() * size_of::<Node>();
        let edges_bytes = self.edges.capacity() * size_of::<Edge>();
        let interner_bytes = self.strings.mem_bytes();
        let uid_index_bytes =
            self.node_by_uid.capacity() * (size_of::<(StrId, NodeId)>() + 1);
        let type_index_bytes = self.edges_by_type.capacity() * size_of::<Vec<u32>>()
            + self.edges_by_type.iter().map(|v| v.capacity() * size_of::<u32>()).sum::<usize>();
        MemStats {
            nodes_bytes,
            edges_bytes,
            interner_bytes,
            uid_index_bytes,
            type_index_bytes,
            total_bytes: nodes_bytes + edges_bytes + interner_bytes + uid_index_bytes + type_index_bytes,
        }
    }
}

impl Default for KnowledgeGraph {
    fn default() -> Self {
        Self::new()
    }
}
```

Em `crates/graph/src/lib.rs`, versão final desta task:

```rust
//! Grafo de conhecimento compacto.
//!
//! Cada [`Edge`] é uma struct de 16 bytes e cada string vive exatamente uma
//! vez no [`Interner`] — vs ~250–500 bytes/aresta em objetos V8 no GitNexus.

mod graph;
mod interner;
mod schema;
// mod jsonl;   // Task 4

pub use graph::{Edge, KnowledgeGraph, MemStats, Node, NodeId};
pub use interner::{Interner, StrId};
pub use schema::{EdgeType, NodeLabel};

/// Flag de nó: símbolo exportado/público no seu módulo.
pub const FLAG_EXPORTED: u16 = 1;
```

- [ ] **Step 4: Rodar e ver passar**

Run: `cargo test -p cartoengram-graph`
Expected: `test result: ok. 11 passed`

- [ ] **Step 5: Commit**

```bash
git add crates/graph
git commit -m "feat(graph): KnowledgeGraph com Node 28B / Edge 16B, dedupe por uid e índice por tipo"
```

---

### Task 4: Export JSONL determinístico

**Files:**
- Create: `crates/graph/src/jsonl.rs`
- Modify: `crates/graph/src/lib.rs` (adicionar `mod jsonl;` + `pub use jsonl::write_jsonl;`)

**Interfaces:**
- Consumes: `KnowledgeGraph`, `FLAG_EXPORTED`.
- Produces: `pub fn write_jsonl(graph: &KnowledgeGraph, nodes_out: &mut impl std::io::Write, edges_out: &mut impl std::io::Write) -> std::io::Result<()>` — nós em ordem de `NodeId`, arestas em ordem de inserção; uma linha JSON por item, `\n` no final de cada linha.

Formato das linhas (spec §5):
```json
{"uid":"Function:src/a.ts:foo@10","label":"Function","name":"foo","file":"src/a.ts","lang":"typescript","start":10,"end":18,"exported":true}
{"src":"Function:src/a.ts:bar@20","dst":"Function:src/a.ts:foo@10","type":"CALLS","confidence":95,"reason":"tier-1"}
```

- [ ] **Step 1: Teste (falhando)**

Final de `crates/graph/src/jsonl.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Edge, EdgeType, KnowledgeGraph, Node, NodeLabel, FLAG_EXPORTED};

    #[test]
    fn writes_expected_lines() {
        let mut g = KnowledgeGraph::new();
        let uid_a = g.intern("File:src/a.ts");
        let name_a = g.intern("a.ts");
        let file = g.intern("src/a.ts");
        let lang = g.intern("typescript");
        let a = g.add_node(Node {
            uid: uid_a, name: name_a, file, lang,
            start_line: 0, end_line: 0,
            label: NodeLabel::File, flags: 0,
        });
        let uid_f = g.intern("Function:src/a.ts:foo@10");
        let name_f = g.intern("foo");
        let f = g.add_node(Node {
            uid: uid_f, name: name_f, file, lang,
            start_line: 10, end_line: 18,
            label: NodeLabel::Function, flags: FLAG_EXPORTED,
        });
        let reason = g.intern("parse");
        g.add_edge(Edge { source: a, target: f, reason, ty: EdgeType::Defines, confidence: 100 });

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
```

- [ ] **Step 2: Rodar e ver falhar**

Run: `cargo test -p cartoengram-graph jsonl`
Expected: erro de compilação — `write_jsonl` não existe.

- [ ] **Step 3: Implementar**

Topo de `crates/graph/src/jsonl.rs`:

```rust
use crate::graph::KnowledgeGraph;
use crate::FLAG_EXPORTED;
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
```

- [ ] **Step 4: Rodar e ver passar**

Run: `cargo test -p cartoengram-graph`
Expected: `test result: ok. 12 passed`

- [ ] **Step 5: Commit**

```bash
git add crates/graph
git commit -m "feat(graph): export JSONL determinístico (nodes.jsonl/edges.jsonl)"
```

---

### Task 5: Crate ingest — linguagens, queries e bundles

**Files:**
- Modify: `Cargo.toml` (raiz — adicionar membro)
- Create: `crates/ingest/Cargo.toml`
- Create: `crates/ingest/src/lib.rs`
- Create: `crates/ingest/src/languages.rs`

**Interfaces:**
- Consumes: `NodeLabel` (cartoengram-graph).
- Produces:
  - `Lang` (Copy, Eq, Debug): `Python | TypeScript | Tsx | JavaScript | Rust`
  - `Lang::from_path(&Path) -> Option<Lang>`; `Lang::name(self) -> &'static str` (`"python" | "typescript" | "tsx" | "javascript" | "rust"`); `Lang::ALL: [Lang; 5]`
  - `Lang::bundle(self) -> &'static LangBundle` com `LangBundle { language: tree_sitter::Language, query: tree_sitter::Query, cap_name: u32, cap_call: Option<u32>, def_caps: Vec<(u32, NodeLabel)> }`

- [ ] **Step 1: Manifests**

Raiz `Cargo.toml`: `members = ["crates/graph", "crates/ingest"]` e adicionar em `[workspace.dependencies]`: `cartoengram-ingest = { path = "crates/ingest" }`.

`crates/ingest/Cargo.toml`:

```toml
[package]
name = "cartoengram-ingest"
description = "Scan + parse tree-sitter + build do grafo compacto"
version.workspace = true
edition.workspace = true
rust-version.workspace = true

[dependencies]
cartoengram-graph = { workspace = true }
anyhow = { workspace = true }
hashbrown = { workspace = true }
ignore = { workspace = true }
rayon = { workspace = true }
serde = { workspace = true }
tree-sitter = { workspace = true }
streaming-iterator = { workspace = true }
tree-sitter-python = { workspace = true }
tree-sitter-typescript = { workspace = true }
tree-sitter-javascript = { workspace = true }
tree-sitter-rust = { workspace = true }

[dev-dependencies]
tempfile = { workspace = true }
```

`crates/ingest/src/lib.rs` (inicial):

```rust
//! Pipeline de ingestão do cartoengram: scan → structure → parse → build.

mod languages;
// mod scan;       // Task 6
// mod parse;      // Task 7
// mod structure;  // Task 8
// mod build;      // Task 8
// mod pipeline;   // Task 9

pub use languages::{Lang, LangBundle};
```

- [ ] **Step 2: Testes (falhando)**

Final de `crates/ingest/src/languages.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn extension_mapping() {
        assert_eq!(Lang::from_path(Path::new("a/b.py")), Some(Lang::Python));
        assert_eq!(Lang::from_path(Path::new("a.ts")), Some(Lang::TypeScript));
        assert_eq!(Lang::from_path(Path::new("a.mts")), Some(Lang::TypeScript));
        assert_eq!(Lang::from_path(Path::new("a.tsx")), Some(Lang::Tsx));
        assert_eq!(Lang::from_path(Path::new("a.jsx")), Some(Lang::JavaScript));
        assert_eq!(Lang::from_path(Path::new("a.mjs")), Some(Lang::JavaScript));
        assert_eq!(Lang::from_path(Path::new("a.rs")), Some(Lang::Rust));
        assert_eq!(Lang::from_path(Path::new("a.go")), None);
        assert_eq!(Lang::from_path(Path::new("Makefile")), None);
    }

    #[test]
    fn all_bundles_compile_and_resolve_captures() {
        for lang in Lang::ALL {
            let b = lang.bundle();
            assert!(!b.def_caps.is_empty(), "{lang:?} sem @definition.*");
            assert!(b.cap_call.is_some(), "{lang:?} sem @call.name");
            // cap_name é validado na construção (expect).
            let _ = b.cap_name;
        }
    }
}
```

- [ ] **Step 3: Rodar e ver falhar**

Run: `cargo test -p cartoengram-ingest`
Expected: erro de compilação — `Lang` não definido.

- [ ] **Step 4: Implementar**

Topo de `crates/ingest/src/languages.rs`:

```rust
use cartoengram_graph::NodeLabel;
use std::path::Path;
use std::sync::LazyLock;
use tree_sitter::{Language, Query};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Lang {
    Python,
    TypeScript,
    Tsx,
    JavaScript,
    Rust,
}

pub struct LangBundle {
    pub language: Language,
    pub query: Query,
    pub cap_name: u32,
    pub cap_call: Option<u32>,
    pub def_caps: Vec<(u32, NodeLabel)>,
}

const PY_QUERY: &str = r#"
(function_definition name: (identifier) @name) @definition.function
(class_definition name: (identifier) @name) @definition.class
(call function: (identifier) @call.name)
(call function: (attribute attribute: (identifier) @call.name))
"#;

const TS_QUERY: &str = r#"
(function_declaration name: (identifier) @name) @definition.function
(class_declaration name: (type_identifier) @name) @definition.class
(method_definition name: (property_identifier) @name) @definition.method
(interface_declaration name: (type_identifier) @name) @definition.interface
(enum_declaration name: (identifier) @name) @definition.enum
(variable_declarator name: (identifier) @name value: (arrow_function)) @definition.function
(call_expression function: (identifier) @call.name)
(call_expression function: (member_expression property: (property_identifier) @call.name))
"#;

const JS_QUERY: &str = r#"
(function_declaration name: (identifier) @name) @definition.function
(class_declaration name: (identifier) @name) @definition.class
(method_definition name: (property_identifier) @name) @definition.method
(variable_declarator name: (identifier) @name value: (arrow_function)) @definition.function
(call_expression function: (identifier) @call.name)
(call_expression function: (member_expression property: (property_identifier) @call.name))
"#;

const RS_QUERY: &str = r#"
(function_item name: (identifier) @name) @definition.function
(struct_item name: (type_identifier) @name) @definition.struct
(enum_item name: (type_identifier) @name) @definition.enum
(trait_item name: (type_identifier) @name) @definition.trait
(call_expression function: (identifier) @call.name)
(call_expression function: (field_expression field: (field_identifier) @call.name))
(call_expression function: (scoped_identifier name: (identifier) @call.name))
"#;

fn build_bundle(language: Language, query_src: &str, lang_name: &str) -> LangBundle {
    let query = Query::new(&language, query_src)
        .unwrap_or_else(|e| panic!("query de {lang_name} não compila: {e}"));
    let mut cap_name = None;
    let mut cap_call = None;
    let mut def_caps = Vec::new();
    for (i, cname) in query.capture_names().iter().enumerate() {
        let i = i as u32;
        match *cname {
            "name" => cap_name = Some(i),
            "call.name" => cap_call = Some(i),
            other => {
                if let Some(suffix) = other.strip_prefix("definition.") {
                    let label = match suffix {
                        "function" => NodeLabel::Function,
                        "class" => NodeLabel::Class,
                        "method" => NodeLabel::Method,
                        "interface" => NodeLabel::Interface,
                        "struct" => NodeLabel::Struct,
                        "enum" => NodeLabel::Enum,
                        "trait" => NodeLabel::Trait,
                        _ => panic!("capture desconhecida em {lang_name}: @{other}"),
                    };
                    def_caps.push((i, label));
                }
            }
        }
    }
    LangBundle {
        language,
        query,
        cap_name: cap_name.unwrap_or_else(|| panic!("{lang_name}: falta @name")),
        cap_call,
        def_caps,
    }
}

static BUNDLES: LazyLock<[LangBundle; 5]> = LazyLock::new(|| {
    [
        build_bundle(tree_sitter_python::LANGUAGE.into(), PY_QUERY, "python"),
        build_bundle(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(), TS_QUERY, "typescript"),
        build_bundle(tree_sitter_typescript::LANGUAGE_TSX.into(), TS_QUERY, "tsx"),
        build_bundle(tree_sitter_javascript::LANGUAGE.into(), JS_QUERY, "javascript"),
        build_bundle(tree_sitter_rust::LANGUAGE.into(), RS_QUERY, "rust"),
    ]
});

impl Lang {
    pub const ALL: [Lang; 5] =
        [Lang::Python, Lang::TypeScript, Lang::Tsx, Lang::JavaScript, Lang::Rust];

    pub fn from_path(path: &Path) -> Option<Lang> {
        match path.extension()?.to_str()? {
            "py" => Some(Lang::Python),
            "ts" | "mts" | "cts" => Some(Lang::TypeScript),
            "tsx" => Some(Lang::Tsx),
            "js" | "jsx" | "mjs" | "cjs" => Some(Lang::JavaScript),
            "rs" => Some(Lang::Rust),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Lang::Python => "python",
            Lang::TypeScript => "typescript",
            Lang::Tsx => "tsx",
            Lang::JavaScript => "javascript",
            Lang::Rust => "rust",
        }
    }

    fn idx(self) -> usize {
        match self {
            Lang::Python => 0,
            Lang::TypeScript => 1,
            Lang::Tsx => 2,
            Lang::JavaScript => 3,
            Lang::Rust => 4,
        }
    }

    pub fn bundle(self) -> &'static LangBundle {
        &BUNDLES[self.idx()]
    }
}
```

- [ ] **Step 5: Rodar e ver passar**

Run: `cargo test -p cartoengram-ingest`
Expected: `test result: ok. 2 passed` (primeira compilação das grammars C demora alguns minutos)

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml crates/ingest
git commit -m "feat(ingest): 5 linguagens com queries tree-sitter e capture tags unificadas"
```

---

### Task 6: Scan

**Files:**
- Create: `crates/ingest/src/scan.rs`
- Modify: `crates/ingest/src/lib.rs` (adicionar `mod scan;` + `pub use scan::{scan, ScanOutput, ScannedFile};`)

**Interfaces:**
- Consumes: `Lang`.
- Produces:
  - `ScannedFile { rel_path: String, abs_path: PathBuf, lang: Lang, size: u64 }`
  - `ScanOutput { files: Vec<ScannedFile>, skipped_too_large: u32 }`
  - `pub fn scan(root: &Path, max_file_size: u64) -> anyhow::Result<ScanOutput>` — respeita `.gitignore` mesmo sem repo git (`require_git(false)`), pula hidden, filtra extensões suportadas, ordena por `rel_path`.

- [ ] **Step 1: Testes (falhando)**

Final de `crates/ingest/src/scan.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::create_dir_all(p.join("src")).unwrap();
        std::fs::create_dir_all(p.join("node_modules/dep")).unwrap();
        std::fs::write(p.join("src/app.ts"), "export function a() {}\n").unwrap();
        std::fs::write(p.join("src/big.ts"), "x".repeat(64)).unwrap();
        std::fs::write(p.join("src/lib.rs"), "pub fn b() {}\n").unwrap();
        std::fs::write(p.join("README.md"), "# doc\n").unwrap();
        std::fs::write(p.join("node_modules/dep/index.js"), "module.exports = 1;\n").unwrap();
        std::fs::write(p.join(".gitignore"), "node_modules/\n").unwrap();
        dir
    }

    #[test]
    fn respects_gitignore_extensions_and_order() {
        let dir = fixture();
        let out = scan(dir.path(), 1_500_000).unwrap();
        let rels: Vec<&str> = out.files.iter().map(|f| f.rel_path.as_str()).collect();
        assert_eq!(rels, vec!["src/app.ts", "src/big.ts", "src/lib.rs"]);
        assert_eq!(out.files[0].lang, Lang::TypeScript);
        assert_eq!(out.files[2].lang, Lang::Rust);
        assert_eq!(out.skipped_too_large, 0);
    }

    #[test]
    fn caps_file_size() {
        let dir = fixture();
        let out = scan(dir.path(), 32).unwrap();
        let rels: Vec<&str> = out.files.iter().map(|f| f.rel_path.as_str()).collect();
        assert_eq!(rels, vec!["src/app.ts", "src/lib.rs"]);
        assert_eq!(out.skipped_too_large, 1);
    }

    #[test]
    fn missing_root_is_env_error() {
        assert!(scan(Path::new("/caminho/que/nao/existe"), 1_500_000).is_err());
    }
}
```

- [ ] **Step 2: Rodar e ver falhar**

Run: `cargo test -p cartoengram-ingest scan`
Expected: erro de compilação — `scan` não definido.

- [ ] **Step 3: Implementar**

Topo de `crates/ingest/src/scan.rs`:

```rust
use crate::languages::Lang;
use anyhow::{bail, Context};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct ScannedFile {
    pub rel_path: String,
    pub abs_path: PathBuf,
    pub lang: Lang,
    pub size: u64,
}

#[derive(Debug)]
pub struct ScanOutput {
    pub files: Vec<ScannedFile>,
    pub skipped_too_large: u32,
}

/// Walker com `.gitignore` (mesmo sem repo git), sem hidden, só extensões
/// suportadas, ordenado por `rel_path` (determinismo do merge — spec §5).
pub fn scan(root: &Path, max_file_size: u64) -> anyhow::Result<ScanOutput> {
    if !root.is_dir() {
        bail!("path não existe ou não é diretório: {}", root.display());
    }
    let root = root
        .canonicalize()
        .with_context(|| format!("sem acesso ao root: {}", root.display()))?;
    let mut files = Vec::new();
    let mut skipped_too_large: u32 = 0;
    let walker = ignore::WalkBuilder::new(&root)
        .require_git(false)
        .build();
    for entry in walker {
        let Ok(entry) = entry else { continue };
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let Some(lang) = Lang::from_path(entry.path()) else { continue };
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        if size > max_file_size {
            skipped_too_large += 1;
            continue;
        }
        let rel_path = entry
            .path()
            .strip_prefix(&root)
            .expect("entry sempre sob root")
            .to_string_lossy()
            .replace('\\', "/");
        files.push(ScannedFile { rel_path, abs_path: entry.path().to_path_buf(), lang, size });
    }
    files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok(ScanOutput { files, skipped_too_large })
}
```

- [ ] **Step 4: Rodar e ver passar**

Run: `cargo test -p cartoengram-ingest`
Expected: `test result: ok. 5 passed`

- [ ] **Step 5: Commit**

```bash
git add crates/ingest
git commit -m "feat(ingest): scan com gitignore, cap de tamanho e ordem determinística"
```

---

### Task 7: Parse — extração de FileFacts

**Files:**
- Create: `crates/ingest/src/parse.rs`
- Modify: `crates/ingest/src/lib.rs` (adicionar `mod parse;` + `pub use parse::{extract_facts, parse_files, CallFact, DefFact, FileFacts, ParseOutput};`)

**Interfaces:**
- Consumes: `Lang`, `LangBundle`, `ScannedFile`, `NodeLabel`.
- Produces:
  - `DefFact { label: NodeLabel, name: String, start_line: u32, end_line: u32, exported: bool }`
  - `CallFact { callee: String, line: u32 }`
  - `FileFacts { rel_path: String, lang: Lang, loc: u32, defs: Vec<DefFact>, calls: Vec<CallFact>, syntax_errors: bool }` — `defs` ordenado por `(start_line, name)`, `calls` por `(line, callee)`
  - `pub fn extract_facts(parser: &mut tree_sitter::Parser, lang: Lang, rel_path: &str, source: &str) -> FileFacts`
  - `ParseOutput { facts: Vec<FileFacts>, skipped_non_utf8: u32, files_failed: u32, files_with_syntax_errors: u32 }`
  - `pub fn parse_files(files: &[ScannedFile], threads: Option<usize>) -> ParseOutput` — rayon `map_init` (um `Parser` por thread), `catch_unwind` por arquivo, ordem de `files` preservada em `facts`.

Regras (spec §6): refinamento de label — `def` Python com ancestral `class_definition` (antes de outro `function_definition`) → `Method`; `function_item` Rust com ancestral `impl_item` (antes de outro `function_item`) → `Method`. Exported — Python: nome sem prefixo `_`; Rust: filho `visibility_modifier`; TS/TSX/JS: ancestral `export_statement` em até 4 níveis. Linhas 1-based (`row + 1`).

- [ ] **Step 1: Testes (falhando)**

Final de `crates/ingest/src/parse.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use cartoengram_graph::NodeLabel;

    fn facts(lang: Lang, src: &str) -> FileFacts {
        let mut parser = tree_sitter::Parser::new();
        extract_facts(&mut parser, lang, "test-file", src)
    }

    #[test]
    fn python_defs_methods_and_privacy() {
        let f = facts(
            Lang::Python,
            "def top(x):\n    return helper(x)\n\nclass Greeter:\n    def greet(self):\n        return top(1)\n\ndef _private():\n    pass\n",
        );
        let d: Vec<(&str, NodeLabel, bool)> =
            f.defs.iter().map(|d| (d.name.as_str(), d.label, d.exported)).collect();
        assert_eq!(
            d,
            vec![
                ("top", NodeLabel::Function, true),
                ("Greeter", NodeLabel::Class, true),
                ("greet", NodeLabel::Method, true),
                ("_private", NodeLabel::Function, false),
            ]
        );
        let c: Vec<(&str, u32)> = f.calls.iter().map(|c| (c.callee.as_str(), c.line)).collect();
        assert_eq!(c, vec![("helper", 2), ("top", 6)]);
        assert!(!f.syntax_errors);
        assert_eq!(f.loc, 9);
    }

    #[test]
    fn typescript_exports_methods_arrows() {
        let f = facts(
            Lang::TypeScript,
            "export function greet(name: string): string {\n  return decorate(name);\n}\n\nfunction decorate(s: string): string {\n  return s;\n}\n\nexport class Registry {\n  register(fn: () => void): void {\n    fn();\n  }\n}\n\nexport const shout = (s: string) => decorate(s);\n",
        );
        let d: Vec<(&str, NodeLabel, bool)> =
            f.defs.iter().map(|d| (d.name.as_str(), d.label, d.exported)).collect();
        assert_eq!(
            d,
            vec![
                ("greet", NodeLabel::Function, true),
                ("decorate", NodeLabel::Function, false),
                ("Registry", NodeLabel::Class, true),
                ("register", NodeLabel::Method, true),
                ("shout", NodeLabel::Function, true),
            ]
        );
        let c: Vec<(&str, u32)> = f.calls.iter().map(|c| (c.callee.as_str(), c.line)).collect();
        assert_eq!(
            c,
            vec![("decorate", 2), ("fn", 11), ("decorate", 15), ("toUpperCase", 15)]
        );
    }

    #[test]
    fn tsx_component() {
        let f = facts(
            Lang::Tsx,
            "export function Button({ label }: { label: string }) {\n  return <button>{label}</button>;\n}\n",
        );
        assert_eq!(f.defs.len(), 1);
        assert_eq!(f.defs[0].name, "Button");
        assert_eq!(f.defs[0].label, NodeLabel::Function);
        assert!(f.defs[0].exported);
        assert!(!f.syntax_errors);
    }

    #[test]
    fn javascript_member_calls() {
        let f = facts(
            Lang::JavaScript,
            "class App {\n  run() {\n    return format(\"go\");\n  }\n}\n\nfunction format(s) {\n  return s + \"!\";\n}\n\nconst boot = () => new App().run();\n",
        );
        let d: Vec<(&str, NodeLabel, bool)> =
            f.defs.iter().map(|d| (d.name.as_str(), d.label, d.exported)).collect();
        assert_eq!(
            d,
            vec![
                ("App", NodeLabel::Class, false),
                ("run", NodeLabel::Method, false),
                ("format", NodeLabel::Function, false),
                ("boot", NodeLabel::Function, false),
            ]
        );
        let c: Vec<(&str, u32)> = f.calls.iter().map(|c| (c.callee.as_str(), c.line)).collect();
        assert_eq!(c, vec![("format", 3), ("run", 11)]);
    }

    #[test]
    fn rust_impl_methods_pub_and_macros_ignored() {
        let f = facts(
            Lang::Rust,
            "pub struct Engine {\n    count: u32,\n}\n\nimpl Engine {\n    pub fn tick(&mut self) {\n        self.count += 1;\n        log(self.count);\n    }\n}\n\nfn log(n: u32) {\n    println!(\"tick {n}\");\n}\n\npub fn main() {\n    let mut e = Engine { count: 0 };\n    e.tick();\n}\n",
        );
        let d: Vec<(&str, NodeLabel, bool)> =
            f.defs.iter().map(|d| (d.name.as_str(), d.label, d.exported)).collect();
        assert_eq!(
            d,
            vec![
                ("Engine", NodeLabel::Struct, true),
                ("tick", NodeLabel::Method, true),
                ("log", NodeLabel::Function, false),
                ("main", NodeLabel::Function, true),
            ]
        );
        let c: Vec<(&str, u32)> = f.calls.iter().map(|c| (c.callee.as_str(), c.line)).collect();
        assert_eq!(c, vec![("log", 8), ("tick", 18)]);
    }

    #[test]
    fn syntax_errors_flagged_not_fatal() {
        let f = facts(Lang::Python, "def broken(:\n    pass\n");
        assert!(f.syntax_errors);
    }
}
```

- [ ] **Step 2: Rodar e ver falhar**

Run: `cargo test -p cartoengram-ingest parse`
Expected: erro de compilação — tipos/funções inexistentes.

- [ ] **Step 3: Implementar**

Topo de `crates/ingest/src/parse.rs`:

```rust
use crate::languages::Lang;
use crate::scan::ScannedFile;
use cartoengram_graph::NodeLabel;
use rayon::prelude::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
use streaming_iterator::StreamingIterator;
use tree_sitter::{Node as TsNode, Parser, QueryCursor};

#[derive(Clone, Debug, PartialEq)]
pub struct DefFact {
    pub label: NodeLabel,
    pub name: String,
    pub start_line: u32,
    pub end_line: u32,
    pub exported: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CallFact {
    pub callee: String,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct FileFacts {
    pub rel_path: String,
    pub lang: Lang,
    pub loc: u32,
    pub defs: Vec<DefFact>,
    pub calls: Vec<CallFact>,
    pub syntax_errors: bool,
}

#[derive(Debug, Default)]
pub struct ParseOutput {
    pub facts: Vec<FileFacts>,
    pub skipped_non_utf8: u32,
    pub files_failed: u32,
    pub files_with_syntax_errors: u32,
}

fn refine_label(lang: Lang, label: NodeLabel, node: TsNode) -> NodeLabel {
    if label != NodeLabel::Function {
        return label;
    }
    let (class_kind, func_kind) = match lang {
        Lang::Python => ("class_definition", "function_definition"),
        Lang::Rust => ("impl_item", "function_item"),
        _ => return label,
    };
    let mut cur = node.parent();
    while let Some(p) = cur {
        if p.kind() == class_kind {
            return NodeLabel::Method;
        }
        if p.kind() == func_kind {
            return NodeLabel::Function;
        }
        cur = p.parent();
    }
    label
}

fn is_exported(lang: Lang, node: TsNode, name: &str) -> bool {
    match lang {
        Lang::Python => !name.starts_with('_'),
        Lang::Rust => {
            let mut cursor = node.walk();
            let has_vis = node
                .named_children(&mut cursor)
                .any(|c| c.kind() == "visibility_modifier");
            has_vis
        }
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => {
            let mut cur = node.parent();
            for _ in 0..4 {
                let Some(p) = cur else { return false };
                if p.kind() == "export_statement" {
                    return true;
                }
                cur = p.parent();
            }
            false
        }
    }
}

/// Extrai fatos de um arquivo. Nunca entra em pânico por conteúdo — árvore com
/// `ERROR` nodes é processada normalmente e apenas flagueada (spec §8).
pub fn extract_facts(parser: &mut Parser, lang: Lang, rel_path: &str, source: &str) -> FileFacts {
    let bundle = lang.bundle();
    parser
        .set_language(&bundle.language)
        .expect("grammar embutida sempre compatível");
    let loc = source.lines().count() as u32;
    let mut defs = Vec::new();
    let mut calls = Vec::new();
    let Some(tree) = parser.parse(source.as_bytes(), None) else {
        return FileFacts {
            rel_path: rel_path.to_string(),
            lang,
            loc,
            defs,
            calls,
            syntax_errors: true,
        };
    };
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&bundle.query, tree.root_node(), source.as_bytes());
    while let Some(m) = matches.next() {
        let mut def: Option<(NodeLabel, TsNode)> = None;
        let mut name_node: Option<TsNode> = None;
        let mut call_node: Option<TsNode> = None;
        for cap in m.captures {
            if let Some(&(_, label)) =
                bundle.def_caps.iter().find(|&&(idx, _)| idx == cap.index)
            {
                def = Some((label, cap.node));
            } else if cap.index == bundle.cap_name {
                name_node = Some(cap.node);
            } else if Some(cap.index) == bundle.cap_call {
                call_node = Some(cap.node);
            }
        }
        if let (Some((label, dnode)), Some(nnode)) = (def, name_node) {
            let name = source[nnode.byte_range()].to_string();
            let label = refine_label(lang, label, dnode);
            let exported = is_exported(lang, dnode, &name);
            defs.push(DefFact {
                label,
                name,
                start_line: dnode.start_position().row as u32 + 1,
                end_line: dnode.end_position().row as u32 + 1,
                exported,
            });
        } else if let Some(cnode) = call_node {
            calls.push(CallFact {
                callee: source[cnode.byte_range()].to_string(),
                line: cnode.start_position().row as u32 + 1,
            });
        }
    }
    defs.sort_by(|a, b| (a.start_line, a.name.as_str()).cmp(&(b.start_line, b.name.as_str())));
    calls.sort_by(|a, b| (a.line, a.callee.as_str()).cmp(&(b.line, b.callee.as_str())));
    FileFacts {
        rel_path: rel_path.to_string(),
        lang,
        loc,
        defs,
        calls,
        syntax_errors: tree.root_node().has_error(),
    }
}

enum FileResult {
    Ok(FileFacts),
    NonUtf8,
    Failed,
}

fn process_one(parser: &mut Parser, file: &ScannedFile) -> FileResult {
    let Ok(bytes) = std::fs::read(&file.abs_path) else {
        return FileResult::Failed;
    };
    let Ok(source) = String::from_utf8(bytes) else {
        return FileResult::NonUtf8;
    };
    FileResult::Ok(extract_facts(parser, file.lang, &file.rel_path, &source))
}

/// Parse paralelo: um `Parser` por thread, `catch_unwind` por arquivo
/// (patologia nunca derruba o analyze — spec §8). Ordem de `files` preservada.
pub fn parse_files(files: &[ScannedFile], threads: Option<usize>) -> ParseOutput {
    let run = || {
        files
            .par_iter()
            .map_init(Parser::new, |parser, file| {
                catch_unwind(AssertUnwindSafe(|| process_one(parser, file)))
                    .unwrap_or(FileResult::Failed)
            })
            .collect::<Vec<FileResult>>()
    };
    let results = match threads {
        Some(n) => rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .build()
            .expect("thread pool")
            .install(run),
        None => run(),
    };
    let mut out = ParseOutput::default();
    for r in results {
        match r {
            FileResult::Ok(f) => {
                if f.syntax_errors {
                    out.files_with_syntax_errors += 1;
                }
                out.facts.push(f);
            }
            FileResult::NonUtf8 => out.skipped_non_utf8 += 1,
            FileResult::Failed => out.files_failed += 1,
        }
    }
    out
}
```

- [ ] **Step 4: Rodar e ver passar**

Run: `cargo test -p cartoengram-ingest`
Expected: `test result: ok. 11 passed`

- [ ] **Step 5: Commit**

```bash
git add crates/ingest
git commit -m "feat(ingest): extração paralela de FileFacts com refinamento de labels e exported"
```

---

### Task 8: Structure + Build (merge determinístico)

**Files:**
- Create: `crates/ingest/src/structure.rs`
- Create: `crates/ingest/src/build.rs`
- Modify: `crates/ingest/src/lib.rs` (adicionar `mod structure; mod build;` + `pub use structure::build_structure; pub use build::{build_graph, BuildCounters};`)

**Interfaces:**
- Consumes: `KnowledgeGraph`, `Node`, `Edge`, `EdgeType`, `NodeLabel`, `FLAG_EXPORTED`, `ScannedFile`, `FileFacts`.
- Produces:
  - `pub fn build_structure(graph: &mut KnowledgeGraph, files: &[ScannedFile])` — Folder raiz `Folder:.` (name `.`), Folders intermediários, Files, arestas CONTAINS (confidence 100, reason `"structure"`). Folder/File: `start=0,end=0`; Folder `lang=""`, File `lang` = nome da Lang.
  - `BuildCounters { unresolved_calls: u32, calls_without_enclosing: u32 }`
  - `pub fn build_graph(graph: &mut KnowledgeGraph, facts: &[FileFacts]) -> BuildCounters` — nós de definição (uid `{Label}:{rel}:{name}@{start}`), DEFINES File→def (100, `"parse"`), CALLS tier-1 (95, `"tier-1"`): caller = def de menor span contendo a linha da chamada; callee = primeira def (ordem de linha) do mesmo arquivo com nome igual.

- [ ] **Step 1: Testes (falhando)**

Final de `crates/ingest/src/build.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::{CallFact, DefFact, FileFacts};
    use crate::scan::ScannedFile;
    use crate::structure::build_structure;
    use crate::Lang;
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
        DefFact { label, name: name.to_string(), start_line: start, end_line: end, exported: true }
    }

    #[test]
    fn structure_creates_folders_files_contains_once() {
        let mut g = KnowledgeGraph::new();
        let files = vec![scanned("src/core/a.rs", Lang::Rust), scanned("src/core/b.rs", Lang::Rust)];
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
            calls: vec![
                CallFact { callee: "helper".to_string(), line: 2 },
                CallFact { callee: "top".to_string(), line: 9 },
                CallFact { callee: "unknown_fn".to_string(), line: 9 },
                CallFact { callee: "orphan".to_string(), line: 7 },
            ],
            syntax_errors: false,
        }];
        let counters = build_graph(&mut g, &facts);
        assert_eq!(g.edges_of_type(EdgeType::Defines).count(), 3);
        let calls: Vec<(String, String)> = g
            .edges_of_type(EdgeType::Calls)
            .map(|e| {
                let s = g.strings();
                (s.get(g.node(e.source).uid).to_string(), s.get(g.node(e.target).uid).to_string())
            })
            .collect();
        assert_eq!(
            calls,
            vec![
                ("Function:a.py:top@1".to_string(), "Function:a.py:helper@4".to_string()),
                ("Method:a.py:greet@8".to_string(), "Function:a.py:top@1".to_string()),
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
            calls: vec![CallFact { callee: "leaf".to_string(), line: 3 }],
            syntax_errors: false,
        }];
        build_graph(&mut g, &facts);
        let e = g.edges_of_type(EdgeType::Calls).next().unwrap();
        assert_eq!(g.strings().get(g.node(e.source).uid), "Function:n.py:inner@2");
    }
}
```

- [ ] **Step 2: Rodar e ver falhar**

Run: `cargo test -p cartoengram-ingest build`
Expected: erro de compilação — módulos inexistentes.

- [ ] **Step 3: Implementar structure**

`crates/ingest/src/structure.rs` completo:

```rust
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
    graph.add_node(Node { uid, name, file, lang, start_line: 0, end_line: 0, label, flags: 0 })
}

fn contains(graph: &mut KnowledgeGraph, parent: NodeId, child: NodeId) {
    let reason = graph.intern("structure");
    graph.add_edge(Edge { source: parent, target: child, reason, ty: EdgeType::Contains, confidence: 100 });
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
```

- [ ] **Step 4: Implementar build**

Topo de `crates/ingest/src/build.rs`:

```rust
use crate::parse::FileFacts;
use cartoengram_graph::{Edge, EdgeType, KnowledgeGraph, Node, NodeId, FLAG_EXPORTED};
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
            let uid = format!("{}:{}:{}@{}", d.label.as_str(), f.rel_path, d.name, d.start_line);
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
        for c in &f.calls {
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
            let Some(&callee_id) = by_name.get(c.callee.as_str()) else {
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
```

- [ ] **Step 5: Rodar e ver passar**

Run: `cargo test -p cartoengram-ingest`
Expected: `test result: ok. 14 passed`

- [ ] **Step 6: Commit**

```bash
git add crates/ingest
git commit -m "feat(ingest): structure (CONTAINS) e build com DEFINES + CALLS tier-1"
```

---

### Task 9: Pipeline `analyze()` + fixture golden

**Files:**
- Create: `crates/ingest/src/pipeline.rs`
- Modify: `crates/ingest/src/lib.rs` (adicionar `mod pipeline;` + `pub use pipeline::{analyze, AnalyzeOptions, AnalyzeReport, PhaseMs};`)
- Create: `crates/ingest/tests/fixture/a.py`
- Create: `crates/ingest/tests/fixture/lib.ts`
- Create: `crates/ingest/tests/fixture/comp.tsx`
- Create: `crates/ingest/tests/fixture/app.js`
- Create: `crates/ingest/tests/fixture/main.rs`
- Create: `crates/ingest/tests/golden.rs`
- Create (via bless): `crates/ingest/tests/golden/nodes.jsonl`, `crates/ingest/tests/golden/edges.jsonl`

**Interfaces:**
- Consumes: `scan`, `parse_files`, `build_structure`, `build_graph`, `write_jsonl`, `MemStats`.
- Produces:
  - `AnalyzeOptions { max_file_size: u64, threads: Option<usize> }` com `Default` (`1_500_000`, `None`)
  - `PhaseMs { scan: u64, structure: u64, parse: u64, build: u64 }` (Serialize)
  - `AnalyzeReport { files_by_lang: Vec<(String, u32)>, loc_total: u64, skipped_too_large: u32, skipped_non_utf8: u32, files_failed: u32, files_with_syntax_errors: u32, unresolved_calls: u32, calls_without_enclosing: u32, nodes_by_label: Vec<(String, u32)>, edges_by_type: Vec<(String, u32)>, phase_ms: PhaseMs, mem: cartoengram_graph::MemStats }` (Serialize)
  - `pub fn analyze(root: &Path, opts: &AnalyzeOptions) -> anyhow::Result<(cartoengram_graph::KnowledgeGraph, AnalyzeReport)>`

- [ ] **Step 1: Criar a fixture**

`crates/ingest/tests/fixture/a.py`:

```python
def top(x):
    return helper(x)

def helper(y):
    return y * 2

class Greeter:
    def greet(self):
        return top(1)

def _private():
    pass
```

`crates/ingest/tests/fixture/lib.ts`:

```typescript
export function greet(name: string): string {
  return decorate(name);
}

function decorate(s: string): string {
  return `**${s}**`;
}

export class Registry {
  register(fn: () => void): void {
    fn();
  }
}

export const shout = (s: string) => decorate(s).toUpperCase();
```

`crates/ingest/tests/fixture/comp.tsx`:

```tsx
export function Button({ label }: { label: string }) {
  return <button>{label}</button>;
}
```

`crates/ingest/tests/fixture/app.js`:

```javascript
class App {
  run() {
    return format("go");
  }
}

function format(s) {
  return s + "!";
}

const boot = () => new App().run();
```

`crates/ingest/tests/fixture/main.rs`:

```rust
pub struct Engine {
    count: u32,
}

impl Engine {
    pub fn tick(&mut self) {
        self.count += 1;
        log(self.count);
    }
}

fn log(n: u32) {
    println!("tick {n}");
}

pub fn main() {
    let mut e = Engine { count: 0 };
    e.tick();
}
```

- [ ] **Step 2: Escrever teste golden (falhando)**

`crates/ingest/tests/golden.rs` completo:

```rust
use cartoengram_graph::write_jsonl;
use cartoengram_ingest::{analyze, AnalyzeOptions};
use std::path::Path;

fn run_fixture() -> (String, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixture");
    let (graph, report) = analyze(&root, &AnalyzeOptions::default()).unwrap();
    // Sanidade do report na fixture.
    assert_eq!(report.files_failed, 0);
    assert_eq!(report.files_with_syntax_errors, 0);
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    write_jsonl(&graph, &mut nodes, &mut edges).unwrap();
    (String::from_utf8(nodes).unwrap(), String::from_utf8(edges).unwrap())
}

#[test]
fn fixture_matches_golden() {
    let (nodes, edges) = run_fixture();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    if std::env::var("UPDATE_GOLDEN").is_ok() {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("nodes.jsonl"), &nodes).unwrap();
        std::fs::write(dir.join("edges.jsonl"), &edges).unwrap();
        return;
    }
    let want_nodes = std::fs::read_to_string(dir.join("nodes.jsonl")).unwrap();
    let want_edges = std::fs::read_to_string(dir.join("edges.jsonl")).unwrap();
    assert_eq!(nodes, want_nodes, "nodes.jsonl divergiu do golden");
    assert_eq!(edges, want_edges, "edges.jsonl divergiu do golden");
}

#[test]
fn deterministic_across_thread_counts() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixture");
    let single = AnalyzeOptions { threads: Some(1), ..Default::default() };
    let (g1, _) = analyze(&root, &AnalyzeOptions::default()).unwrap();
    let (g2, _) = analyze(&root, &single).unwrap();
    let dump = |g: &cartoengram_graph::KnowledgeGraph| {
        let mut n = Vec::new();
        let mut e = Vec::new();
        write_jsonl(g, &mut n, &mut e).unwrap();
        (n, e)
    };
    assert_eq!(dump(&g1), dump(&g2));
}
```

- [ ] **Step 3: Rodar e ver falhar**

Run: `cargo test -p cartoengram-ingest --test golden`
Expected: erro de compilação — `analyze` não existe.

- [ ] **Step 4: Implementar o pipeline**

`crates/ingest/src/pipeline.rs` completo:

```rust
use crate::build::build_graph;
use crate::parse::parse_files;
use crate::scan::scan;
use crate::structure::build_structure;
use cartoengram_graph::{KnowledgeGraph, MemStats};
use hashbrown::HashMap;
use serde::Serialize;
use std::path::Path;
use std::time::Instant;

#[derive(Clone, Debug)]
pub struct AnalyzeOptions {
    pub max_file_size: u64,
    pub threads: Option<usize>,
}

impl Default for AnalyzeOptions {
    fn default() -> Self {
        AnalyzeOptions { max_file_size: 1_500_000, threads: None }
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct PhaseMs {
    pub scan: u64,
    pub structure: u64,
    pub parse: u64,
    pub build: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct AnalyzeReport {
    pub files_by_lang: Vec<(String, u32)>,
    pub loc_total: u64,
    pub skipped_too_large: u32,
    pub skipped_non_utf8: u32,
    pub files_failed: u32,
    pub files_with_syntax_errors: u32,
    pub unresolved_calls: u32,
    pub calls_without_enclosing: u32,
    pub nodes_by_label: Vec<(String, u32)>,
    pub edges_by_type: Vec<(String, u32)>,
    pub phase_ms: PhaseMs,
    pub mem: MemStats,
}

fn sorted_counts(map: HashMap<&'static str, u32>) -> Vec<(String, u32)> {
    let mut v: Vec<(String, u32)> = map.into_iter().map(|(k, n)| (k.to_string(), n)).collect();
    v.sort();
    v
}

/// scan → structure → parse → build (spec §7). Erro só por ambiente (spec §8).
pub fn analyze(root: &Path, opts: &AnalyzeOptions) -> anyhow::Result<(KnowledgeGraph, AnalyzeReport)> {
    let t = Instant::now();
    let scanned = scan(root, opts.max_file_size)?;
    let scan_ms = t.elapsed().as_millis() as u64;

    let t = Instant::now();
    let mut graph = KnowledgeGraph::new();
    build_structure(&mut graph, &scanned.files);
    let structure_ms = t.elapsed().as_millis() as u64;

    let t = Instant::now();
    let parsed = parse_files(&scanned.files, opts.threads);
    let parse_ms = t.elapsed().as_millis() as u64;

    let t = Instant::now();
    let counters = build_graph(&mut graph, &parsed.facts);
    let build_ms = t.elapsed().as_millis() as u64;

    let mut files_by_lang: HashMap<&'static str, u32> = HashMap::new();
    for f in &scanned.files {
        *files_by_lang.entry(f.lang.name()).or_default() += 1;
    }
    let mut nodes_by_label: HashMap<&'static str, u32> = HashMap::new();
    for n in graph.nodes() {
        *nodes_by_label.entry(n.label.as_str()).or_default() += 1;
    }
    let mut edges_by_type: HashMap<&'static str, u32> = HashMap::new();
    for e in graph.edges() {
        *edges_by_type.entry(e.ty.as_str()).or_default() += 1;
    }
    let report = AnalyzeReport {
        files_by_lang: sorted_counts(files_by_lang),
        loc_total: parsed.facts.iter().map(|f| f.loc as u64).sum(),
        skipped_too_large: scanned.skipped_too_large,
        skipped_non_utf8: parsed.skipped_non_utf8,
        files_failed: parsed.files_failed,
        files_with_syntax_errors: parsed.files_with_syntax_errors,
        unresolved_calls: counters.unresolved_calls,
        calls_without_enclosing: counters.calls_without_enclosing,
        nodes_by_label: sorted_counts(nodes_by_label),
        edges_by_type: sorted_counts(edges_by_type),
        phase_ms: PhaseMs { scan: scan_ms, structure: structure_ms, parse: parse_ms, build: build_ms },
        mem: graph.mem_stats(),
    };
    Ok((graph, report))
}
```

- [ ] **Step 5: Bless do golden + inspeção manual**

Run: `UPDATE_GOLDEN=1 cargo test -p cartoengram-ingest --test golden fixture_matches_golden`
Expected: PASS (gera os arquivos golden).

Inspecionar `crates/ingest/tests/golden/` e conferir manualmente contra a spec:
- `nodes.jsonl` contém (entre outros): `Folder:.`; `File:a.py` … `File:main.rs` (5 Files); `Function:a.py:top@1` (`exported:true`); `Function:a.py:_private@11` (`exported:false`); `Method:a.py:greet@8`; `Class:lib.ts:Registry@9` (`exported:true`); `Method:lib.ts:register@10` (`exported:true` — método de classe exportada, spec §6); `Function:lib.ts:shout@15` (`exported:true`); `Function:comp.tsx:Button@1`; `Class:app.js:App@1` (`exported:false`); `Struct:main.rs:Engine@1` (`exported:true`); `Method:main.rs:tick@6`; `Function:main.rs:log@12` (`exported:false`).
- `edges.jsonl` contém as CALLS: `top→helper` e `greet→top` (a.py); `greet→decorate` e `shout→decorate` (lib.ts); `run→format` e `boot→run` (app.js); `tick→log` e `main→tick` (main.rs). Todas com `"confidence":95,"reason":"tier-1"`. `println!`/`new App()` NÃO geram CALLS.

Run: `cargo test -p cartoengram-ingest --test golden`
Expected: `test result: ok. 2 passed`

- [ ] **Step 6: Commit**

```bash
git add crates/ingest
git commit -m "feat(ingest): pipeline analyze() com report e fixture golden das 5 linguagens"
```

---

### Task 10: CLI

**Files:**
- Modify: `Cargo.toml` (raiz — `members = ["crates/graph", "crates/ingest", "crates/cli"]`)
- Create: `crates/cli/Cargo.toml`
- Create: `crates/cli/src/main.rs`
- Create: `crates/cli/tests/analyze.rs`

**Interfaces:**
- Consumes: `analyze`, `AnalyzeOptions`, `AnalyzeReport`, `write_jsonl`.
- Produces: binário `cartoengram` com subcomando `analyze <path> [--out DIR] [--json] [--threads N] [--max-file-size BYTES]`. Exit 0 sucesso / 1 ambiente / 2 uso (clap). `--json` imprime `{"report": <AnalyzeReport>, "peak_rss_bytes": <u64|null>}` em stdout.

- [ ] **Step 1: Manifesto e teste de integração (falhando)**

`crates/cli/Cargo.toml`:

```toml
[package]
name = "cartoengram-cli"
description = "CLI do cartoengram"
version.workspace = true
edition.workspace = true
rust-version.workspace = true

[[bin]]
name = "cartoengram"
path = "src/main.rs"

[dependencies]
cartoengram-graph = { workspace = true }
cartoengram-ingest = { workspace = true }
anyhow = { workspace = true }
clap = { workspace = true }
serde_json = { workspace = true }

[dev-dependencies]
tempfile = { workspace = true }
```

`crates/cli/tests/analyze.rs` completo:

```rust
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_cartoengram"))
}

#[test]
fn analyze_json_reports_counts() {
    let out = bin().arg("analyze").arg(fixture()).arg("--json").output().unwrap();
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let labels: Vec<(String, u64)> = v["report"]["nodes_by_label"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p[0].as_str().unwrap().to_string(), p[1].as_u64().unwrap()))
        .collect();
    assert!(labels.contains(&("File".to_string(), 5)));
    assert!(labels.contains(&("Method".to_string(), 4)));
    let edges: Vec<(String, u64)> = v["report"]["edges_by_type"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p[0].as_str().unwrap().to_string(), p[1].as_u64().unwrap()))
        .collect();
    assert!(edges.contains(&("CALLS".to_string(), 8)));
}

#[test]
fn out_dir_is_deterministic_across_runs_and_threads() {
    let d1 = tempfile::tempdir().unwrap();
    let d2 = tempfile::tempdir().unwrap();
    assert!(bin().arg("analyze").arg(fixture()).arg("--out").arg(d1.path()).status().unwrap().success());
    assert!(bin()
        .arg("analyze").arg(fixture())
        .arg("--out").arg(d2.path())
        .arg("--threads").arg("1")
        .status().unwrap().success());
    for f in ["nodes.jsonl", "edges.jsonl"] {
        let a = std::fs::read(d1.path().join(f)).unwrap();
        let b = std::fs::read(d2.path().join(f)).unwrap();
        assert_eq!(a, b, "{f} divergiu entre execuções/threads");
    }
}

#[test]
fn missing_path_exits_1() {
    let out = bin().arg("analyze").arg("/caminho/inexistente").output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&out.stderr).is_empty());
}

#[test]
fn bad_usage_exits_2() {
    let out = bin().arg("analyze").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
}
```

- [ ] **Step 2: Rodar e ver falhar**

Run: `cargo test -p cartoengram-cli`
Expected: erro de compilação — `main.rs` não existe.

- [ ] **Step 3: Implementar o CLI**

`crates/cli/src/main.rs` completo:

```rust
use anyhow::Context;
use cartoengram_graph::write_jsonl;
use cartoengram_ingest::{analyze, AnalyzeOptions, AnalyzeReport};
use clap::{Parser, Subcommand};
use std::io::Write;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "cartoengram", version, about = "Indexador de código com grafo compacto")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Indexa um repositório e reporta estatísticas.
    Analyze {
        /// Diretório raiz do repositório.
        path: PathBuf,
        /// Grava nodes.jsonl + edges.jsonl neste diretório.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Emite o relatório em JSON (para CI).
        #[arg(long)]
        json: bool,
        /// Número de threads do parse (default: nº de CPUs).
        #[arg(long)]
        threads: Option<usize>,
        /// Tamanho máximo de arquivo em bytes.
        #[arg(long, default_value_t = 1_500_000)]
        max_file_size: u64,
    },
}

/// Pico de RSS via /proc/self/status (Linux); None em outras plataformas.
fn peak_rss_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb * 1024);
        }
    }
    None
}

fn print_text_report(report: &AnalyzeReport, rss: Option<u64>) {
    println!("== cartoengram analyze ==");
    println!("arquivos por linguagem:");
    for (lang, n) in &report.files_by_lang {
        println!("  {lang:<12} {n}");
    }
    println!("loc total: {}", report.loc_total);
    println!(
        "skips: too_large={} non_utf8={} failed={} syntax_errors={}",
        report.skipped_too_large,
        report.skipped_non_utf8,
        report.files_failed,
        report.files_with_syntax_errors
    );
    println!("nós por label:");
    for (label, n) in &report.nodes_by_label {
        println!("  {label:<14} {n}");
    }
    println!("arestas por tipo:");
    for (ty, n) in &report.edges_by_type {
        println!("  {ty:<14} {n}");
    }
    println!(
        "calls: unresolved={} sem_enclosing={}",
        report.unresolved_calls, report.calls_without_enclosing
    );
    let p = &report.phase_ms;
    println!(
        "tempo (ms): scan={} structure={} parse={} build={}",
        p.scan, p.structure, p.parse, p.build
    );
    let m = &report.mem;
    println!(
        "grafo (bytes): nodes={} edges={} interner={} índices={} total={}",
        m.nodes_bytes,
        m.edges_bytes,
        m.interner_bytes,
        m.uid_index_bytes + m.type_index_bytes,
        m.total_bytes
    );
    if let Some(rss) = rss {
        println!("pico RSS: {} MB", rss / (1024 * 1024));
    }
}

fn run() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Analyze { path, out, json, threads, max_file_size } => {
            let opts = AnalyzeOptions { max_file_size, threads };
            let (graph, report) = analyze(&path, &opts)?;
            if let Some(dir) = &out {
                std::fs::create_dir_all(dir)
                    .with_context(|| format!("criando --out {}", dir.display()))?;
                let mut nodes = std::io::BufWriter::new(
                    std::fs::File::create(dir.join("nodes.jsonl")).context("criando nodes.jsonl")?,
                );
                let mut edges = std::io::BufWriter::new(
                    std::fs::File::create(dir.join("edges.jsonl")).context("criando edges.jsonl")?,
                );
                write_jsonl(&graph, &mut nodes, &mut edges).context("escrevendo JSONL")?;
                nodes.flush()?;
                edges.flush()?;
            }
            let rss = peak_rss_bytes();
            if json {
                let payload = serde_json::json!({ "report": report, "peak_rss_bytes": rss });
                println!("{payload}");
            } else {
                print_text_report(&report, rss);
            }
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("erro: {e:#}");
        std::process::exit(1);
    }
}
```

- [ ] **Step 4: Rodar e ver passar**

Run: `cargo test -p cartoengram-cli`
Expected: `test result: ok. 4 passed`

Run: `cargo test` (workspace inteiro)
Expected: todos os testes passam (graph 12, ingest 16, cli 4).

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml crates/cli
git commit -m "feat(cli): comando analyze com report texto/JSON, --out e exit codes da spec"
```

---

### Task 11: Aceitação e stress (spec §9)

**Files:**
- Create: `docs/superpowers/specs/2026-07-06-sp1-aceitacao.md` (resultados medidos)

Sem código novo: este task executa os critérios de aceitação com o binário release e registra os números. Pré-condição: Tasks 1–10 concluídos, working tree limpa.

- [ ] **Step 1: Build release**

Run: `cargo build --release`
Expected: compila sem warnings relevantes; binário em `target/release/cartoengram`.

- [ ] **Step 2: Aceitação no GitNexus (O1/O3 proxy do SP1)**

Run: `time ./target/release/cartoengram analyze ~/apps/community/GitNexus --json | tee /tmp/gitnexus-report.json`
Expected: exit 0; no JSON, `peak_rss_bytes < 524288000` (500 MB) e wall time do `time` **< 10 s**. Registrar números reais no doc de resultados.

- [ ] **Step 3: Determinismo no GitNexus**

Run:
```bash
./target/release/cartoengram analyze ~/apps/community/GitNexus --out /tmp/ce-a
./target/release/cartoengram analyze ~/apps/community/GitNexus --out /tmp/ce-b --threads 2
diff -q /tmp/ce-a/nodes.jsonl /tmp/ce-b/nodes.jsonl && diff -q /tmp/ce-a/edges.jsonl /tmp/ce-b/edges.jsonl
```
Expected: `diff` sem saída (idênticos), exit 0.

- [ ] **Step 4: Stress (zero crashes)**

Run:
```bash
for repo in ~/apps/community/zellij ~/apps/community/d3 ~/apps/community/echarts ~/apps/community/claude-code; do
  echo "== $repo" && ./target/release/cartoengram analyze "$repo" --json | tail -c 300 || echo "FALHOU: $repo"
done
```
Expected: 4× exit 0, nenhum "FALHOU", nenhum panic no stderr. `files_failed` reportado (esperado 0; >0 aceitável apenas com investigação registrada).

- [ ] **Step 5: Registrar resultados e commitar**

Criar `docs/superpowers/specs/2026-07-06-sp1-aceitacao.md` com: máquina (CPU/RAM), versão do commit, tabela de números medidos (wall, RSS, nós, arestas, unresolved, por repo) e veredito por critério da spec §9 (PASS/FAIL). Se algum critério falhar: abrir investigação antes de declarar o SP1 concluído — NÃO ajustar o alvo.

```bash
git add docs/superpowers/specs/2026-07-06-sp1-aceitacao.md
git commit -m "docs(sp1): resultados de aceitação e stress"
```

---

## Self-Review (executado na escrita do plano)

1. **Spec coverage:** §1–§3 → Tasks 1–10 (escopo integral); §4 arquitetura → Tasks 1/5/10; §5 modelo → Tasks 1–4; §6 linguagens/extração → Tasks 5/7; §7 fluxo/CLI → Tasks 8–10; §8 erros → Tasks 6 (root inexistente), 7 (catch_unwind/non-utf8/syntax), 10 (exit codes); §9 testes/aceitação → Tasks 7/9/10/11; §10 deps → Global Constraints + Task 1; §11 riscos → Task 5 (queries validadas em teste), Task 9 (golden), Task 8 (enclosing testado com aninhamento).
2. **Placeholder scan:** sem TBD/TODO; todo step de código mostra o código completo; comandos com saída esperada.
3. **Type consistency:** assinaturas de `Interner`/`KnowledgeGraph`/`FileFacts`/`analyze` idênticas entre os blocos "Interfaces" e o código dos Tasks 1–10; contadores usam os mesmos nomes da spec §8 em todos os pontos (parse → pipeline → report → testes).
