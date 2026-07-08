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
        AnalyzeOptions {
            max_file_size: 1_500_000,
            threads: None,
        }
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
    pub skipped_minified: u32,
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
pub fn analyze(
    root: &Path,
    opts: &AnalyzeOptions,
) -> anyhow::Result<(KnowledgeGraph, AnalyzeReport)> {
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
        skipped_minified: parsed.skipped_minified,
        files_failed: parsed.files_failed,
        files_with_syntax_errors: parsed.files_with_syntax_errors,
        unresolved_calls: counters.unresolved_calls,
        calls_without_enclosing: counters.calls_without_enclosing,
        nodes_by_label: sorted_counts(nodes_by_label),
        edges_by_type: sorted_counts(edges_by_type),
        phase_ms: PhaseMs {
            scan: scan_ms,
            structure: structure_ms,
            parse: parse_ms,
            build: build_ms,
        },
        mem: graph.mem_stats(),
    };
    Ok((graph, report))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minified_file_counted_and_excluded_from_symbols_but_file_node_kept() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("normal.py"), "def top():\n    return 1\n").unwrap();
        std::fs::write(dir.path().join("bundle.js"), "x".repeat(6_000)).unwrap();

        let (graph, report) = analyze(dir.path(), &AnalyzeOptions::default()).unwrap();

        assert_eq!(report.skipped_minified, 1);
        // File node do bundle.js existe (via scan/structure, independente do parse).
        assert!(
            graph
                .nodes()
                .iter()
                .any(|n| n.label == cartoengram_graph::NodeLabel::File
                    && graph.strings().get(n.file) == "bundle.js")
        );
        // Nenhum Function/Method veio do bundle.js — só símbolos de normal.py
        let fn_count = graph
            .nodes()
            .iter()
            .filter(|n| n.label == cartoengram_graph::NodeLabel::Function)
            .count();
        assert_eq!(
            fn_count, 1,
            "só 'top' de normal.py; bundle.js não deve gerar símbolos"
        );
    }
}
