//! Teste de integração da pipeline de resolução completa (SP3 Task 12):
//! junta Tasks 5-11 (imports/heritage/dispatch/receiver_calls/free_calls/
//! lookup/mro_meta) no `analyze()` real, provando que os índices abstratos
//! de cada módulo são corretamente traduzidos para `NodeId`s reais do
//! `KnowledgeGraph` e que o report novo reflete a resolução de verdade.
//!
//! Fixture multi-arquivo Python + TypeScript (+ 1 arquivo Rust, só para o
//! caso realista de METHOD_IMPLEMENTS — ver `resolve::mro_meta`), escrita
//! num `tempdir` (não faz parte de `tests/fixture/`, que é usada pelo teste
//! golden do SP1/tier-1).

use cartoengram_graph::{EdgeType, KnowledgeGraph, Node, NodeId, NodeLabel};
use cartoengram_ingest::{AnalyzeOptions, analyze};
use std::path::Path;

fn write_fixture(dir: &Path) {
    std::fs::write(
        dir.join("animal.py"),
        "class Animal:\n    def speak(self):\n        return \"...\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("dog.py"),
        "from animal import Animal\nfrom external_thing import something\n\n\nclass Dog(Animal):\n    def speak(self):\n        return \"Woof\"\n\n\ndef make_animal():\n    return Animal()\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("calc.py"),
        "class Calc:\n    def add(self, x):\n        return x\n\n    def add(self, x, y):\n        return x + y\n\n    def compute(self):\n        return self.add()\n\n\nclass Greeter:\n    def run(self, param):\n        return param.mystery()\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("handler.py"),
        "def bark():\n    return \"Woof!\"\n\n\nclass Thing:\n    pass\n\n\nclass Handler:\n    def process(self):\n        return Thing.owner.bark()\n\n\nbark()\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("shape.ts"),
        "export interface Shape {\n  area(): number;\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("circle.ts"),
        "import { Shape } from './shape';\n\nexport class Circle implements Shape {\n  radius: number = 1;\n\n  area(): number {\n    return this.radius * this.radius;\n  }\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("greet_trait.rs"),
        "trait Greetable {\n    fn greet(&self) {}\n}\n\nstruct RustCritter;\n\nimpl Greetable for RustCritter {\n    fn greet(&self) {}\n}\n",
    )
    .unwrap();
}

fn find_node<'a>(g: &'a KnowledgeGraph, label: NodeLabel, file: &str, name: &str) -> &'a Node {
    g.nodes()
        .iter()
        .find(|n| {
            n.label == label && g.strings().get(n.file) == file && g.strings().get(n.name) == name
        })
        .unwrap_or_else(|| panic!("nó {label:?} '{name}' não encontrado em {file}"))
}

fn nid(g: &KnowledgeGraph, n: &Node) -> NodeId {
    g.node_id_by_uid(n.uid).unwrap()
}

fn has_edge(
    g: &KnowledgeGraph,
    src: NodeId,
    dst: NodeId,
    ty: EdgeType,
    confidence: u8,
    reason: &str,
) -> bool {
    g.edges_of_type(ty).any(|e| {
        e.source == src
            && e.target == dst
            && e.confidence == confidence
            && g.strings().get(e.reason) == reason
    })
}

#[test]
fn multi_file_python_ts_pipeline_resolves_cross_file_edges_and_counters() {
    let dir = tempfile::tempdir().unwrap();
    write_fixture(dir.path());

    let (graph, report) = analyze(dir.path(), &AnalyzeOptions::default()).unwrap();
    assert_eq!(report.files_failed, 0);
    assert_eq!(report.files_with_syntax_errors, 0);

    let animal_file = find_node(&graph, NodeLabel::File, "animal.py", "animal.py");
    let dog_file = find_node(&graph, NodeLabel::File, "dog.py", "dog.py");
    let shape_file = find_node(&graph, NodeLabel::File, "shape.ts", "shape.ts");
    let circle_file = find_node(&graph, NodeLabel::File, "circle.ts", "circle.ts");

    // --- IMPORTS (confidence 1.0, reason por linguagem) ---
    assert!(
        has_edge(
            &graph,
            nid(&graph, dog_file),
            nid(&graph, animal_file),
            EdgeType::Imports,
            100,
            "python-import",
        ),
        "dog.py deveria IMPORTS animal.py"
    );
    assert!(
        has_edge(
            &graph,
            nid(&graph, circle_file),
            nid(&graph, shape_file),
            EdgeType::Imports,
            100,
            "typescript-import",
        ),
        "circle.ts deveria IMPORTS shape.ts"
    );

    // --- EXTENDS cross-file (confidence 0.85) ---
    let animal_class = find_node(&graph, NodeLabel::Class, "animal.py", "Animal");
    let dog_class = find_node(&graph, NodeLabel::Class, "dog.py", "Dog");
    assert!(
        has_edge(
            &graph,
            nid(&graph, dog_class),
            nid(&graph, animal_class),
            EdgeType::Extends,
            85,
            "scope-resolution: inherits",
        ),
        "Dog deveria EXTENDS Animal (cross-file, via import)"
    );

    // --- IMPLEMENTS cross-file (TS, confidence 0.85) ---
    let shape_iface = find_node(&graph, NodeLabel::Interface, "shape.ts", "Shape");
    let circle_class = find_node(&graph, NodeLabel::Class, "circle.ts", "Circle");
    assert!(
        has_edge(
            &graph,
            nid(&graph, circle_class),
            nid(&graph, shape_iface),
            EdgeType::Implements,
            85,
            "scope-resolution: inherits",
        ),
        "Circle deveria IMPLEMENTS Shape (cross-file, via import)"
    );

    // --- METHOD_OVERRIDES presente (Dog sobrescreve Animal.speak) ---
    // `compute_mro_meta` (Task 11-B) emite METHOD_OVERRIDES com source = a
    // CLASSE (não o método próprio) -> target = o método do ancestral mais
    // próximo sombreado (mesma convenção testada em
    // `resolve::mro_meta::tests::single_ancestor_override_real_emits_edge_confidence_90`,
    // onde `source == d_idx`, o índice da classe `D`, não de `D.speak`).
    let animal_speak = find_node(&graph, NodeLabel::Method, "animal.py", "speak");
    assert!(
        has_edge(
            &graph,
            nid(&graph, dog_class),
            nid(&graph, animal_speak),
            EdgeType::MethodOverrides,
            90,
            "single-ancestor-override",
        ),
        "Dog deveria METHOD_OVERRIDES Animal.speak"
    );

    // --- METHOD_IMPLEMENTS (Rust: método de trait com corpo default) ---
    let trait_greet = graph
        .nodes()
        .iter()
        .filter(|n| {
            n.label == NodeLabel::Function && graph.strings().get(n.file) == "greet_trait.rs"
        })
        .find(|n| graph.strings().get(n.name) == "greet")
        .expect("greet do trait (Function, corpo default)");
    let impl_greet = graph
        .nodes()
        .iter()
        .filter(|n| n.label == NodeLabel::Method && graph.strings().get(n.file) == "greet_trait.rs")
        .find(|n| graph.strings().get(n.name) == "greet")
        .expect("greet do impl (Method, promovido por refine_label)");
    assert!(
        has_edge(
            &graph,
            nid(&graph, impl_greet),
            nid(&graph, trait_greet),
            EdgeType::MethodImplements,
            100,
            "method-implements",
        ),
        "RustCritter::greet deveria METHOD_IMPLEMENTS Greetable::greet"
    );

    // --- CALLS cross-file (confidence 0.85, reason import-resolved) ---
    let make_animal = find_node(&graph, NodeLabel::Function, "dog.py", "make_animal");
    assert!(
        has_edge(
            &graph,
            nid(&graph, make_animal),
            nid(&graph, animal_class),
            EdgeType::Calls,
            85,
            "import-resolved",
        ),
        "make_animal() deveria CALLS Animal (cross-file, free-call via import)"
    );

    // --- ACCESSES (confidence 1.0) ---
    let circle_area = find_node(&graph, NodeLabel::Method, "circle.ts", "area");
    let circle_radius = find_node(&graph, NodeLabel::Property, "circle.ts", "radius");
    assert!(
        has_edge(
            &graph,
            nid(&graph, circle_area),
            nid(&graph, circle_radius),
            EdgeType::Accesses,
            100,
            "read",
        ),
        "Circle.area deveria ACCESSES Circle.radius (this.radius, Read)"
    );

    // --- Contrato I1: aresta que SÓ o resolvedor genérico (lookup, Task 11)
    // acharia — `Thing.owner.bark()` tem receiver de 2 segmentos que nenhum
    // dos 8 casos de receiver_calls (Task 9) resolve (não é namespace nem
    // classe estática com esse nome de membro) e não tem receiver None (não
    // é tocado por free_calls, Task 10) — só o Passo 1 (cadeia léxica pelo
    // NOME "bark") do lookup genérico o alcança. Prova que a aresta NÃO É
    // duplicada por nenhum pass anterior.
    let bark_fn = find_node(&graph, NodeLabel::Function, "handler.py", "bark");
    let handler_process = find_node(&graph, NodeLabel::Method, "handler.py", "process");
    let i1_edges: Vec<_> = graph
        .edges_of_type(EdgeType::Calls)
        .filter(|e| e.source == nid(&graph, handler_process) && e.target == nid(&graph, bark_fn))
        .collect();
    assert_eq!(
        i1_edges.len(),
        1,
        "contrato I1: a aresta do lookup genérico não deve ser duplicada por \
         nenhum pass anterior (nem ausente)"
    );
    assert_eq!(
        graph.strings().get(i1_edges[0].reason),
        "scope-resolution: method"
    );
    assert!(i1_edges[0].confidence > 0);

    // --- Contadores do report ---
    // imports: 3 tentativas de binding (Named: Animal, something, Shape) —
    // 2 resolvem (Animal, Shape), 1 não (external_thing, stdlib/3rd-party
    // fora do índice do repo).
    assert_eq!(report.imports_resolved, 2);
    assert_eq!(report.imports_unresolved, 1);
    // self.add() em Calc.compute(): 2 overloads sem desempate de aridade.
    assert_eq!(report.calls_suppressed_ambiguous, 1);
    // param.mystery(): nenhum candidato em nenhuma das 3 passes (nem
    // lexicamente visível, nem via 1º segmento do receiver) — o único ref
    // verdadeiramente sem resolução na fixture inteira.
    assert_eq!(report.refs_unresolved, 1);
    // `bark()` top-level (fora de qualquer Function/Class) em handler.py —
    // único uso do File-fallback na fixture.
    assert_eq!(report.calls_without_enclosing, 1);
}

/// Achado de revisão (Important #1, pós-Task 12): reproduz a fixture mínima
/// do revisor — uma chamada livre (sem receiver) para um nome que NUNCA
/// existe em lugar nenhum do repo (stdlib/lib externa, o caso mais comum de
/// código real). `resolve_free_calls` (Task 10, contrato I2) marca
/// `handled` INCONDICIONALMENTE após a tentativa, mesmo quando os 3
/// sub-mecanismos falham por completo (`Verdict::NotHandled`) — antes desta
/// correção, `refs_unresolved` (calculado só a partir de
/// `free_out.handled.len()` + `lookup_out.edges.len()`) absorvia esse site
/// em silêncio, contando `refs_unresolved == 0` quando na verdade NENHUM
/// sinal foi produzido em lugar nenhum da pipeline (0 arestas CALLS no
/// grafo inteiro). Prova que `refs_unresolved` agora reflete isso.
#[test]
fn free_call_to_unknown_external_name_is_counted_as_unresolved_not_silently_handled() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("caller.py"),
        "def caller():\n    return totally_unknown_external_call()\n",
    )
    .unwrap();

    let (graph, report) = analyze(dir.path(), &AnalyzeOptions::default()).unwrap();

    assert_eq!(
        graph.edges_of_type(EdgeType::Calls).count(),
        0,
        "nenhuma aresta CALLS deveria existir — o nome chamado não existe em lugar nenhum"
    );
    assert_eq!(
        report.refs_unresolved, 1,
        "a chamada livre para um nome totalmente desconhecido precisa contar como \
         refs_unresolved — não pode ser absorvida silenciosamente pela marcação \
         incondicional de `handled` do contrato I2 (Task 10)"
    );
}

#[test]
fn has_method_and_has_property_are_emitted_by_structure() {
    // Hotfix 2026-07-11 (§1.2 dos pontos abertos pós-SP5): HAS_METHOD /
    // HAS_PROPERTY existiam no DDL/enum mas nenhum emissor no ingest.
    // Emissão por span-containment (menor container no mesmo arquivo);
    // Rust ancora no TIPO do impl via `impl_blocks` (nunca no Impl).
    let dir = tempfile::tempdir().unwrap();
    write_fixture(dir.path());
    // struct Rust com campo (Property) + método via impl inerente
    std::fs::write(
        dir.path().join("engine.rs"),
        "pub struct Engine {\n    count: u32,\n}\n\nimpl Engine {\n    pub fn tick(&mut self) {\n        self.count += 1;\n    }\n}\n",
    )
    .unwrap();

    let (graph, _report) = analyze(dir.path(), &AnalyzeOptions::default()).unwrap();

    // Python: class Calc → métodos (calc.py define Calc com add/compute)
    let calc = find_node(&graph, NodeLabel::Class, "calc.py", "Calc");
    let compute = find_node(&graph, NodeLabel::Method, "calc.py", "compute");
    assert!(
        has_edge(
            &graph,
            nid(&graph, calc),
            nid(&graph, compute),
            EdgeType::HasMethod,
            100,
            "structure",
        ),
        "HAS_METHOD Calc→compute (Python, containment direto)"
    );

    // TS: class Circle → método area
    let circle = find_node(&graph, NodeLabel::Class, "circle.ts", "Circle");
    let area = find_node(&graph, NodeLabel::Method, "circle.ts", "area");
    assert!(
        has_edge(
            &graph,
            nid(&graph, circle),
            nid(&graph, area),
            EdgeType::HasMethod,
            100,
            "structure",
        ),
        "HAS_METHOD Circle→area (TS, containment direto)"
    );

    // Rust: impl inerente → HAS_METHOD ancora no STRUCT (via impl_blocks),
    // e o campo é HAS_PROPERTY por containment direto no struct
    let engine = find_node(&graph, NodeLabel::Struct, "engine.rs", "Engine");
    let tick = find_node(&graph, NodeLabel::Method, "engine.rs", "tick");
    let count = find_node(&graph, NodeLabel::Property, "engine.rs", "count");
    assert!(
        has_edge(
            &graph,
            nid(&graph, engine),
            nid(&graph, tick),
            EdgeType::HasMethod,
            100,
            "structure",
        ),
        "HAS_METHOD Engine→tick (Rust, via impl_blocks — nunca no Impl)"
    );
    assert!(
        has_edge(
            &graph,
            nid(&graph, engine),
            nid(&graph, count),
            EdgeType::HasProperty,
            100,
            "structure",
        ),
        "HAS_PROPERTY Engine→count (Rust, containment direto no struct)"
    );

    // Rust: impl de TRAIT for tipo — método ancora no TIPO concreto
    let critter = find_node(&graph, NodeLabel::Struct, "greet_trait.rs", "RustCritter");
    let greet_impl = graph
        .nodes()
        .iter()
        .find(|n| {
            n.label == NodeLabel::Method
                && graph.strings().get(n.file) == "greet_trait.rs"
                && graph.strings().get(n.name) == "greet"
                && n.start_line > 3 // o do impl, não o default do trait
        })
        .expect("Method greet do impl");
    assert!(
        has_edge(
            &graph,
            nid(&graph, critter),
            graph.node_id_by_uid(greet_impl.uid).unwrap(),
            EdgeType::HasMethod,
            100,
            "structure",
        ),
        "HAS_METHOD RustCritter→greet (impl Trait for Type ancora no Type)"
    );

    // funções top-level NUNCA ganham HAS_METHOD
    let make_animal = find_node(&graph, NodeLabel::Function, "dog.py", "make_animal");
    let make_id = nid(&graph, make_animal);
    assert!(
        !graph
            .edges_of_type(EdgeType::HasMethod)
            .any(|e| e.target == make_id),
        "função top-level não é método de ninguém"
    );
}
