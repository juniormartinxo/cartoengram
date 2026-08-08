use crate::build::build_graph;
use crate::imports::finalize::finalize_imports;
use crate::imports::paths::{FileSetIndex, PathResolution, resolve_import_path};
use crate::imports::tsconfig::TsconfigIndex;
use crate::languages::Lang;
use crate::parse::{
    DecoratorCapture, FetchCapture, FileFacts, ImportFact, ImportKind, parse_files,
};
use crate::resolve::dispatch::DispatchIndex;
use crate::resolve::free_calls::resolve_free_calls;
use crate::resolve::heritage::resolve_heritage;
use crate::resolve::lookup::resolve_lookup_fallback;
use crate::resolve::mro_meta::compute_mro_meta;
use crate::resolve::receiver_calls::{CallerId, resolve_receiver_calls};
use crate::scan::scan;
use crate::structure::build_structure;
use cartoengram_graph::{Edge, EdgeType, Interner, KnowledgeGraph, MemStats, NodeId};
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

/// Um arquivo com captures de superfície (side-channel SP7 T2).
#[derive(Clone, Debug)]
pub struct FileSurface {
    pub rel_path: String,
    pub lang: Lang,
    pub decorators: Vec<DecoratorCapture>,
    pub fetch_calls: Vec<FetchCapture>,
}

/// Artefatos do parse p/ a detecção de superfície (SP7): captures cruas por
/// arquivo (só arquivos que TÊM captures) + todos os rel_paths escaneados
/// (o oráculo usa `allPaths` p/ filesystem routes e heurística de tools;
/// aqui são só os das 5 linguagens suportadas — .php/.html ficaram fora do
/// escopo, decisão 1 do SP7). Compacto de propósito: os `FileFacts`
/// inteiros (defs/refs/scopes) NÃO viajam junto (RSS).
#[derive(Clone, Debug, Default)]
pub struct SurfaceArtifacts {
    pub files: Vec<FileSurface>,
    pub all_paths: Vec<String>,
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
    /// Tentativas de binding de import (Named/Alias/Reexport: 1 por nome;
    /// Namespace/Wildcard: 1 por `ImportFact`; Dynamic*/SideEffect: nunca
    /// contam — ver docstring de `ImportGraphOutput::unresolved_imports`)
    /// que RESOLVERAM (viraram entrada em `module_bindings`) — `total
    /// attempts - imports_unresolved`.
    pub imports_resolved: u32,
    /// Mesmas tentativas acima que NUNCA viraram binding — passthrough
    /// direto de `ImportGraphOutput::unresolved_imports`.
    pub imports_unresolved: u32,
    /// Soma de `ReceiverCallsOutput::ambiguous_count` +
    /// `FreeCallsOutput::ambiguous_count` — sites suprimidos por empate sem
    /// desempate de aridade. `LookupOutput` (resolvedor genérico, Task 11)
    /// NUNCA suprime por ambiguidade (sempre produz um vencedor
    /// determinístico quando há >=1 candidato — ver docstring de
    /// `resolve::lookup`), então não contribui aqui.
    pub calls_suppressed_ambiguous: u32,
    /// Sites `RefSite` (Call/Read/Write) para os quais NENHUM sinal foi
    /// produzido em NENHUMA das 3 passes de CALLS/ACCESSES (Receiver/
    /// FreeCalls/Lookup) — nem aresta, nem ambiguidade detectada.
    ///
    /// **Correção pós-revisão (achado Important #1)**: a primeira versão
    /// calculava isto como `total_refs - handled_final.len() -
    /// lookup_edges.len()`, assumindo (ERRADO) que TODO site em
    /// `handled_final` (a união de Receiver+FreeCalls,
    /// `FreeCallsOutput::handled`) representava sinal genuíno (resolvido
    /// ou ambíguo). Isso subcontava sistematicamente: `resolve_free_calls`
    /// (Task 10, contrato I2) marca `handled` INCONDICIONALMENTE após
    /// tentativa, mesmo quando os 3 sub-mecanismos falham por completo
    /// (`Verdict::NotHandled` — zero candidatos, não uma ambiguidade) —
    /// um site assim era absorvido em silêncio, contando como "resolvido"
    /// quando na verdade nenhuma aresta existe em lugar nenhum do grafo
    /// pra ele (confirmado empiricamente: `def caller(): return
    /// totally_unknown_external_call()` produzia `refs_unresolved == 0`
    /// com 0 arestas CALLS no grafo inteiro).
    ///
    /// Fórmula corrigida: `free_out.not_handled_count +
    /// (total_refs - handled_final.len() - lookup_edges.len())`. O
    /// primeiro termo cobre os sites `Call` sem receiver cujos 3
    /// sub-mecanismos de `resolve_free_calls` falharam (ver
    /// `FreeCallsOutput::not_handled_count`, adicionado nesta correção); o
    /// segundo termo continua cobrindo sites COM receiver que nenhum dos 8
    /// casos de `resolve_receiver_calls` resolveu/marcou ambíguo (por isso
    /// nunca entraram em `handled_final`) E que o resolvedor genérico
    /// (Task 11) também não conseguiu resolver (zero candidatos nos Passos
    /// 1/2). `receiver_calls::resolve_receiver_calls` NUNCA marca `handled`
    /// sem sinal genuíno (só em `Verdict::Resolved`/`Ambiguous` — ver
    /// docstring daquele módulo), então o segundo termo não sofre do mesmo
    /// problema.
    pub refs_unresolved: u32,
    /// Usos do fallback `CallerId::File(_)` (nenhum Function/Method/
    /// Constructor/Class/Interface/Struct/Enum ancestral) nas arestas
    /// emitidas por Receiver/FreeCalls/Lookup — substitui a semântica do
    /// SP1 (que contava refs sem NENHUM def contendo a linha).
    pub calls_without_enclosing: u32,
    /// Imports que resolveram pela estratégia de alias de `tsconfig`
    /// (`paths`/`baseUrl`) — subconjunto de `imports_resolved`.
    pub imports_via_alias: u32,
    /// `RefSite::Call` originadas de tags JSX (`<Componente />`).
    pub jsx_call_sites: u32,
    /// Configs `tsconfig.json`/`jsconfig.json` lidos com sucesso.
    pub tsconfig_loaded: u32,
    /// Configs presentes mas ilegíveis (JSONC, JSON inválido). Seus aliases
    /// não existem — comportamento de hoje —, mas o número fica visível.
    pub tsconfig_failed: u32,
    /// Elos de `extends` (em qualquer profundidade da cadeia) que apontaram
    /// para um arquivo inexistente/ilegível — passthrough de
    /// `TsconfigLoadStats::extends_unresolved` (Task 3). Mesma justificativa
    /// dos dois campos acima: o config de topo carrega normalmente (conta em
    /// `tsconfig_loaded`) e o elo quebrado é ignorado em silêncio hoje; este
    /// contador só torna esse silêncio visível, sem mudar o comportamento.
    pub tsconfig_extends_unresolved: u32,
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

/// Reconstrói o `source` que `resolve_import_path` (Task 5) espera — ver
/// docstring de `imports/paths.rs`: para Rust, `ImportFact::source` EXCLUI o
/// último segmento do path (`use a::b::C;` produz `source: "a::b"`, `names:
/// [{name: "C"}]`) — precisa virar `"a::b::C"` antes de resolver. Para as
/// demais linguagens, `ImportFact::source` já é o caminho completo, sem
/// alteração. `names` vazio em Rust só acontece em `ImportKind::Wildcard`
/// (`use a::*;`), onde `source` já é completo por si só.
fn import_source_for_path_resolution(lang: Lang, fact: &ImportFact) -> String {
    if lang != Lang::Rust {
        return fact.source.clone();
    }
    match fact.names.first() {
        Some(n) => format!("{}::{}", fact.source, n.name),
        None => fact.source.clone(),
    }
}

/// Total de tentativas de binding de import em `facts` — mesma granularidade
/// de `ImportGraphOutput::unresolved_imports` (ver docstring lá): Named/
/// Alias/Reexport contam 1 por `ImportedName`; Namespace/Wildcard contam 1
/// por `ImportFact` (não têm essa granularidade); Dynamic*/SideEffect nunca
/// tentam materializar um binding, então nunca contam.
fn total_import_binding_attempts(facts: &[FileFacts]) -> u32 {
    facts
        .iter()
        .flat_map(|f| f.imports.iter())
        .map(|imp| match imp.kind {
            ImportKind::Named | ImportKind::Alias | ImportKind::Reexport => imp.names.len() as u32,
            ImportKind::Namespace | ImportKind::Wildcard => 1,
            ImportKind::DynamicResolved
            | ImportKind::SideEffect
            | ImportKind::DynamicUnresolved => 0,
        })
        .sum()
}

/// Os dois mapas de tradução índice-abstrato → `NodeId` real, já criados por
/// `build_graph` (`def_node_ids`, índice GLOBAL de def) e por este próprio
/// módulo (`file_node_ids`, índice de arquivo) — agrupados num struct só
/// para manter `add_caller_edge` dentro do limite de aridade do clippy
/// (`too_many_arguments`), não uma mudança de comportamento.
struct NodeIdMaps<'a> {
    def_node_ids: &'a [NodeId],
    file_node_ids: &'a [Option<NodeId>],
}

/// Traduz um `CallerId` (índice GLOBAL de def, ou índice de arquivo no
/// fallback) para o `NodeId` real já criado por `build_graph`/`build_structure`.
fn caller_node_id(caller: CallerId, maps: &NodeIdMaps) -> Option<NodeId> {
    match caller {
        CallerId::Def(g) => maps.def_node_ids.get(g as usize).copied(),
        CallerId::File(f) => maps.file_node_ids.get(f).copied().flatten(),
    }
}

/// Adiciona ao grafo uma aresta cujo source/target são índices GLOBAIS de
/// def (heritage EXTENDS/IMPLEMENTS, mro_meta METHOD_OVERRIDES/
/// METHOD_IMPLEMENTS) — `None` silencioso se algum dos dois índices estiver
/// fora do `def_node_ids` conhecido (defensivo; não deveria ocorrer, já que
/// as fases de resolução operam sobre os MESMOS `facts` que `build_graph`).
fn add_def_edge(
    graph: &mut KnowledgeGraph,
    def_node_ids: &[NodeId],
    source_global: u32,
    target_global: u32,
    ty: EdgeType,
    confidence: u8,
    reason: &str,
) {
    let Some(&src) = def_node_ids.get(source_global as usize) else {
        return;
    };
    let Some(&dst) = def_node_ids.get(target_global as usize) else {
        return;
    };
    let reason = graph.intern(reason);
    graph.add_edge(Edge {
        source: src,
        target: dst,
        reason,
        ty,
        confidence,
    });
}

/// Adiciona ao grafo uma aresta cujo source é um `CallerId` (receiver_calls/
/// free_calls/lookup: CALLS/ACCESSES) e o target é um índice GLOBAL de def.
fn add_caller_edge(
    graph: &mut KnowledgeGraph,
    maps: &NodeIdMaps,
    source: CallerId,
    target_global: u32,
    ty: EdgeType,
    confidence: u8,
    reason: &str,
) {
    let Some(src) = caller_node_id(source, maps) else {
        return;
    };
    let Some(&dst) = maps.def_node_ids.get(target_global as usize) else {
        return;
    };
    let reason = graph.intern(reason);
    graph.add_edge(Edge {
        source: src,
        target: dst,
        reason,
        ty,
        confidence,
    });
}

/// scan → structure → parse → resolução (imports/heritage/dispatch/calls) →
/// build (SP3 Task 12, contrato I1). Erro só por ambiente (spec §8).
///
/// Ordem de EXECUÇÃO (load-bearing, não reordenar): todas as fases de
/// resolução (Tasks 5-11) rodam PRIMEIRO, sobre `facts: &[FileFacts]` puro —
/// nenhuma delas toca o grafo, todas operam com índices abstratos (global de
/// def / de arquivo). Só DEPOIS `build_graph` cria os nós DEFINES e devolve
/// o mapa `global_def_index -> NodeId`; as arestas resolvidas (que só
/// existem como índices abstratos até aqui) são então traduzidas e
/// adicionadas ao grafo. `build_graph` PRECISA rodar depois da resolução
/// (que não precisa do grafo) mas antes da tradução (que precisa dos
/// `NodeId`s que só `build_graph` cria).
pub fn analyze(
    root: &Path,
    opts: &AnalyzeOptions,
) -> anyhow::Result<(KnowledgeGraph, AnalyzeReport)> {
    let (graph, report, _surface) = analyze_full(root, opts)?;
    Ok((graph, report))
}

/// `analyze` + os artefatos de superfície do SP7 (`SurfaceArtifacts`) —
/// entrada de `surface::detect_surface` (T5). Aditivo: chamadores que não
/// precisam da superfície continuam em `analyze`.
pub fn analyze_full(
    root: &Path,
    opts: &AnalyzeOptions,
) -> anyhow::Result<(KnowledgeGraph, AnalyzeReport, SurfaceArtifacts)> {
    let t = Instant::now();
    let scanned = scan(root, opts.max_file_size)?;
    let scan_ms = t.elapsed().as_millis() as u64;

    let (tsconfigs, tsconfig_stats) =
        TsconfigIndex::load(&scanned.config_files, &root.canonicalize()?);

    let t = Instant::now();
    let mut graph = KnowledgeGraph::new();
    build_structure(&mut graph, &scanned.files);
    let structure_ms = t.elapsed().as_millis() as u64;

    let t = Instant::now();
    let mut parsed = parse_files(&scanned.files, opts.threads);
    let parse_ms = t.elapsed().as_millis() as u64;

    // Side-channel SP7: drena as captures de superfície ANTES das fases de
    // resolução — os FileFacts seguem adiante sem elas (mem::take), e o
    // restante do pipeline permanece intocado.
    let mut surface = SurfaceArtifacts {
        files: Vec::new(),
        all_paths: scanned.files.iter().map(|f| f.rel_path.clone()).collect(),
    };
    for f in &mut parsed.facts {
        if f.decorators.is_empty() && f.fetch_calls.is_empty() {
            continue;
        }
        surface.files.push(FileSurface {
            rel_path: f.rel_path.clone(),
            lang: f.lang,
            decorators: std::mem::take(&mut f.decorators),
            fetch_calls: std::mem::take(&mut f.fetch_calls),
        });
    }

    let t = Instant::now();
    let facts = &parsed.facts;

    // ---- fases de resolução (Tasks 5-11): índices abstratos, sem grafo ----
    let mut interner = Interner::new();

    // Task 5: path-resolution de imports.
    let rel_paths: Vec<String> = facts.iter().map(|f| f.rel_path.clone()).collect();
    let file_set_index = FileSetIndex::new(rel_paths);
    let mut imports_via_alias: u32 = 0;
    let resolutions: Vec<Vec<PathResolution>> = facts
        .iter()
        .map(|f| {
            f.imports
                .iter()
                .map(|imp| {
                    let source = import_source_for_path_resolution(f.lang, imp);
                    let r = resolve_import_path(
                        f.lang,
                        &f.rel_path,
                        &source,
                        &file_set_index,
                        &tsconfigs,
                    );
                    if matches!(r, PathResolution::Resolved(_))
                        && matches!(f.lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript)
                        && !source.starts_with('.')
                        && !source.starts_with('/')
                    {
                        imports_via_alias += 1;
                    }
                    r
                })
                .collect()
        })
        .collect();

    // Task 6: materialização de bindings de import + arestas IMPORTS.
    let import_graph = finalize_imports(facts, &resolutions, &mut interner);

    // Task 7: heranças (EXTENDS/IMPLEMENTS).
    let heritage = resolve_heritage(facts, &import_graph.module_bindings, &mut interner);

    // Task 8: índice de dispatch (MRO + lookup de membro).
    let dispatch_index = DispatchIndex::build(facts, &heritage, &mut interner);

    // Task 9: CALLS/ACCESSES receiver-bound (8 casos + fan-out de interface).
    let receiver_out = resolve_receiver_calls(
        facts,
        &import_graph.module_bindings,
        &import_graph.namespace_targets,
        &heritage,
        &dispatch_index,
        &mut interner,
    );

    // Task 10: CALLS free-call (sem receiver), usa `handled` da Task 9.
    let free_out = resolve_free_calls(
        facts,
        &import_graph.module_bindings,
        &dispatch_index,
        &receiver_out.handled,
        &mut interner,
    );

    // Task 11-A: resolvedor genérico de fallback (evidence-weighted), usa
    // `handled` união de Tasks 9+10.
    let lookup_out = resolve_lookup_fallback(
        facts,
        &import_graph.module_bindings,
        &dispatch_index,
        &free_out.handled,
        &mut interner,
    );

    // Task 11-B: metadados de MRO (METHOD_OVERRIDES/METHOD_IMPLEMENTS) —
    // independente de `handled`/CALLS, só precisa de `heritage.parents`.
    let mro_meta_out = compute_mro_meta(facts, &heritage);

    // ---- build_graph: cria nós DEFINES + devolve o mapa NodeId ----
    let def_node_ids = build_graph(&mut graph, facts);
    let file_node_ids: Vec<Option<NodeId>> = facts
        .iter()
        .map(|f| {
            let uid = graph.intern(&format!("File:{}", f.rel_path));
            graph.node_id_by_uid(uid)
        })
        .collect();
    let maps = NodeIdMaps {
        def_node_ids: &def_node_ids,
        file_node_ids: &file_node_ids,
    };

    // ---- traduz índices abstratos -> NodeId reais, adiciona as arestas ----
    for e in &heritage.edges {
        add_def_edge(
            &mut graph,
            &def_node_ids,
            e.source,
            e.target,
            e.ty,
            e.confidence,
            e.reason,
        );
    }
    for e in &receiver_out.edges {
        add_caller_edge(
            &mut graph,
            &maps,
            e.source,
            e.target,
            e.ty,
            e.confidence,
            e.reason,
        );
    }
    for e in &free_out.edges {
        add_caller_edge(
            &mut graph,
            &maps,
            e.source,
            e.target,
            e.ty,
            e.confidence,
            e.reason,
        );
    }
    for e in &lookup_out.edges {
        add_caller_edge(
            &mut graph,
            &maps,
            e.source,
            e.target,
            e.ty,
            e.confidence,
            e.reason,
        );
    }
    for e in &mro_meta_out.edges {
        add_def_edge(
            &mut graph,
            &def_node_ids,
            e.source,
            e.target,
            e.ty,
            e.confidence,
            e.reason,
        );
    }
    // IMPORTS: pares (from_file, to_file) já dedupados por `finalize_imports`
    // — confidence 1.0, reason por linguagem do arquivo IMPORTADOR.
    for &(from, to) in &import_graph.import_edges {
        let (Some(&Some(src)), Some(&Some(dst))) = (file_node_ids.get(from), file_node_ids.get(to))
        else {
            continue;
        };
        let reason_text = format!("{}-import", facts[from].lang.name());
        let reason = graph.intern(&reason_text);
        graph.add_edge(Edge {
            source: src,
            target: dst,
            reason,
            ty: EdgeType::Imports,
            confidence: 100,
        });
    }
    let build_ms = t.elapsed().as_millis() as u64;

    // ---- contadores do report ----
    let total_import_attempts = total_import_binding_attempts(facts);
    let imports_unresolved = import_graph.unresolved_imports;
    let imports_resolved = total_import_attempts.saturating_sub(imports_unresolved);
    let calls_suppressed_ambiguous = receiver_out.ambiguous_count + free_out.ambiguous_count;
    let total_ref_sites: u32 = facts.iter().map(|f| f.refs.len() as u32).sum();
    // Achado de revisão Important #1: `free_out.handled` sozinho NÃO
    // implica sinal genuíno — `resolve_free_calls` marca `handled`
    // incondicionalmente mesmo em `Verdict::NotHandled` (contrato I2).
    // `free_out.not_handled_count` conta exatamente esses sites (ver
    // docstring do campo `refs_unresolved` acima e de
    // `FreeCallsOutput::not_handled_count`) — somado de volta aqui.
    let refs_unresolved = free_out.not_handled_count
        + total_ref_sites
            .saturating_sub(free_out.handled.len() as u32)
            .saturating_sub(lookup_out.edges.len() as u32);
    let calls_without_enclosing = receiver_out
        .edges
        .iter()
        .filter(|e| matches!(e.source, CallerId::File(_)))
        .count() as u32
        + free_out
            .edges
            .iter()
            .filter(|e| matches!(e.source, CallerId::File(_)))
            .count() as u32
        + lookup_out
            .edges
            .iter()
            .filter(|e| matches!(e.source, CallerId::File(_)))
            .count() as u32;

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
        imports_resolved,
        imports_unresolved,
        calls_suppressed_ambiguous,
        refs_unresolved,
        calls_without_enclosing,
        imports_via_alias,
        jsx_call_sites: parsed.jsx_call_sites,
        tsconfig_loaded: tsconfig_stats.loaded,
        tsconfig_failed: tsconfig_stats.failed,
        tsconfig_extends_unresolved: tsconfig_stats.extends_unresolved,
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
    Ok((graph, report, surface))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::ImportedName;

    fn named(name: &str) -> ImportedName {
        ImportedName {
            name: name.to_string(),
            alias: None,
        }
    }

    fn import(kind: ImportKind, source: &str, names: Vec<ImportedName>) -> ImportFact {
        ImportFact {
            kind,
            source: source.to_string(),
            names,
            line: 1,
        }
    }

    #[test]
    fn rust_source_reconstruction_appends_first_name_when_present() {
        // `use a::b::C;` -> ImportFact { source: "a::b", names: [C] } -- o
        // path completo pra `resolve_import_path` é "a::b::C", não "a::b"
        // (que resolveria um segmento curto demais — ver docstring de
        // `imports/paths.rs`).
        let fact = import(ImportKind::Named, "a::b", vec![named("C")]);
        assert_eq!(
            import_source_for_path_resolution(Lang::Rust, &fact),
            "a::b::C"
        );
    }

    #[test]
    fn rust_source_reconstruction_uses_source_verbatim_for_wildcard() {
        // `use a::*;` -> ImportFact { source: "a", names: [] } (Wildcard é a
        // ÚNICA variante Rust com `names` vazio) -- `source` já é o path
        // completo, sem reconstrução.
        let fact = import(ImportKind::Wildcard, "a", vec![]);
        assert_eq!(import_source_for_path_resolution(Lang::Rust, &fact), "a");
    }

    #[test]
    fn non_rust_source_reconstruction_is_passthrough() {
        let fact = import(ImportKind::Named, "./util", vec![named("helper")]);
        assert_eq!(
            import_source_for_path_resolution(Lang::TypeScript, &fact),
            "./util"
        );
    }

    #[test]
    fn total_import_binding_attempts_counts_by_granularity() {
        let f = FileFacts {
            rel_path: "a.ts".to_string(),
            lang: Lang::TypeScript,
            loc: 1,
            defs: Vec::new(),
            refs: Vec::new(),
            imports: vec![
                // Named: 2 nomes -> 2 tentativas.
                import(ImportKind::Named, "./b", vec![named("x"), named("y")]),
                // Namespace: 1 tentativa, independente de `names.len()`.
                import(ImportKind::Namespace, "./c", vec![named("./c")]),
                // Wildcard: 1 tentativa (names vazio, mas ainda conta 1).
                import(ImportKind::Wildcard, "./d", vec![]),
                // Dynamic*/SideEffect: nunca contam.
                import(ImportKind::DynamicResolved, "./e", vec![]),
                import(ImportKind::SideEffect, "./f", vec![]),
                import(ImportKind::DynamicUnresolved, "expr", vec![]),
            ],
            scopes: Vec::new(),
            impl_blocks: Vec::new(),
            decorators: Vec::new(),
            fetch_calls: Vec::new(),
            syntax_errors: false,
            jsx_call_sites: 0,
        };
        assert_eq!(total_import_binding_attempts(&[f]), 4);
    }

    #[test]
    fn analyze_full_exposes_surface_artifacts() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("api.ts"),
            "@Controller('api')\nclass C {\n  @Get('users')\n  findAll() { return fetch('/api/users'); }\n}\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("tools.py"),
            "@mcp.tool()\ndef do_thing():\n    pass\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("lib.rs"), "fn plain() {}\n").unwrap();

        let (_graph, _report, surface) =
            analyze_full(dir.path(), &AnalyzeOptions::default()).unwrap();

        // all_paths cobre TODOS os arquivos escaneados (o oráculo usa
        // allPaths p/ filesystem routes + heurística de tools).
        let mut paths = surface.all_paths.clone();
        paths.sort();
        assert_eq!(paths, vec!["api.ts", "lib.rs", "tools.py"]);

        // Só arquivos COM captures entram em `files`.
        let mut files: Vec<&str> = surface.files.iter().map(|f| f.rel_path.as_str()).collect();
        files.sort();
        assert_eq!(files, vec!["api.ts", "tools.py"]);

        let ts = surface
            .files
            .iter()
            .find(|f| f.rel_path == "api.ts")
            .unwrap();
        let dec_names: Vec<&str> = ts.decorators.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(dec_names, vec!["Controller", "Get"]);
        assert_eq!(ts.fetch_calls.len(), 1);
        assert_eq!(ts.fetch_calls[0].url, "/api/users");

        let py = surface
            .files
            .iter()
            .find(|f| f.rel_path == "tools.py")
            .unwrap();
        assert_eq!(py.decorators.len(), 1);
        assert_eq!(py.decorators[0].name, "tool");
        assert_eq!(py.decorators[0].receiver.as_deref(), Some("mcp"));
    }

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

    #[test]
    fn report_conta_alias_e_jsx() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::create_dir_all(p.join("src/components")).unwrap();
        std::fs::write(
            p.join("tsconfig.json"),
            r#"{"compilerOptions":{"baseUrl":"src","paths":{"@c/*":["components/*"]}}}"#,
        )
        .unwrap();
        std::fs::write(
            p.join("src/components/Botao.tsx"),
            "export function Botao() { return null; }\n",
        )
        .unwrap();
        std::fs::write(
            p.join("src/app.tsx"),
            "import { Botao } from '@c/Botao';\nexport function App() { return <Botao />; }\n",
        )
        .unwrap();
        let (_g, r) = analyze(p, &AnalyzeOptions::default()).unwrap();
        assert_eq!(r.tsconfig_loaded, 1, "tsconfig nao foi lido");
        assert_eq!(r.tsconfig_failed, 0);
        assert!(
            r.imports_via_alias >= 1,
            "alias nao contou: {}",
            r.imports_via_alias
        );
        assert!(
            r.jsx_call_sites >= 1,
            "jsx nao contou: {}",
            r.jsx_call_sites
        );
        // A aresta E' o objetivo do ciclo: App --CALLS--> Botao.
        assert!(calls_de(&r) >= 1, "nenhuma CALLS emitida a partir do JSX");
    }

    /// Contagem de CALLS a partir do report — `edges_by_type` já é montado em
    /// `analyze_full` percorrendo `graph.edges()` e agrupando por `e.ty`.
    fn calls_de(r: &AnalyzeReport) -> u32 {
        r.edges_by_type
            .iter()
            .find(|(t, _)| t == "CALLS")
            .map(|(_, n)| *n)
            .unwrap_or(0)
    }

    /// Fixture 1 da spec §5.1: JSX com import RELATIVO, sem nenhum tsconfig.
    /// Prova a captura isolada — se este falhar mas o de alias passar, o
    /// problema esta na captura; se for o contrario, esta na resolucao.
    #[test]
    fn jsx_com_import_relativo_emite_calls_sem_tsconfig() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::create_dir_all(p.join("src")).unwrap();
        std::fs::write(
            p.join("src/Botao.tsx"),
            "export function Botao() { return null; }\n",
        )
        .unwrap();
        std::fs::write(
            p.join("src/app.tsx"),
            "import { Botao } from './Botao';\nexport function App() { return <Botao />; }\n",
        )
        .unwrap();
        let (_g, r) = analyze(p, &AnalyzeOptions::default()).unwrap();
        assert_eq!(r.tsconfig_loaded, 0, "nao ha tsconfig nesta fixture");
        assert_eq!(r.imports_via_alias, 0, "nenhum alias envolvido");
        assert!(r.jsx_call_sites >= 1);
        assert!(
            calls_de(&r) >= 1,
            "JSX com import relativo nao emitiu CALLS"
        );
    }
}
