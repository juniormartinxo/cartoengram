//! Hotfix 2026-07-11 — reprodução ponta a ponta do caso `checkStaleness`
//! (aceitação SP4 §achado 1): CALLS através de re-export NOMEADO
//! (`export { x } from './y.js'`), incluindo a extensão `.js` estilo
//! ESM/NodeNext (causa-raiz: resolução de path, Task A) e a variante com
//! alias. Vira teste de regressão permanente.

use cartoengram_graph::{EdgeType, KnowledgeGraph, Node, NodeLabel};
use cartoengram_ingest::{AnalyzeOptions, analyze};
use std::path::Path;

fn find_node<'a>(g: &'a KnowledgeGraph, label: NodeLabel, file: &str, name: &str) -> &'a Node {
    g.nodes()
        .iter()
        .find(|n| {
            n.label == label && g.strings().get(n.file) == file && g.strings().get(n.name) == name
        })
        .unwrap_or_else(|| panic!("nó {label:?} '{name}' não encontrado em {file}"))
}

fn calls_edge(g: &KnowledgeGraph, src: &Node, dst: &Node) -> bool {
    let src_id = g.node_id_by_uid(src.uid).unwrap();
    let dst_id = g.node_id_by_uid(dst.uid).unwrap();
    g.edges_of_type(EdgeType::Calls)
        .any(|e| e.source == src_id && e.target == dst_id)
}

fn write_fixture(dir: &Path) {
    // espelho mínimo do GitNexus real: core/git-staleness.ts + mcp/staleness.ts
    // (barrel nomeado) + mcp/resources.ts (consumidor) — TODOS os specifiers
    // com extensão `.js` (NodeNext), como no repo real.
    std::fs::create_dir_all(dir.join("core")).unwrap();
    std::fs::create_dir_all(dir.join("mcp")).unwrap();
    std::fs::write(
        dir.join("core/staleness.ts"),
        "export function checkStaleness(): number {\n  return 1;\n}\n\nexport function other(): number {\n  return 2;\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("mcp/barrel.ts"),
        "export { checkStaleness } from '../core/staleness.js';\nexport { other as renamedOther } from '../core/staleness.js';\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("mcp/consumer.ts"),
        "import { checkStaleness, renamedOther } from './barrel.js';\n\nexport function useDirect(): number {\n  return checkStaleness();\n}\n\nexport function useAliased(): number {\n  return renamedOther();\n}\n",
    )
    .unwrap();
}

#[test]
fn named_reexport_with_nodenext_extension_resolves_calls() {
    let dir = tempfile::tempdir().unwrap();
    write_fixture(dir.path());

    let (graph, report) = analyze(dir.path(), &AnalyzeOptions::default()).unwrap();
    assert_eq!(report.files_with_syntax_errors, 0);

    let check = find_node(
        &graph,
        NodeLabel::Function,
        "core/staleness.ts",
        "checkStaleness",
    );
    let other = find_node(&graph, NodeLabel::Function, "core/staleness.ts", "other");
    let use_direct = find_node(&graph, NodeLabel::Function, "mcp/consumer.ts", "useDirect");
    let use_aliased = find_node(&graph, NodeLabel::Function, "mcp/consumer.ts", "useAliased");

    // o caso da aceitação SP4: consumidor → barrel nomeado → def real
    assert!(
        calls_edge(&graph, use_direct, check),
        "CALLS useDirect→checkStaleness através do re-export nomeado (o \
         falso-negativo silencioso do impact)"
    );
    // variante com alias no barrel
    assert!(
        calls_edge(&graph, use_aliased, other),
        "CALLS useAliased→other através de `export {{ other as renamedOther }}`"
    );
    // os 3 imports internos (barrel→core ×2 nomes contam 2 + consumer→barrel ×2)
    // devem estar resolvidos — nenhum HandledUnresolved por extensão .js
    assert_eq!(
        report.imports_unresolved, 0,
        "todos os specifiers .js internos resolvem pós-fix NodeNext"
    );
}
