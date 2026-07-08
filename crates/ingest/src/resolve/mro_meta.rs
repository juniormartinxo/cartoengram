//! Fase de metadados de MRO (SP3 Task 11-B): `compute_mro_meta` — SEPARADA
//! e INDEPENDENTE de `lookup.rs`/`receiver_calls.rs`/`free_calls.rs`. Não
//! consome `handled`, não produz CALLS/ACCESSES — só arestas de METADADO
//! estrutural `METHOD_OVERRIDES`/`METHOD_IMPLEMENTS`, a partir de
//! `HeritageOutput.parents` (Task 7).
//!
//! ## Dois algoritmos de MRO DIFERENTES no cartoengram — não confundir
//!
//! `dispatch::DispatchIndex::mro_for` (Task 8) é SEMPRE BFS first-seen,
//! para as 5 linguagens INCLUSIVE Python — usado para DISPATCH de CALLS
//! (`self.speak()` precisa achar o método efetivamente invocado em tempo
//! de execução, e BFS first-seen é a aproximação adotada uniformemente).
//! `mro_meta::c3_linearize` (este módulo) é um algoritmo NOVO e SEPARADO —
//! C3 de verdade (merge de Barrett/Cargill/Cormack), só para Python, usado
//! SÓ para decidir "quem sobrescreve quem" (metadado estrutural, não
//! dispatch). `mro_meta.rs` NUNCA reaproveita `DispatchIndex::mro_for` para
//! a parte C3 (instrução explícita do controlador) — só reaproveita
//! `dispatch::compute_mro` (o helper BFS PURO, `pub(crate)` desde esta
//! task) como `gatherAncestors`, exatamente como o PRÓPRIO oráculo faz
//! (`gatherAncestors` é compartilhado entre `mro-processor.ts` e
//! `model/resolve.ts` — usado (a) como MRO principal de TS/JS/Tsx e (b)
//! como fallback quando C3 falha para Python).
//!
//! ## Oráculo (lido na ÍNTEGRA antes de implementar)
//!
//! `gitnexus/src/core/ingestion/mro-processor.ts` (emissão de
//! METHOD_OVERRIDES/METHOD_IMPLEMENTS) + `model/resolve.ts:46-202`
//! (`c3Linearize`/`gatherAncestors`).
//!
//! ## Divergências do brief confirmadas contra o oráculo real
//!
//! O oráculo tem 5 estratégias de MRO (`leftmost-base` C++, `implements-
//! split` C#/Java, `c3` Python, `qualified-syntax` Rust, `default`
//! single-inheritance-first-wins) — NENHUMA das 5 linguagens do
//! cartoengram usa `leftmost-base`/`implements-split` (C++/C#/Java não são
//! suportadas), então só 3 estratégias são relevantes aqui: `c3` (Python),
//! `qualified-syntax` (Rust) e `default` (TS/JS/Tsx — confirmado pela
//! ausência de diamond problem em `extends` de classe JS/TS: herança de
//! CLASSE é sempre single-parent nessas linguagens). O resumo do brief
//! ("TS/JS: first-wins BFS; Rust: sempre null/0.5; Python: C3 real,
//! fallback BFS") bate com o oráculo real PARA AS 5 LINGUAGENS DO
//! CARTOENGRAM — não é uma simplificação incorreta, é o subconjunto
//! correto do oráculo (não pude ler `languages/index.js` do oráculo pra
//! confirmar `mroStrategy` de TS/JS diretamente — a inferência vem da
//! semântica de herança single-parent de classe nessas linguagens, que é
//! exatamente o que `default` produz).
//!
//! **Simplificação DELIBERADA (documentada, YAGNI)**: o oráculo tem DOIS
//! mecanismos SEPARADOS para METHOD_OVERRIDES — (1) um loop de colisão
//! (2+ ancestrais definem o mesmo nome, resolvido via `resolveByMroOrder`/
//! `resolveCsharpJava`) e (2) uma detecção de "single-ancestor override"
//! separada (walk EXTENDS-only, `parameterTypesMatch` por assinatura,
//! confidence FIXA 0.9 = `SINGLE_ANCESTOR_OVERRIDE_CONFIDENCE`). Este
//! módulo COLAPSA os dois num só: para QUALQUER nome que 1+ ancestral
//! forneça (e a própria classe não sombreie), resolve via `mro_order`
//! (mesma confidence 0.9, MESMO mecanismo `resolve_by_mro_order`) — já que
//! as duas confidences do oráculo são LITERALMENTE o mesmo valor (0.9)
//! para o caso resolvido, e cartoengram não tem `parameterTypes`
//! (`DefFact.arg_count` é só uma contagem — ver decisão idêntica da Task
//! 8) pra replicar a nuance de correspondência por ASSINATURA que o
//! mecanismo de single-ancestor do oráculo faz. Resultado observável
//! idêntico (mesma aresta, mesma confidence) para os vetores de teste
//! desta task; a única perda é a granularidade de "por que" internamente
//! (não afeta a aresta emitida).
//!
//! **METHOD_IMPLEMENTS não é gated por `qualified-syntax`** — achado
//! confirmado por leitura direta: `emitMethodImplementsEdges` roda para
//! TODAS as linguagens, sem checar `mroStrategy`. Só a detecção de
//! METHOD_OVERRIDES (loop de colisão + single-ancestor) é que pula Rust.
//! Faz sentido semanticamente: Rust não tem dispatch automático de método
//! herdado (sem METHOD_OVERRIDES), mas `impl Trait for Struct { fn m()
//! {} }` É uma satisfação de contrato de verdade (METHOD_IMPLEMENTS deve
//! disparar). Este módulo respeita essa distinção — o filtro
//! `lang == Lang::Rust` só existe no loop de METHOD_OVERRIDES.
//!
//! **Discriminação Interface/Trait por LABEL do alvo, não por tipo de
//! edge** — diferente do oráculo (`buildTransitiveEdgeTypes`, BFS de
//! propagação de tipo de edge, com limitação documentada de diamante), o
//! cartoengram já garante (Task 7, `heritage::edge_type_for_target_label`)
//! que TODO ancestral com label `Interface`/`Trait` foi alcançado via uma
//! aresta IMPLEMENTS (discriminação pelo TIPO do símbolo resolvido, não
//! pela linguagem nem pelo caminho de edge) — então checar o LABEL do def
//! ancestral basta, sem precisar replicar a propagação BFS de tipo de edge
//! do oráculo (mais simples, e sem a mesma limitação de diamante dele).
//!
//! **Sem dado de `parameterTypes`** — `DefFact` (Task 1) nunca captura
//! tipos de parâmetro, só `arg_count: Option<u8>` (contagem). A
//! distinção `confident`/`lenient` do oráculo (baseada em MATCH DE TIPO
//! exato) degenera aqui para: ambos os lados têm `arg_count` E são iguais
//! ⇒ `confident` (1.0); qualquer lado `None` ⇒ `lenient` (0.7); ambos
//! `Some` e DIFERENTES ⇒ não é match (mesmo tratamento do oráculo pra
//! tipos incompatíveis). Mesma "Opção A" já adotada pela Task 8 para
//! `ArityCompat`.
//!
//! **`own_methods` — `NodeLabel::Method` OU `NodeLabel::Function`** —
//! diferente de `DispatchIndex::own_members` (Task 8, que indexa QUALQUER
//! def, sem filtro de label — correto pra dispatch de CALLS, que pode
//! alvejar Property/Variable também). Aqui, "método" pro propósito de
//! overrides/implements exclui deliberadamente Constructor/Property (YAGNI:
//! nenhum vetor de teste pede override/implements de constructor, e
//! construtores não colidem por nome entre ancestrais do mesmo jeito que
//! métodos regulares) — mas PRECISA aceitar `Function` além de `Method`:
//! achado empírico (ver docstring de `build_own_methods`) — um método de
//! trait Rust com corpo default nunca é reclassificado `Function → Method`
//! por `refine_label` (só promove quando o ancestral é `impl_item`, nunca
//! `trait_item`), então exigir estritamente `Method` faria NENHUM método de
//! trait jamais entrar em `own_methods`, quebrando METHOD_IMPLEMENTS por
//! completo mesmo no único caso realista onde ele deveria disparar.
//!
//! **Lacuna de dado confirmada (mesma categoria das Tasks 8/9)**:
//! `own_methods` de um ancestral `Interface`/`Trait` é, NA PRÁTICA, quase
//! sempre VAZIO — cartoengram nunca captura `method_signature`/
//! `property_signature` de dentro de um corpo de interface TS/JS (mesma
//! lacuna documentada em `receiver_calls.rs`), nem `function_signature_
//! item` (trait method SEM corpo) do Rust (mesma lacuna documentada em
//! `dispatch.rs`). METHOD_IMPLEMENTS só dispara de verdade quando o
//! método do ancestral TEM corpo capturado como `DefFact` — o único caso
//! realista nas 5 linguagens é um método de trait Rust COM corpo default
//! (`trait T { fn m(&self) { ... } }`), testado abaixo. TS/JS/Tsx nunca
//! disparam (interfaces nunca têm corpo de método, ponto) — confirmado
//! por teste dedicado.
//!
//! **Reason de METHOD_IMPLEMENTS — diverge do oráculo de propósito**: o
//! oráculo usa `reason: ''` (string vazia) nos dois branches
//! (`emitMethodImplementsEdges`). Toda outra fase de resolução do
//! cartoengram (heritage/receiver_calls/free_calls) usa um reason FIXO e
//! não-vazio — reason vazio quebraria essa convenção sem necessidade
//! (nenhum consumidor pede reason vazio, e um relatório/debug se
//! beneficia de um texto). Divergência deliberada: `"method-implements"`
//! fixo, com a confidence (100/70) carregando a distinção
//! confident/lenient.

use crate::languages::Lang;
use crate::parse::FileFacts;
use crate::resolve::dispatch;
use crate::resolve::heritage::{self, HeritageOutput};
use cartoengram_graph::{EdgeType, NodeLabel};
use hashbrown::{HashMap, HashSet};

/// `(nome, def_global, arg_count)` por método próprio — alias só pra
/// silenciar `clippy::type_complexity`, sem mudar nenhum tipo.
type OwnMethod = (String, u32, Option<u8>);
/// `(owner_global) -> [OwnMethod]` — ver docstring de `build_own_methods`.
type OwnMethodsIndex = HashMap<u32, Vec<OwnMethod>>;

pub const REASON_MRO_OVERRIDE: &str = "mro-override";
pub const REASON_MRO_OVERRIDE_FALLBACK: &str = "mro-override-fallback";
pub const REASON_METHOD_IMPLEMENTS: &str = "method-implements";

/// Uma aresta de metadado estrutural emitida por esta fase.
#[derive(Clone, Debug, PartialEq)]
pub struct MroMetaEdge {
    pub source: u32,
    pub target: u32,
    /// `MethodOverrides` ou `MethodImplements` — nunca outro variante.
    pub ty: EdgeType,
    pub confidence: u8,
    pub reason: &'static str,
}

/// Saída de `compute_mro_meta`.
pub struct MroMetaOutput {
    pub edges: Vec<MroMetaEdge>,
}

// ───────────────────────────── C3 (Python) ─────────────────────────────────

/// Linearização C3 — porta FIEL do algoritmo iterativo (pilha de trabalho
/// ENTER/MERGE) de `model/resolve.ts:46-202`, adaptada pra `u32` (índice
/// GLOBAL de def, mesma convenção de `parents`) em vez de `string`.
/// Algoritmo NOVO, independente de `DispatchIndex::mro_for` (ver docstring
/// do módulo). `cache` é compartilhado entre chamadas sucessivas (mesma
/// convenção do oráculo: `c3Cache` reutilizado por TODA classe processada
/// por `computeMRO`) — `visiting` é local a CADA chamada top-level (não
/// compartilhado), mesma convenção do oráculo (`inProgress` default `new
/// Set()` quando chamado sem o 4º argumento).
///
/// Retorna `None` quando a hierarquia é inconsistente (nenhum merge C3
/// válido existe) OU cíclica.
pub fn c3_linearize(
    class_def: u32,
    parents: &[Vec<u32>],
    cache: &mut HashMap<u32, Option<Vec<u32>>>,
) -> Option<Vec<u32>> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Phase {
        Enter,
        Merge,
    }

    let mut visiting: HashSet<u32> = HashSet::new();
    let mut stack: Vec<(u32, Phase)> = vec![(class_def, Phase::Enter)];

    'outer: while let Some(&(id, phase)) = stack.last() {
        if phase == Phase::Enter {
            if cache.contains_key(&id) {
                stack.pop();
                continue;
            }
            if visiting.contains(&id) {
                cache.insert(id, None);
                stack.pop();
                continue;
            }
            visiting.insert(id);
            let direct = parents.get(id as usize).map(Vec::as_slice).unwrap_or(&[]);
            if direct.is_empty() {
                visiting.remove(&id);
                cache.insert(id, Some(Vec::new()));
                stack.pop();
                continue;
            }
            stack.last_mut().unwrap().1 = Phase::Merge;
            let mut all_cached = true;
            for &pid in direct.iter().rev() {
                if !cache.contains_key(&pid) {
                    stack.push((pid, Phase::Enter));
                    all_cached = false;
                }
            }
            if !all_cached {
                continue 'outer;
            }
            // Todos os pais diretos já cacheados — cai direto pro MERGE
            // abaixo, sem re-empilhar nada.
        }

        // ── MERGE ── (alcançado quando a checagem ENTER acima concluiu
        // "all_cached", ou quando esta é uma revisita de um frame já em
        // fase MERGE, com todos os pais agora resolvidos).
        stack.pop();
        let direct: Vec<u32> = parents
            .get(id as usize)
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .to_vec();

        let mut parent_linearizations: Vec<Vec<u32>> = Vec::with_capacity(direct.len());
        let mut failed = false;
        for &pid in &direct {
            match cache.get(&pid) {
                Some(Some(lin)) => {
                    let mut seq = Vec::with_capacity(lin.len() + 1);
                    seq.push(pid);
                    seq.extend_from_slice(lin);
                    parent_linearizations.push(seq);
                }
                _ => {
                    failed = true;
                    break;
                }
            }
        }
        if failed {
            visiting.remove(&id);
            cache.insert(id, None);
            continue;
        }

        let mut sequences = parent_linearizations;
        sequences.push(direct);
        let merged = c3_merge(&sequences);
        visiting.remove(&id);
        cache.insert(id, merged);
    }

    cache.get(&class_def).cloned().unwrap_or(None)
}

/// Merge C3 propriamente dito — mesma estratégia de `tailCount` do
/// oráculo (checagem O(1) de "candidato aparece na cauda de alguma
/// sequência" em vez de scan O(n) por candidato).
fn c3_merge(sequences: &[Vec<u32>]) -> Option<Vec<u32>> {
    let mut heads = vec![0usize; sequences.len()];
    let mut tail_count: HashMap<u32, u32> = HashMap::new();
    for seq in sequences {
        for &x in seq.iter().skip(1) {
            *tail_count.entry(x).or_insert(0) += 1;
        }
    }
    let mut remaining: usize = sequences.iter().map(Vec::len).sum();
    let mut result = Vec::new();

    while remaining > 0 {
        let mut chosen: Option<u32> = None;
        for (si, seq) in sequences.iter().enumerate() {
            if heads[si] >= seq.len() {
                continue;
            }
            let candidate = seq[heads[si]];
            if tail_count.get(&candidate).copied().unwrap_or(0) == 0 {
                chosen = Some(candidate);
                break;
            }
        }
        let Some(head) = chosen else {
            return None; // inconsistente: nenhum candidato sem bloqueio
        };
        result.push(head);
        for (si, seq) in sequences.iter().enumerate() {
            if heads[si] >= seq.len() || seq[heads[si]] != head {
                continue;
            }
            heads[si] += 1;
            remaining -= 1;
            if heads[si] < seq.len() {
                let promoted = seq[heads[si]];
                if let Some(c) = tail_count.get_mut(&promoted) {
                    if *c <= 1 {
                        tail_count.remove(&promoted);
                    } else {
                        *c -= 1;
                    }
                }
            }
        }
    }
    Some(result)
}

// ─────────────────────── índice de métodos próprios ────────────────────────

/// `(owner_global) -> [(nome, def_global, arg_count)]` — `NodeLabel::
/// Method` OU `NodeLabel::Function` (ver nota abaixo), achados via
/// `dispatch::owner_of_range` (mesmo mecanismo de Task 8/9 — cobre Rust,
/// cujo método vive num `impl` IRMÃO do struct, via `FileFacts::
/// impl_blocks`).
///
/// **Por que `Function` também entra**: achado empírico durante o TDD
/// desta task — `parse.rs::refine_label` só promove `Function → Method`
/// quando o ancestral tree-sitter é `impl_item` (Rust) ou `class_
/// definition` (Python); um método de trait Rust com corpo default (`trait
/// T { fn m(&self) { .. } }`, capturado como `function_item` real — ver
/// docstring do módulo) tem como ancestral `trait_item`, NUNCA `impl_item`
/// — `refine_label` não o reclassifica, e ele fica com label `Function`
/// mesmo estando dentro de um trait. Sem aceitar `Function` aqui, NENHUM
/// método de trait Rust (nem default) jamais entraria em `own_methods`, e
/// `find_implementing_method` nunca teria nada pra iterar do lado do
/// ancestral Interface/Trait. Seguro: `owner_of_range` só resolve `Some`
/// quando o range do def está estritamente contido no de uma classe/
/// struct/trait/etc. do MESMO arquivo (ou, em Rust, dentro de um `impl`
/// via fallback) — uma função livre de top-level NUNCA satisfaz essa
/// contenção, então aceitar `Function` aqui não risca incluir funções
/// soltas por engano.
fn build_own_methods(facts: &[FileFacts], offsets: &[u32]) -> OwnMethodsIndex {
    let mut result: OwnMethodsIndex = HashMap::new();
    for (file_idx, f) in facts.iter().enumerate() {
        let base = offsets[file_idx];
        for (local_idx, d) in f.defs.iter().enumerate() {
            if !matches!(d.label, NodeLabel::Method | NodeLabel::Function) {
                continue;
            }
            let Some(owner_local) =
                dispatch::owner_of_range(f, d.start_byte, d.end_byte, Some(local_idx))
            else {
                continue;
            };
            let owner_global = base + owner_local as u32;
            let def_global = base + local_idx as u32;
            result
                .entry(owner_global)
                .or_default()
                .push((d.name.clone(), def_global, d.arg_count));
        }
    }
    result
}

fn locate_file(g: u32, offsets: &[u32]) -> usize {
    offsets.partition_point(|&o| o <= g).saturating_sub(1)
}

// ───────────────────────────── METHOD_OVERRIDES ────────────────────────────

/// Resolve um nome que 1+ ancestral (em `defs`, pares `(ancestor_id,
/// def_global)`) fornece, pela ordem linearizada `mro_order`: o def do
/// PRIMEIRO ancestral (em `mro_order`) presente em `defs` vence, confidence
/// 90 (`REASON_MRO_OVERRIDE`) — mesmo valor pro caso de 1 ancestral só OU
/// 2+ em colisão (ver docstring do módulo, simplificação deliberada).
/// Fallback defensivo (confidence 70, `REASON_MRO_OVERRIDE_FALLBACK`):
/// nenhum dos `ancestor_id` de `defs` aparece em `mro_order` — não deveria
/// acontecer no loop principal (ancestrais SEMPRE vêm de `mro_order` por
/// construção), mas replicado fielmente do braço defensivo do oráculo
/// (`resolveByMroOrder`'s próprio fallback, igualmente "morto" na prática
/// via `computeMRO`, mas testável diretamente) — pega o primeiro de
/// `defs` na ordem de entrada.
fn resolve_by_mro_order(defs: &[(u32, u32)], mro_order: &[u32]) -> (u32, u8, &'static str) {
    for &ancestor in mro_order {
        if let Some(&(_, def)) = defs.iter().find(|&&(a, _)| a == ancestor) {
            return (def, 90, REASON_MRO_OVERRIDE);
        }
    }
    (defs[0].1, 70, REASON_MRO_OVERRIDE_FALLBACK)
}

// ───────────────────────────── METHOD_IMPLEMENTS ───────────────────────────

/// `Some(true)` (confident, ambos presentes e iguais), `Some(false)`
/// (lenient, algum lado `None`), `None` (ambos presentes e DIFERENTES —
/// não é match) — degeneração de `parameterTypesMatch` sem dado de tipo
/// (ver docstring do módulo).
fn arity_matches(candidate: Option<u8>, target: Option<u8>) -> Option<bool> {
    match (candidate, target) {
        (Some(a), Some(b)) if a == b => Some(true),
        (Some(_), Some(_)) => None,
        _ => Some(false),
    }
}

/// Candidatos de `own` (métodos próprios de uma classe) que casam `name` +
/// aridade — `Some((def, confident))` só quando exatamente 1 sobrevivente
/// (>1 é ambíguo, 0 é ausente — os dois viram `None`).
fn find_implementing_method(
    own: Option<&Vec<(String, u32, Option<u8>)>>,
    name: &str,
    target_arity: Option<u8>,
) -> Option<(u32, bool)> {
    let own = own?;
    let survivors: Vec<(u32, bool)> = own
        .iter()
        .filter(|(n, _, _)| n == name)
        .filter_map(|(_, def, arity)| {
            arity_matches(*arity, target_arity).map(|confident| (*def, confident))
        })
        .collect();
    match survivors.as_slice() {
        [only] => Some(*only),
        _ => None,
    }
}

/// Caminha os ancestrais CONCRETOS (excluindo Interface/Trait) de
/// `all_ancestors` (ordem BFS), procurando o primeiro com um método
/// próprio casando `name`/aridade — aproximação simplificada do BFS
/// agrupado-por-profundidade do oráculo (`findInheritedMethod`): aqui,
/// "nome ausente neste ancestral" e "nome presente mas ambíguo" resultam
/// no MESMO `None` de `find_implementing_method`, então ambos avançam pro
/// próximo ancestral em vez de o oráculo parar imediatamente numa
/// ambiguidade de mesma profundidade — divergência aceita (documentada no
/// relatório da task), sem vetor de teste que dependa da distinção.
fn find_inherited_implementing_method(
    name: &str,
    target_arity: Option<u8>,
    all_ancestors: &[u32],
    labels: &[NodeLabel],
    own_methods: &OwnMethodsIndex,
) -> Option<(u32, bool)> {
    for &ancestor in all_ancestors {
        if matches!(
            labels[ancestor as usize],
            NodeLabel::Interface | NodeLabel::Trait
        ) {
            continue;
        }
        if let Some(found) =
            find_implementing_method(own_methods.get(&ancestor), name, target_arity)
        {
            return Some(found);
        }
    }
    None
}

fn make_implements_edge(source: u32, target: u32, confident: bool) -> MroMetaEdge {
    MroMetaEdge {
        source,
        target,
        ty: EdgeType::MethodImplements,
        confidence: if confident { 100 } else { 70 },
        reason: REASON_METHOD_IMPLEMENTS,
    }
}

// ───────────────────────────── entrada principal ───────────────────────────

/// Computa METHOD_OVERRIDES/METHOD_IMPLEMENTS a partir de
/// `HeritageOutput.parents` (Task 7) — independente de `handled`/CALLS
/// (ver docstring do módulo).
pub fn compute_mro_meta(facts: &[FileFacts], heritage: &HeritageOutput) -> MroMetaOutput {
    let offsets = heritage::file_def_offsets(facts);
    let total_defs: usize = facts.iter().map(|f| f.defs.len()).sum();
    let labels: Vec<NodeLabel> = facts
        .iter()
        .flat_map(|f| f.defs.iter().map(|d| d.label))
        .collect();
    let own_methods = build_own_methods(facts, &offsets);

    let mut edges = Vec::new();
    let mut c3_cache: HashMap<u32, Option<Vec<u32>>> = HashMap::new();

    // ── METHOD_OVERRIDES ────────────────────────────────────────────────
    for class_global in 0..total_defs as u32 {
        let file_idx = locate_file(class_global, &offsets);
        let lang = facts[file_idx].lang;
        if lang == Lang::Rust {
            continue; // qualified-syntax: nunca auto-resolve (ver docstring)
        }
        let direct_parents = heritage
            .parents
            .get(class_global as usize)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        if direct_parents.is_empty() {
            continue;
        }

        let mro_order: Vec<u32> = if lang == Lang::Python {
            c3_linearize(class_global, &heritage.parents, &mut c3_cache)
                .unwrap_or_else(|| dispatch::compute_mro(class_global, &heritage.parents))
        } else {
            dispatch::compute_mro(class_global, &heritage.parents)
        };

        let own_names: HashSet<&str> = own_methods
            .get(&class_global)
            .map(|v| v.iter().map(|(n, _, _)| n.as_str()).collect())
            .unwrap_or_default();

        let mut by_name: HashMap<&str, Vec<(u32, u32)>> = HashMap::new();
        for &ancestor in &mro_order {
            if let Some(methods) = own_methods.get(&ancestor) {
                for (name, def_global, _) in methods {
                    if own_names.contains(name.as_str()) {
                        continue; // shadow: método próprio elimina ambiguidade
                    }
                    by_name
                        .entry(name.as_str())
                        .or_default()
                        .push((ancestor, *def_global));
                }
            }
        }

        for defs in by_name.values() {
            let (target, confidence, reason) = resolve_by_mro_order(defs, &mro_order);
            edges.push(MroMetaEdge {
                source: class_global,
                target,
                ty: EdgeType::MethodOverrides,
                confidence,
                reason,
            });
        }
    }

    // ── METHOD_IMPLEMENTS ───────────────────────────────────────────────
    for class_global in 0..total_defs as u32 {
        if matches!(
            labels[class_global as usize],
            NodeLabel::Interface | NodeLabel::Trait
        ) {
            continue; // interfaces/traits declaram contrato, não implementam
        }
        let direct_parents = heritage
            .parents
            .get(class_global as usize)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        if direct_parents.is_empty() {
            continue;
        }
        // BFS simples (não C3) regardless de linguagem — o oráculo usa
        // `gatherAncestors` (não `c3Linearize`) aqui também.
        let all_ancestors = dispatch::compute_mro(class_global, &heritage.parents);
        let own = own_methods.get(&class_global);

        for &ancestor in &all_ancestors {
            if !matches!(
                labels[ancestor as usize],
                NodeLabel::Interface | NodeLabel::Trait
            ) {
                continue;
            }
            let Some(iface_methods) = own_methods.get(&ancestor) else {
                continue;
            };
            for (iface_name, iface_def, iface_arity) in iface_methods {
                if let Some((def, confident)) =
                    find_implementing_method(own, iface_name, *iface_arity)
                {
                    edges.push(make_implements_edge(def, *iface_def, confident));
                    continue;
                }
                if let Some((def, confident)) = find_inherited_implementing_method(
                    iface_name,
                    *iface_arity,
                    &all_ancestors,
                    &labels,
                    &own_methods,
                ) {
                    edges.push(make_implements_edge(def, *iface_def, confident));
                }
            }
        }
    }

    MroMetaOutput { edges }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::Lang as L;
    use crate::parse::extract_facts;
    use crate::resolve::heritage::resolve_heritage;
    use cartoengram_graph::Interner;

    fn facts(lang: L, src: &str) -> FileFacts {
        let mut parser = tree_sitter::Parser::new();
        extract_facts(&mut parser, lang, "test-file", src)
    }

    fn idx_of(f: &FileFacts, name: &str) -> usize {
        f.defs
            .iter()
            .position(|d| d.name == name)
            .unwrap_or_else(|| panic!("def '{name}' não encontrada em {}", f.rel_path))
    }

    fn idx_of_nth(f: &FileFacts, name: &str, nth: usize) -> usize {
        f.defs
            .iter()
            .enumerate()
            .filter(|(_, d)| d.name == name)
            .nth(nth)
            .map(|(i, _)| i)
            .unwrap_or_else(|| panic!("def '{name}' (nth={nth}) não encontrada em {}", f.rel_path))
    }

    // ─────────────────────────── C3: mecânica pura ──────────────────────

    /// Constrói um `parents: Vec<Vec<u32>>` sintético a partir de pares
    /// `(classe, [pais])` — mesmo padrão de `dispatch.rs::heritage_output`.
    fn parents_of(total: usize, edges: Vec<(u32, Vec<u32>)>) -> Vec<Vec<u32>> {
        let mut parents = vec![Vec::new(); total];
        for (idx, ps) in edges {
            parents[idx as usize] = ps;
        }
        parents
    }

    #[test]
    fn c3_linearize_trivial_diamond_matches_bfs() {
        // D(B,C), B(A), C(A) — vetor do brief: C3 == BFS aqui.
        let (a, b, c, d) = (0u32, 1u32, 2u32, 3u32);
        let parents = parents_of(4, vec![(d, vec![b, c]), (b, vec![a]), (c, vec![a])]);
        let mut cache = HashMap::new();
        let result = c3_linearize(d, &parents, &mut cache).expect("hierarquia consistente");
        assert_eq!(result, vec![b, c, a]);
    }

    #[test]
    fn c3_linearize_inconsistent_hierarchy_returns_none() {
        // Vetor OBRIGATÓRIO do brief: X(A,B), Y(B,A), Z(X,Y) — ordens
        // conflitantes de A/B entre X e Y tornam Z inconsistente.
        let (a, b, x, y, z) = (0u32, 1u32, 2u32, 3u32, 4u32);
        let parents = parents_of(5, vec![(x, vec![a, b]), (y, vec![b, a]), (z, vec![x, y])]);
        let mut cache = HashMap::new();
        assert_eq!(c3_linearize(z, &parents, &mut cache), None);
    }

    #[test]
    fn c3_linearize_diverges_from_naive_bfs_on_valid_hierarchy() {
        // Vetor adversarial construído pra provar C3 GENUÍNO (não BFS
        // disfarçado): E(C,D), C(A,B), D(B) — hierarquia CONSISTENTE (sem
        // conflito de ordem local), mas o merge C3 real diverge do BFS
        // first-seen ingênuo.
        //
        // BFS(E) (first-seen, mesma função `dispatch::compute_mro`):
        //   direct=[C,D] -> visited{C,D}, frontier=[C,D]
        //   dequeue C: parents[C]=[A,B] -> visited+={A,B}, order=[C,D,A,B]
        //   dequeue D: parents[D]=[B] -> B já visitado, nada novo
        //   => BFS = [C, D, A, B]
        //
        // C3(E) = E + merge(L[C], L[D], [C,D])
        //   L[C] = C + merge(L[A],L[B],[A,B]) = [C,A,B]
        //   L[D] = D + merge(L[B],[B]) = [D,B]
        //   merge([C,A,B],[D,B],[C,D]):
        //     head C (não bloqueado) -> pick C -> [A,B],[D,B],[D]
        //     head A: bloqueado? tail de [D,B]=[B] não tem A; tail de
        //       [D]=[] não tem A -> pick A -> [B],[D,B],[D]
        //     head B (de [B]): B está na tail de [D,B] (tail=[B]) ->
        //       bloqueado! tenta D (de [D,B] ou [D]): D não bloqueado ->
        //       pick D -> [B],[B],[]
        //     head B: agora nada bloqueia -> pick B
        //   => merge = [C, A, D, B] => C3(E) excluindo self = [C, A, D, B]
        //
        // [C,D,A,B] (BFS) != [C,A,D,B] (C3) — A e D trocados de posição,
        // prova que o merge C3 real está em uso, não um BFS disfarçado.
        let (a, b, c, d, e) = (0u32, 1u32, 2u32, 3u32, 4u32);
        let parents = parents_of(5, vec![(e, vec![c, d]), (c, vec![a, b]), (d, vec![b])]);

        let bfs = dispatch::compute_mro(e, &parents);
        assert_eq!(bfs, vec![c, d, a, b], "pré-condição: BFS ingênuo diverge");

        let mut cache = HashMap::new();
        let c3 = c3_linearize(e, &parents, &mut cache).expect("hierarquia consistente");
        assert_eq!(c3, vec![c, a, d, b], "C3 real deveria divergir do BFS");
        assert_ne!(c3, bfs);
    }

    // ─────────────────── resolve_by_mro_order: mecânica pura ────────────

    #[test]
    fn resolve_by_mro_order_picks_first_ancestor_in_order_confidence_90() {
        let mro_order = vec![10u32, 20u32, 30u32];
        let defs = vec![(20u32, 200u32), (30u32, 300u32)];
        let (target, confidence, reason) = resolve_by_mro_order(&defs, &mro_order);
        assert_eq!(target, 200); // 20 aparece antes de 30 em mro_order
        assert_eq!(confidence, 90);
        assert_eq!(reason, "mro-override");
    }

    #[test]
    fn resolve_by_mro_order_falls_back_to_first_declaration_confidence_70_when_ancestor_not_in_mro()
    {
        // Vetor adversarial defensivo: nenhum dos ancestrais de `defs`
        // aparece em `mro_order` — inatingível pelo loop principal (que só
        // alimenta `defs` a partir do próprio `mro_order`), mas replicado
        // fielmente do braço defensivo do oráculo, testável diretamente.
        let mro_order = vec![999u32];
        let defs = vec![(20u32, 200u32), (30u32, 300u32)];
        let (target, confidence, reason) = resolve_by_mro_order(&defs, &mro_order);
        assert_eq!(target, 200); // defs[0]
        assert_eq!(confidence, 70);
        assert_eq!(reason, "mro-override-fallback");
    }

    // ────────────────── arity_matches / find_implementing_method ────────

    #[test]
    fn arity_matches_confident_when_both_present_and_equal() {
        assert_eq!(arity_matches(Some(1), Some(1)), Some(true));
    }

    #[test]
    fn arity_matches_lenient_when_either_side_unknown() {
        assert_eq!(arity_matches(None, Some(1)), Some(false));
        assert_eq!(arity_matches(Some(1), None), Some(false));
        assert_eq!(arity_matches(None, None), Some(false));
    }

    #[test]
    fn arity_matches_none_when_both_present_and_different() {
        assert_eq!(arity_matches(Some(1), Some(2)), None);
    }

    #[test]
    fn find_implementing_method_confident_and_lenient_branches() {
        let own = vec![("greet".to_string(), 42u32, Some(1))];
        // Confident: target arity igual.
        assert_eq!(
            find_implementing_method(Some(&own), "greet", Some(1)),
            Some((42, true))
        );
        // Lenient: target arity desconhecida.
        assert_eq!(
            find_implementing_method(Some(&own), "greet", None),
            Some((42, false))
        );
        // Sem match de nome.
        assert_eq!(find_implementing_method(Some(&own), "bark", Some(1)), None);
    }

    #[test]
    fn find_implementing_method_ambiguous_when_multiple_survivors() {
        let own = vec![
            ("greet".to_string(), 1u32, None),
            ("greet".to_string(), 2u32, None),
        ];
        assert_eq!(find_implementing_method(Some(&own), "greet", None), None);
    }

    // ──────────────────── integração: METHOD_OVERRIDES ──────────────────

    #[test]
    fn python_diamond_override_resolves_via_c3_confidence_90() {
        let f = facts(
            L::Python,
            "class A:\n    def speak(self):\n        pass\n\nclass B(A):\n    pass\n\nclass C(A):\n    pass\n\nclass D(B, C):\n    pass\n",
        );
        let a_speak = idx_of(&f, "speak") as u32;
        let d_idx = idx_of(&f, "D") as u32;
        let files = [f];
        let mut interner = Interner::new();
        let heritage = resolve_heritage(&files, &[Vec::new()], &mut interner);
        let out = compute_mro_meta(&files, &heritage);

        let overrides: Vec<&MroMetaEdge> = out
            .edges
            .iter()
            .filter(|e| e.ty == EdgeType::MethodOverrides && e.source == d_idx)
            .collect();
        assert_eq!(overrides.len(), 1);
        assert_eq!(overrides[0].target, a_speak);
        assert_eq!(overrides[0].confidence, 90);
        assert_eq!(overrides[0].reason, "mro-override");
    }

    #[test]
    fn python_own_method_shadows_ancestor_eliminates_override_edge() {
        let f = facts(
            L::Python,
            "class A:\n    def speak(self):\n        pass\n\nclass D(A):\n    def speak(self):\n        pass\n",
        );
        let d_idx = idx_of(&f, "D") as u32;
        let files = [f];
        let mut interner = Interner::new();
        let heritage = resolve_heritage(&files, &[Vec::new()], &mut interner);
        let out = compute_mro_meta(&files, &heritage);

        assert!(
            out.edges
                .iter()
                .all(|e| !(e.ty == EdgeType::MethodOverrides && e.source == d_idx)),
            "método próprio deveria eliminar a ambiguidade, sem aresta"
        );
    }

    #[test]
    fn typescript_single_inheritance_resolves_via_bfs_first_wins() {
        let f = facts(
            L::TypeScript,
            "class A {\n  speak(): void {}\n}\n\nclass D extends A {\n}\n",
        );
        let a_speak = idx_of(&f, "speak") as u32;
        let d_idx = idx_of(&f, "D") as u32;
        let files = [f];
        let mut interner = Interner::new();
        let heritage = resolve_heritage(&files, &[Vec::new()], &mut interner);
        let out = compute_mro_meta(&files, &heritage);

        let overrides: Vec<&MroMetaEdge> = out
            .edges
            .iter()
            .filter(|e| e.ty == EdgeType::MethodOverrides && e.source == d_idx)
            .collect();
        assert_eq!(overrides.len(), 1);
        assert_eq!(overrides[0].target, a_speak);
        assert_eq!(overrides[0].confidence, 90);
    }

    #[test]
    fn rust_never_emits_method_overrides_even_with_name_collision() {
        // Duas structs, cada uma com um `impl` que define "greet", e uma
        // 3ª struct herdando (via IMPLEMENTS, o único mecanismo de
        // "herança" do Rust) de ambas as traits correspondentes — mesmo
        // que haja colisão de nome pelas regras de outras linguagens, Rust
        // é `qualified-syntax`: NUNCA emite METHOD_OVERRIDES.
        let f = facts(
            L::Rust,
            "trait A {\n    fn greet(&self) {}\n}\n\ntrait B {\n    fn greet(&self) {}\n}\n\nstruct Dog;\n\nimpl A for Dog {}\n\nimpl B for Dog {}\n",
        );
        let files = [f];
        let mut interner = Interner::new();
        let heritage = resolve_heritage(&files, &[Vec::new()], &mut interner);
        let out = compute_mro_meta(&files, &heritage);

        assert!(
            out.edges.iter().all(|e| e.ty != EdgeType::MethodOverrides),
            "Rust nunca deveria emitir METHOD_OVERRIDES"
        );
    }

    // ─────────────────── integração: METHOD_IMPLEMENTS ──────────────────

    #[test]
    fn rust_overriding_default_trait_method_produces_confident_method_implements() {
        // Único caso realista das 5 linguagens onde um método de
        // trait/interface tem CORPO capturado como DefFact (default
        // method) — ver docstring do módulo, "lacuna de dado confirmada".
        let f = facts(
            L::Rust,
            "trait Greetable {\n    fn greet(&self) {}\n}\n\nstruct Dog;\n\nimpl Greetable for Dog {\n    fn greet(&self) {}\n}\n",
        );
        let trait_greet = idx_of_nth(&f, "greet", 0) as u32;
        let dog_greet = idx_of_nth(&f, "greet", 1) as u32;
        let files = [f];
        let mut interner = Interner::new();
        let heritage = resolve_heritage(&files, &[Vec::new()], &mut interner);
        let out = compute_mro_meta(&files, &heritage);

        let implements: Vec<&MroMetaEdge> = out
            .edges
            .iter()
            .filter(|e| e.ty == EdgeType::MethodImplements)
            .collect();
        assert_eq!(implements.len(), 1);
        assert_eq!(implements[0].source, dog_greet);
        assert_eq!(implements[0].target, trait_greet);
        assert_eq!(implements[0].confidence, 100);
        assert_eq!(implements[0].reason, "method-implements");
    }

    #[test]
    fn typescript_interface_method_signatures_never_produce_method_implements_confirmed_gap() {
        // Confirma a lacuna documentada na docstring do módulo:
        // interfaces TS/JS nunca têm corpo de método capturado como
        // DefFact (só `interface_declaration` é indexada, nunca
        // `method_signature` de dentro dela) — então o ancestral
        // Interface nunca contribui NENHUM "método próprio" pra
        // `own_methods`, e o loop de METHOD_IMPLEMENTS não tem o que
        // iterar. Não é um bug desta fase — é uma lacuna de captura do
        // parser (Tasks 1-3), documentada também em `receiver_calls.rs`.
        let f = facts(
            L::TypeScript,
            "interface Greetable {\n  greet(): void;\n}\n\nclass Dog implements Greetable {\n  greet(): void {}\n}\n",
        );
        let files = [f];
        let mut interner = Interner::new();
        let heritage = resolve_heritage(&files, &[Vec::new()], &mut interner);
        let out = compute_mro_meta(&files, &heritage);

        assert!(
            out.edges.iter().all(|e| e.ty != EdgeType::MethodImplements),
            "confirma a lacuna: interface sem corpo de método capturado nunca produz METHOD_IMPLEMENTS"
        );
    }
}
