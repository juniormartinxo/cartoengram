//! Pass 3 / rede de segurança (SP3 Task 11-A): `resolve_lookup_fallback` —
//! resolvedor genérico evidence-weighted que roda SÓ sobre `RefSite`s
//! (`Call`/`Read`/`Write`) que NÃO estão no `handled` recebido (a UNIÃO de
//! `receiver_calls::ReceiverCallsOutput::handled` com
//! `free_calls::FreeCallsOutput::handled`, Tasks 9+10) — deveria processar
//! uma MINORIA dos sites (a maioria já foi resolvida ou marcada ambígua
//! pelos dois passes anteriores).
//!
//! ## Oráculo (lido na ÍNTEGRA antes de implementar, por instrução
//! explícita do controlador — ver relatório da task pra divergências)
//!
//! `gitnexus-shared/src/scope-resolution/registries/lookup-core.ts` (o
//! algoritmo `lookupCore` de 7 passos) + `evidence-weights.ts` (pesos) +
//! `origin-priority.ts` (ordem de tie-break) +
//! `registries/tie-breaks.ts` (`compareByConfidenceWithTiebreaks`, a
//! cascata completa).
//!
//! ## Duas metades: motor puro (fiel ao oráculo) vs. integração real
//! (limitada pelo dado disponível)
//!
//! Esta task separa DUAS coisas, como as Tasks 8/9/10 já fizeram para
//! aridade/typeBinding:
//!
//! 1. **O motor de evidência** (`EvidenceWeights`, `compose_confidence`,
//!    `TieBreakKey`, `compare_candidates`, `rank_candidates`) — porta FIEL
//!    dos 4 arquivos do oráculo, testado com valores exatos, independente
//!    de qualquer dado real do cartoengram. Este é o "contrato" pedido
//!    pelo brief.
//! 2. **A integração real** (`resolve_lookup_fallback`) — alimenta o motor
//!    com os sinais que o MODELO DE DADOS do cartoengram de fato consegue
//!    produzir hoje. Várias partes do algoritmo de 7 passos do oráculo são
//!    estruturalmente inatingíveis aqui, pela MESMA razão documentada em
//!    `receiver_calls.rs`/`free_calls.rs` (nenhum `TypeBinding` real é
//!    capturado por `parse.rs`/`scopes.rs` em nenhuma das 5 linguagens):
//!
//!    - **Passo 1 (cadeia léxica)**: implementado de verdade —
//!      `ScopeTree::lookup(scope_at(site), site.name)` (o NOME do
//!      membro/chamada, não o receiver) a partir do escopo do site,
//!      espelhando `walkLexicalChain` — inclusive quando o site TEM
//!      receiver (o oráculo roda este passo incondicionalmente; é uma
//!      rede de segurança independente: talvez o "método" chamado seja,
//!      na verdade, uma função/import livre visível ali). Como
//!      `ScopeTree::insert_binding` (Task 4) faz merge LEGB/last-write-
//!      wins — no MÁXIMO 1 binding por nome por escopo — este passo nunca
//!      produz mais de 1 candidato lexical por site (simplificação
//!      estrutural já estabelecida desde a Task 4, não uma escolha desta
//!      task).
//!    - **Passo 2 (type-binding via MRO do receiver)**: implementado de
//!      forma DELIBERADAMENTE limitada. cartoengram não tem
//!      `TypeBinding` (anotação de tipo de variável) — a ÚNICA
//!      informação de "tipo do receiver" disponível é resolver o
//!      PRIMEIRO segmento do receiver (`head = receiver.split(['.',
//!      '(']).next()`) via `ScopeTree::lookup` e checar se aponta pra
//!      algo class-like. Isto cobre exatamente o conjunto de sites que os
//!      8 casos de `receiver_calls.rs` NÃO conseguem tentar (receivers com
//!      3+ segmentos ou com parênteses, que os casos 1/3 excluem por
//!      gate) — para receivers de 1-2 segmentos já tentados sem sucesso
//!      pelos casos 1-3, repetir a MESMA resolução aqui não descobre nada
//!      novo (ver relatório da task para a prova: `find_member`/
//!      `find_own_member` já esgotam `[owner, ...mro_for(owner)]` via
//!      `own_members`, que indexa TODOS os defs, não só métodos — se não
//!      achou lá, não tem como achar aqui com o mesmo dado). Correção
//!      honesta: usar só o PRIMEIRO segmento como "dono" é uma
//!      aproximação melhor-esforço (pode estar semanticamente errada para
//!      cadeias profundas tipo `Dog.owner.rename()`, onde `rename` não é
//!      de fato um método de `Dog`) — a confidence BAIXA resultante
//!      (só `type_binding_by_mro_depth`, sem `owner_match` quando não é a
//!      classe raiz) reflete essa incerteza; é o próprio espírito de um
//!      resolvedor EVIDENCE-WEIGHTED (não uma garantia). Diferente do
//!      oráculo (que para no PRIMEIRO hit por nível — não, na verdade o
//!      oráculo caminha TODOS os níveis coletando cada hit, sem
//!      sombreamento — este é o comportamento replicado aqui: cada nível
//!      de `[owner, ...mro_for(owner)]` é consultado via
//!      `find_own_member`, sem parar no primeiro).
//!    - **`unlinked_import_multiplier` (0.5×)**: implementado no motor
//!      (testado diretamente com `RawSignals` sintéticos), mas SEMPRE
//!      `false` na integração real — `Binding`/`BindingTarget`
//!      (`scopes.rs`, Task 4) não têm NENHUM campo "este binding veio de
//!      um import que não resolveu". Confirmado lendo
//!      `imports/finalize.rs` (Task 6): um import que não resolve
//!      (`PathResolution::HandledUnresolved`/`Unhandled`) NUNCA produz uma
//!      entrada em `module_bindings` — só incrementa o contador
//!      `unresolved_imports: u32` (sem identidade por site). Ou seja: todo
//!      `Binding` que `ScopeTree::lookup` de fato ENCONTRA foi, por
//!      construção, produzido a partir de um `PathResolution::Resolved`
//!      — não existe, no dado disponível, um "hit lexical via import não
//!      vinculado" pra marcar. Mesma categoria de lacuna que os casos
//!      4/5/7 de `receiver_calls.rs` (documentada lá como "sempre
//!      `None`") — aqui o sinal correspondente do motor simplesmente
//!      nunca é setado como `true` pela integração real.
//!    - **Passo 3 (owner-scoped contributor)**: não aplicável — não existe
//!      um "contribuidor" adicional distinto do que o Passo 2 já cobre no
//!      modelo do cartoengram (`own_members` já É a única fonte de
//!      "membros diretos do dono").
//!    - **Passo 5 (filtro de aridade)**: parcialmente coberto — o
//!      veredito de aridade (`arity_compat`, reaproveitado de
//!      `dispatch.rs` via o novo accessor `DispatchIndex::arity_of`) é
//!      computado por candidato do Passo 2 (typeBinding), mas NÃO para o
//!      Passo 1 (lexical) — um candidato lexical não tem noção de
//!      "aridade do candidato" independente de `DefFact.arg_count`
//!      direto; como nenhum vetor de teste desta task precisa disso pro
//!      Passo 1, fica de fora (YAGNI).
//!    - **Passo 6 (fallback qualificado global)**: SEMPRE inatingível —
//!      dispara, no oráculo, quando o NOME procurado contém um ponto
//!      (`name.includes('.')`). Em cartoengram, `RefSite.name` é sempre o
//!      ÚLTIMO segmento (um identificador simples, nunca um texto
//!      pontuado — ver `parse.rs`/docstring de `RefSite`) — o ponto, se
//!      houver, está sempre no `receiver`, nunca no `name`. Logo esta
//!      condição de gatilho NUNCA é satisfeita com o dado real do
//!      cartoengram; implementado mesmo assim no motor (pesos
//!      `global_qualified`/`global_name` testados diretamente), mas nunca
//!      exercitado pela integração real — mesmo padrão de lacuna
//!      documentada.
//!
//! ## Reason
//!
//! `"scope-resolution: method"` para `RefKind::Call`, `"scope-resolution:
//! field"` para `RefKind::Read`/`RefKind::Write` — mapeamento direto de
//! `RefKind` pros dois "kinds" de registro do oráculo (`MethodRegistry`/
//! `FieldRegistry`) que fariam sentido para os sites que sobrevivem até
//! aqui (sites SEM receiver já foram todos marcados `handled`
//! incondicionalmente pela Task 10 — só sites COM receiver, ou sites sem
//! receiver de uma hipotética mudança futura de ordem, chegam aqui).
//!
//! ## Ambiguidade — nunca suprime
//!
//! Ao contrário de `receiver_calls`/`free_calls` (que suprimem candidatos
//! empatados), este resolvedor SEMPRE produz um vencedor quando há >=1
//! candidato — a cascata de desempate (`compare_candidates`) termina no
//! id do def, determinística — espelhando `tie-breaks.ts` (nunca
//! "desiste"). Quando NENHUM candidato é encontrado (Passos 1 e 2 vazios),
//! nenhuma aresta é emitida — isso não é "ambiguidade", é ausência total
//! de sinal.

use crate::parse::{FileFacts, RefKind, scope_kind_for_label};
use crate::resolve::dispatch::{self, ArityCompat, DispatchIndex};
use crate::resolve::heritage;
use crate::resolve::receiver_calls::{CallerId, RefSiteId};
use crate::scopes::{Binding, BindingOrigin, BindingTarget, CallerAnchor, LookupHit, ScopeKind};
use cartoengram_graph::{EdgeType, Interner, NodeLabel, StrId};
use hashbrown::{HashMap, HashSet};
use std::cmp::Ordering;

// ─────────────────────────── motor de evidência ────────────────────────────
// Porta fiel de `evidence-weights.ts` + `origin-priority.ts` +
// `registries/tie-breaks.ts` — ver docstring do módulo.

/// Pesos EXATOS do oráculo (`EvidenceWeights`, RFC Appendix A). Toda soma de
/// evidência do motor referencia ESTAS constantes — nenhum número mágico
/// inline em `compose_confidence`.
pub struct EvidenceWeights;

impl EvidenceWeights {
    pub const LOCAL: f64 = 0.55;
    pub const IMPORT: f64 = 0.45;
    pub const REEXPORT: f64 = 0.40;
    pub const NAMESPACE: f64 = 0.40;
    pub const WILDCARD: f64 = 0.30;
    pub const SCOPE_CHAIN_PER_DEPTH: f64 = -0.02;
    pub const TYPE_BINDING_BY_MRO_DEPTH: [f64; 5] = [0.50, 0.42, 0.36, 0.32, 0.30];
    pub const OWNER_MATCH: f64 = 0.20;
    pub const ARITY_COMPATIBLE: f64 = 0.10;
    pub const ARITY_INCOMPATIBLE: f64 = -0.15;
    pub const GLOBAL_QUALIFIED: f64 = 0.35;
    pub const GLOBAL_NAME: f64 = 0.10;
    pub const DYNAMIC_IMPORT_UNRESOLVED: f64 = 0.02;
    pub const UNLINKED_IMPORT_MULTIPLIER: f64 = 0.5;
}

/// `typeBindingWeightAtDepth` do oráculo — profundidades além da tabela
/// usam o último valor tabulado (decaimento "achatado" no fim).
pub fn type_binding_weight_at_depth(mro_depth: usize) -> f64 {
    let table = EvidenceWeights::TYPE_BINDING_BY_MRO_DEPTH;
    table
        .get(mro_depth)
        .copied()
        .unwrap_or_else(|| *table.last().unwrap())
}

/// `OriginForTieBreak` do oráculo — origem "onde foi encontrado" de um
/// candidato, usada TANTO como chave de peso (`origin_weight`) QUANTO como
/// chave de desempate (`origin_priority`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookupOrigin {
    Local,
    Import,
    Reexport,
    Namespace,
    Wildcard,
    GlobalQualified,
    GlobalName,
}

impl From<BindingOrigin> for LookupOrigin {
    fn from(o: BindingOrigin) -> Self {
        match o {
            BindingOrigin::Local => LookupOrigin::Local,
            BindingOrigin::Import => LookupOrigin::Import,
            BindingOrigin::Reexport => LookupOrigin::Reexport,
            BindingOrigin::Namespace => LookupOrigin::Namespace,
            BindingOrigin::Wildcard => LookupOrigin::Wildcard,
        }
    }
}

fn origin_weight(o: LookupOrigin) -> f64 {
    match o {
        LookupOrigin::Local => EvidenceWeights::LOCAL,
        LookupOrigin::Import => EvidenceWeights::IMPORT,
        LookupOrigin::Reexport => EvidenceWeights::REEXPORT,
        LookupOrigin::Namespace => EvidenceWeights::NAMESPACE,
        LookupOrigin::Wildcard => EvidenceWeights::WILDCARD,
        LookupOrigin::GlobalQualified => EvidenceWeights::GLOBAL_QUALIFIED,
        LookupOrigin::GlobalName => EvidenceWeights::GLOBAL_NAME,
    }
}

/// `true` para as 4 origens "derivadas de edge de import" — as únicas que o
/// `unlinked_import_multiplier` penaliza (ver docstring de
/// `EvidenceWeights::UNLINKED_IMPORT_MULTIPLIER` no oráculo: "Local" e as
/// duas origens globais NÃO são derivadas de um `ImportEdge`, então nunca
/// são penalizadas por este multiplicador).
fn is_edge_derived(o: LookupOrigin) -> bool {
    matches!(
        o,
        LookupOrigin::Import
            | LookupOrigin::Reexport
            | LookupOrigin::Namespace
            | LookupOrigin::Wildcard
    )
}

/// `ORIGIN_PRIORITY` do oráculo — menor vence o desempate.
pub fn origin_priority(o: LookupOrigin) -> u8 {
    match o {
        LookupOrigin::Local => 0,
        LookupOrigin::Import => 1,
        LookupOrigin::Reexport => 2,
        LookupOrigin::Namespace => 3,
        LookupOrigin::Wildcard => 4,
        LookupOrigin::GlobalQualified => 5,
        LookupOrigin::GlobalName => 6,
    }
}

/// `RawSignals` do oráculo — sinais brutos coletados por candidato, ANTES
/// da composição em confidence. `kind_match` (peso 0.0, só para
/// debuggability no oráculo) é deliberadamente omitido — nunca discrimina
/// nada, sua ausência não muda nenhum valor de confidence (ver docstring
/// de `EvidenceWeights` no oráculo: "Never discriminates").
#[derive(Clone, Copy, Debug, Default)]
pub struct RawSignals {
    pub origin: Option<LookupOrigin>,
    pub scope_chain_depth: Option<u32>,
    pub via_unlinked_import: bool,
    pub type_binding_mro_depth: Option<usize>,
    pub owner_match: bool,
    pub arity_verdict: Option<ArityCompat>,
    pub dynamic_unresolved: bool,
}

/// `composeEvidence` + `confidenceFromEvidence` do oráculo, fundidos numa
/// função pura só: soma aditiva de todo sinal presente, capada em `[0.0,
/// 1.0]` — achado Important de revisão: a versão anterior só capava o
/// teto (`sum.min(1.0)`); o oráculo (`evidence.ts:145-151`) capa nos DOIS
/// sentidos (`if (sum < 0) return 0;`). Com pesos negativos
/// (`scope_chain_per_depth` -0.02/hop, `arity_incompatible` -0.15), uma
/// soma negativa é matematicamente alcançável — sem o piso, a garantia
/// documentada desta função pública ("confidence sempre em [0,1]")
/// ficava quebrada, mesmo não afetando a aresta final hoje (que já
/// clampa em `resolve_lookup_fallback` na conversão pra `u8`).
pub fn compose_confidence(signals: &RawSignals) -> f64 {
    let mut sum = 0.0;
    if let Some(origin) = signals.origin {
        let mut w = origin_weight(origin);
        if signals.via_unlinked_import && is_edge_derived(origin) {
            w *= EvidenceWeights::UNLINKED_IMPORT_MULTIPLIER;
        }
        sum += w;
    }
    if let Some(depth) = signals.scope_chain_depth {
        sum += depth as f64 * EvidenceWeights::SCOPE_CHAIN_PER_DEPTH;
    }
    if let Some(mro_depth) = signals.type_binding_mro_depth {
        sum += type_binding_weight_at_depth(mro_depth);
    }
    if signals.owner_match {
        sum += EvidenceWeights::OWNER_MATCH;
    }
    if let Some(verdict) = signals.arity_verdict {
        sum += match verdict {
            ArityCompat::Compatible => EvidenceWeights::ARITY_COMPATIBLE,
            ArityCompat::Unknown => 0.0,
            ArityCompat::Incompatible => EvidenceWeights::ARITY_INCOMPATIBLE,
        };
    }
    if signals.dynamic_unresolved {
        sum += EvidenceWeights::DYNAMIC_IMPORT_UNRESOLVED;
    }
    sum.clamp(0.0, 1.0)
}

/// `TieBreakKey` do oráculo — informação lateral por candidato usada só
/// pela cascata de desempate (`compare_candidates`), nunca pela soma de
/// confidence em si.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TieBreakKey {
    pub scope_depth: u32,
    pub mro_depth: u32,
    pub origin: LookupOrigin,
}

impl Default for TieBreakKey {
    fn default() -> Self {
        TieBreakKey {
            scope_depth: 0,
            mro_depth: 0,
            origin: LookupOrigin::Local,
        }
    }
}

/// `CONFIDENCE_EPSILON` do oráculo.
const CONFIDENCE_EPSILON: f64 = 0.001;

/// Um candidato pronto pra ranquear — `def` é o índice GLOBAL do def (mesma
/// convenção flat de `heritage`/`dispatch`), substituindo `DefId`
/// (`string`) do oráculo: o desempate final por id precisa só de UMA ordem
/// TOTAL determinística, não especificamente de comparação lexicográfica
/// de string — comparação numérica de índice global cumpre exatamente o
/// mesmo papel (ver relatório da task).
#[derive(Clone, Copy, Debug)]
pub struct Candidate {
    pub def: u32,
    pub confidence: f64,
    pub tie_break: TieBreakKey,
}

/// `compareByConfidenceWithTiebreaks` do oráculo — cascata completa:
/// confidence DESC (com epsilon) → scope_depth ASC → mro_depth ASC →
/// origin_priority ASC → id ASC (determinístico, final).
pub fn compare_candidates(a: &Candidate, b: &Candidate) -> Ordering {
    let delta = b.confidence - a.confidence;
    if delta.abs() >= CONFIDENCE_EPSILON {
        return if delta < 0.0 {
            Ordering::Less
        } else {
            Ordering::Greater
        };
    }
    if a.tie_break.scope_depth != b.tie_break.scope_depth {
        return a.tie_break.scope_depth.cmp(&b.tie_break.scope_depth);
    }
    if a.tie_break.mro_depth != b.tie_break.mro_depth {
        return a.tie_break.mro_depth.cmp(&b.tie_break.mro_depth);
    }
    let po = origin_priority(a.tie_break.origin).cmp(&origin_priority(b.tie_break.origin));
    if po != Ordering::Equal {
        return po;
    }
    a.def.cmp(&b.def)
}

/// Ordena `candidates` pela cascata completa — `candidates[0]`, quando
/// não-vazio, é o vencedor determinístico (nunca suprimido por
/// ambiguidade — ver docstring do módulo).
pub fn rank_candidates(mut candidates: Vec<Candidate>) -> Vec<Candidate> {
    candidates.sort_by(compare_candidates);
    candidates
}

// ───────────────────────────── integração real ─────────────────────────────

pub const REASON_METHOD: &str = "scope-resolution: method";
pub const REASON_FIELD: &str = "scope-resolution: field";

/// Uma aresta CALLS/ACCESSES emitida por este resolvedor de fallback.
#[derive(Clone, Debug, PartialEq)]
pub struct LookupEdge {
    pub source: CallerId,
    pub target: u32,
    pub ty: EdgeType,
    pub confidence: u8,
    pub reason: &'static str,
}

/// Saída de `resolve_lookup_fallback`.
pub struct LookupOutput {
    pub edges: Vec<LookupEdge>,
}

struct CandidateState {
    signals: RawSignals,
    tie_break: TieBreakKey,
}

/// Traduz um `Binding` pra índice GLOBAL do def (mesma árvore de decisão de
/// `heritage::resolve_hit`/`free_calls::resolve_scope_hit`, duplicação
/// pequena e deliberada — mesmo padrão já registrado nesses dois módulos:
/// não vale mudar a assinatura de uma função já testada de outra task por
/// uma necessidade só desta).
fn resolve_binding_to_global(
    binding: &Binding,
    origin_file: usize,
    facts: &[FileFacts],
    offsets: &[u32],
    rel_path_index: &HashMap<&str, usize>,
) -> Option<u32> {
    match &binding.target {
        BindingTarget::Def(local_idx) => {
            facts[origin_file].defs.get(*local_idx)?;
            Some(offsets[origin_file] + *local_idx as u32)
        }
        BindingTarget::ImportedFrom { file, name } => {
            let &target_file = rel_path_index.get(file.as_str())?;
            let (local_idx, _) = facts[target_file]
                .defs
                .iter()
                .enumerate()
                .find(|(_, d)| &d.name == name)?;
            Some(offsets[target_file] + local_idx as u32)
        }
        BindingTarget::NamespaceOf(_) => None,
    }
}

/// Como `resolve_binding_to_global`, mas só devolve `Some` quando o def
/// resolvido é class-like (`scope_kind_for_label(label) ==
/// Some(ScopeKind::Class)`) — usado pelo Passo 2 (type-binding via
/// receiver), que precisa de um "dono" pra caminhar `[owner,
/// ...mro_for(owner)]`.
fn resolve_class_like_global(
    binding: &Binding,
    origin_file: usize,
    facts: &[FileFacts],
    offsets: &[u32],
    rel_path_index: &HashMap<&str, usize>,
    labels: &[NodeLabel],
) -> Option<u32> {
    let global = resolve_binding_to_global(binding, origin_file, facts, offsets, rel_path_index)?;
    if scope_kind_for_label(labels[global as usize]) == Some(ScopeKind::Class) {
        Some(global)
    } else {
        None
    }
}

/// Resolve todo `RefSite` (Call/Read/Write) de `facts` que ainda não está
/// em `handled` (a união de `receiver_calls`+`free_calls`, Tasks 9+10)
/// através do motor de evidência — ver docstring do módulo para o que os
/// Passos 1/2 realmente alcançam com o dado disponível.
pub fn resolve_lookup_fallback(
    facts: &[FileFacts],
    import_bindings: &[Vec<(StrId, Binding)>],
    dispatch_index: &DispatchIndex,
    handled: &HashSet<RefSiteId>,
    interner: &mut Interner,
) -> LookupOutput {
    let offsets = heritage::file_def_offsets(facts);
    let rel_path_index: HashMap<&str, usize> = facts
        .iter()
        .enumerate()
        .map(|(i, f)| (f.rel_path.as_str(), i))
        .collect();
    let labels: Vec<NodeLabel> = facts
        .iter()
        .flat_map(|f| f.defs.iter().map(|d| d.label))
        .collect();
    let empty_bindings: Vec<(StrId, Binding)> = Vec::new();
    let trees: Vec<_> = facts
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let bindings = import_bindings
                .get(i)
                .map(Vec::as_slice)
                .unwrap_or(&empty_bindings);
            heritage::build_tree_with_bindings(f, bindings, interner)
        })
        .collect();

    let mut edges = Vec::new();

    for (file_idx, f) in facts.iter().enumerate() {
        let tree = &trees[file_idx];
        for (ref_idx, site) in f.refs.iter().enumerate() {
            if !matches!(site.kind, RefKind::Call | RefKind::Read | RefKind::Write) {
                continue;
            }
            let id = RefSiteId {
                file: file_idx,
                ref_idx,
            };
            if handled.contains(&id) {
                continue;
            }

            let member_name = interner.intern(&site.name);
            let from_scope = tree.scope_at(site.start_byte);
            let mut per_candidate: HashMap<u32, CandidateState> = HashMap::new();

            // ── Passo 1: cadeia léxica pelo NOME do membro/chamada ──────
            if let LookupHit::Found { binding, depth, .. } = tree.lookup(from_scope, member_name) {
                if let Some(def_global) =
                    resolve_binding_to_global(&binding, file_idx, facts, &offsets, &rel_path_index)
                {
                    let origin: LookupOrigin = binding.origin.into();
                    let state = per_candidate
                        .entry(def_global)
                        .or_insert_with(|| CandidateState {
                            signals: RawSignals::default(),
                            tie_break: TieBreakKey::default(),
                        });
                    state.signals.origin = Some(origin);
                    state.signals.scope_chain_depth = Some(depth);
                    state.tie_break.scope_depth = depth;
                    state.tie_break.origin = origin;
                }
            }

            // ── Passo 2: type-binding via o 1º segmento do receiver ─────
            if let Some(receiver) = site.receiver.as_deref() {
                let head = receiver.split(['.', '(']).next().unwrap_or(receiver);
                if !head.is_empty() {
                    let head_id = interner.intern(head);
                    if let LookupHit::Found { binding, .. } = tree.lookup(from_scope, head_id) {
                        if let Some(owner_global) = resolve_class_like_global(
                            &binding,
                            file_idx,
                            facts,
                            &offsets,
                            &rel_path_index,
                            &labels,
                        ) {
                            let levels = std::iter::once(owner_global)
                                .chain(dispatch_index.mro_for(owner_global).iter().copied());
                            for (depth, level_owner) in levels.enumerate() {
                                if let dispatch::MemberLookup::Found(def_global) = dispatch_index
                                    .find_own_member(level_owner, member_name, site.arg_count)
                                {
                                    let arity_verdict = Some(dispatch::arity_compat(
                                        dispatch_index.arity_of(def_global),
                                        site.arg_count,
                                    ));
                                    let state =
                                        per_candidate.entry(def_global).or_insert_with(|| {
                                            CandidateState {
                                                signals: RawSignals::default(),
                                                tie_break: TieBreakKey::default(),
                                            }
                                        });
                                    let first_type_binding_hit =
                                        state.signals.type_binding_mro_depth.is_none();
                                    if first_type_binding_hit
                                        || depth < state.signals.type_binding_mro_depth.unwrap()
                                    {
                                        state.signals.type_binding_mro_depth = Some(depth);
                                        state.tie_break.mro_depth = depth as u32;
                                    }
                                    if depth == 0 {
                                        state.signals.owner_match = true;
                                    }
                                    state.signals.arity_verdict = arity_verdict;
                                    if first_type_binding_hit && state.signals.origin.is_none() {
                                        state.tie_break.origin = LookupOrigin::Import;
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if per_candidate.is_empty() {
                continue;
            }

            let candidates: Vec<Candidate> = per_candidate
                .into_iter()
                .map(|(def, state)| Candidate {
                    def,
                    confidence: compose_confidence(&state.signals),
                    tie_break: state.tie_break,
                })
                .collect();
            let ranked = rank_candidates(candidates);
            let winner = ranked[0];

            let caller =
                match tree.caller_anchor(from_scope, &f.defs, (site.start_byte, site.end_byte)) {
                    CallerAnchor::Def(local) => CallerId::Def(offsets[file_idx] + local as u32),
                    CallerAnchor::FileFallback => CallerId::File(file_idx),
                };
            let (ty, reason) = match site.kind {
                RefKind::Call => (EdgeType::Calls, REASON_METHOD),
                RefKind::Read | RefKind::Write => (EdgeType::Accesses, REASON_FIELD),
            };
            let confidence = (winner.confidence * 100.0).round().clamp(0.0, 100.0) as u8;
            edges.push(LookupEdge {
                source: caller,
                target: winner.def,
                ty,
                confidence,
                reason,
            });
        }
    }

    LookupOutput { edges }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::Lang;
    use crate::parse::extract_facts;
    use crate::resolve::heritage::resolve_heritage;

    // ─────────────────────── motor de evidência: pesos ─────────────────

    #[test]
    fn weights_match_oracle_exact_values() {
        assert_eq!(EvidenceWeights::LOCAL, 0.55);
        assert_eq!(EvidenceWeights::IMPORT, 0.45);
        assert_eq!(EvidenceWeights::REEXPORT, 0.40);
        assert_eq!(EvidenceWeights::NAMESPACE, 0.40);
        assert_eq!(EvidenceWeights::WILDCARD, 0.30);
        assert_eq!(EvidenceWeights::SCOPE_CHAIN_PER_DEPTH, -0.02);
        assert_eq!(
            EvidenceWeights::TYPE_BINDING_BY_MRO_DEPTH,
            [0.50, 0.42, 0.36, 0.32, 0.30]
        );
        assert_eq!(EvidenceWeights::OWNER_MATCH, 0.20);
        assert_eq!(EvidenceWeights::ARITY_COMPATIBLE, 0.10);
        assert_eq!(EvidenceWeights::ARITY_INCOMPATIBLE, -0.15);
        assert_eq!(EvidenceWeights::GLOBAL_QUALIFIED, 0.35);
        assert_eq!(EvidenceWeights::GLOBAL_NAME, 0.10);
        assert_eq!(EvidenceWeights::DYNAMIC_IMPORT_UNRESOLVED, 0.02);
        assert_eq!(EvidenceWeights::UNLINKED_IMPORT_MULTIPLIER, 0.5);
    }

    #[test]
    fn type_binding_weight_at_depth_uses_table_and_clamps_beyond_table() {
        assert_eq!(type_binding_weight_at_depth(0), 0.50);
        assert_eq!(type_binding_weight_at_depth(1), 0.42);
        assert_eq!(type_binding_weight_at_depth(2), 0.36);
        assert_eq!(type_binding_weight_at_depth(3), 0.32);
        assert_eq!(type_binding_weight_at_depth(4), 0.30);
        // Além da tabela: achata no último valor tabulado.
        assert_eq!(type_binding_weight_at_depth(5), 0.30);
        assert_eq!(type_binding_weight_at_depth(100), 0.30);
    }

    #[test]
    fn origin_priority_matches_oracle_ordering() {
        assert_eq!(origin_priority(LookupOrigin::Local), 0);
        assert_eq!(origin_priority(LookupOrigin::Import), 1);
        assert_eq!(origin_priority(LookupOrigin::Reexport), 2);
        assert_eq!(origin_priority(LookupOrigin::Namespace), 3);
        assert_eq!(origin_priority(LookupOrigin::Wildcard), 4);
        assert_eq!(origin_priority(LookupOrigin::GlobalQualified), 5);
        assert_eq!(origin_priority(LookupOrigin::GlobalName), 6);
    }

    // ───────────────────── motor de evidência: composição ──────────────

    #[test]
    fn compose_confidence_single_local_origin() {
        let signals = RawSignals {
            origin: Some(LookupOrigin::Local),
            ..Default::default()
        };
        assert_eq!(compose_confidence(&signals), 0.55);
    }

    #[test]
    fn compose_confidence_import_with_unlinked_multiplier_yields_exact_brief_example() {
        // Vetor literal do brief: candidato via import não vinculado =
        // 0.45 × 0.5 = 0.225.
        let signals = RawSignals {
            origin: Some(LookupOrigin::Import),
            via_unlinked_import: true,
            ..Default::default()
        };
        assert_eq!(compose_confidence(&signals), 0.225);
    }

    #[test]
    fn compose_confidence_unlinked_multiplier_does_not_apply_to_local_origin() {
        // "Local" nunca é derivado de um ImportEdge — o multiplicador não
        // se aplica, mesmo que (por engano do caller) via_unlinked_import
        // venha true.
        let signals = RawSignals {
            origin: Some(LookupOrigin::Local),
            via_unlinked_import: true,
            ..Default::default()
        };
        assert_eq!(compose_confidence(&signals), 0.55);
    }

    #[test]
    fn compose_confidence_sums_multiple_signals_and_caps_at_one() {
        let signals = RawSignals {
            origin: Some(LookupOrigin::Local),            // 0.55
            type_binding_mro_depth: Some(0),              // 0.50
            owner_match: true,                            // 0.20
            arity_verdict: Some(ArityCompat::Compatible), // 0.10
            ..Default::default()
        };
        // 0.55 + 0.50 + 0.20 + 0.10 = 1.35 -> capado em 1.0.
        assert_eq!(compose_confidence(&signals), 1.0);
    }

    #[test]
    fn compose_confidence_scope_chain_depth_deducts_per_hop() {
        let signals = RawSignals {
            origin: Some(LookupOrigin::Local),
            scope_chain_depth: Some(3),
            ..Default::default()
        };
        // 0.55 - 3*0.02 = 0.49.
        let got = compose_confidence(&signals);
        assert!((got - 0.49).abs() < 1e-9, "got {got}");
    }

    #[test]
    fn compose_confidence_arity_incompatible_penalizes() {
        let signals = RawSignals {
            type_binding_mro_depth: Some(0),                // 0.50
            arity_verdict: Some(ArityCompat::Incompatible), // -0.15
            ..Default::default()
        };
        let got = compose_confidence(&signals);
        assert!((got - 0.35).abs() < 1e-9, "got {got}");
    }

    #[test]
    fn compose_confidence_dynamic_unresolved_adds_flat_bonus() {
        let signals = RawSignals {
            dynamic_unresolved: true,
            ..Default::default()
        };
        assert_eq!(compose_confidence(&signals), 0.02);
    }

    #[test]
    fn compose_confidence_clamps_negative_sum_to_zero_floor() {
        // Achado Important da revisão: `evidence.ts:145-151` do oráculo
        // capa em [0,1] nos DOIS sentidos (`if (sum < 0) return 0;`) --
        // a versão anterior só capava o teto (`sum.min(1.0)`). Com pesos
        // negativos (`scope_chain_per_depth` -0.02/hop,
        // `arity_incompatible` -0.15) uma soma negativa é alcançável:
        // aqui, só `arity_incompatible` (-0.15) sem nenhum `origin` que a
        // compense.
        let signals = RawSignals {
            arity_verdict: Some(ArityCompat::Incompatible),
            ..Default::default()
        };
        assert_eq!(compose_confidence(&signals), 0.0);
    }

    // ─────────────────────── motor de evidência: tie-break ─────────────

    fn candidate(def: u32, confidence: f64, tie_break: TieBreakKey) -> Candidate {
        Candidate {
            def,
            confidence,
            tie_break,
        }
    }

    #[test]
    fn compare_candidates_confidence_desc_wins_outside_epsilon() {
        let a = candidate(1, 0.90, TieBreakKey::default());
        let b = candidate(2, 0.10, TieBreakKey::default());
        assert_eq!(compare_candidates(&a, &b), Ordering::Less); // a vence
        assert_eq!(compare_candidates(&b, &a), Ordering::Greater);
    }

    #[test]
    fn compare_candidates_within_epsilon_falls_to_scope_depth_asc() {
        let a = candidate(
            1,
            0.5000,
            TieBreakKey {
                scope_depth: 2,
                ..TieBreakKey::default()
            },
        );
        let b = candidate(
            2,
            0.5005, // dentro do epsilon (0.001) de 0.5000
            TieBreakKey {
                scope_depth: 0,
                ..TieBreakKey::default()
            },
        );
        // b tem scope_depth menor (mais perto) -> b vence.
        assert_eq!(compare_candidates(&a, &b), Ordering::Greater);
    }

    #[test]
    fn compare_candidates_falls_to_mro_depth_then_origin_then_id() {
        // Mesma confidence, mesmo scope_depth, mro_depth diferente -> ASC vence.
        let a = candidate(
            5,
            0.5,
            TieBreakKey {
                mro_depth: 1,
                ..TieBreakKey::default()
            },
        );
        let b = candidate(
            5,
            0.5,
            TieBreakKey {
                mro_depth: 0,
                ..TieBreakKey::default()
            },
        );
        assert_eq!(compare_candidates(&a, &b), Ordering::Greater);

        // Mesma confidence/scope/mro, origin diferente -> ORIGIN_PRIORITY ASC.
        let c = candidate(
            5,
            0.5,
            TieBreakKey {
                origin: LookupOrigin::Wildcard,
                ..TieBreakKey::default()
            },
        );
        let d = candidate(
            5,
            0.5,
            TieBreakKey {
                origin: LookupOrigin::Local,
                ..TieBreakKey::default()
            },
        );
        assert_eq!(compare_candidates(&c, &d), Ordering::Greater);

        // Tudo igual, só o id difere -> id ASC, determinístico.
        let e = candidate(9, 0.5, TieBreakKey::default());
        let f = candidate(3, 0.5, TieBreakKey::default());
        assert_eq!(compare_candidates(&e, &f), Ordering::Greater);
    }

    #[test]
    fn rank_candidates_orders_full_cascade_deterministically() {
        let candidates = vec![
            candidate(1, 0.10, TieBreakKey::default()),
            candidate(2, 0.90, TieBreakKey::default()),
            candidate(3, 0.50, TieBreakKey::default()),
        ];
        let ranked = rank_candidates(candidates);
        let ids: Vec<u32> = ranked.iter().map(|c| c.def).collect();
        assert_eq!(ids, vec![2, 3, 1]);
    }

    // ───────────────────────── integração real ──────────────────────────

    fn facts(lang: Lang, src: &str) -> FileFacts {
        let mut parser = tree_sitter::Parser::new();
        extract_facts(&mut parser, lang, "test-file", src)
    }

    fn idx_of(f: &FileFacts, name: &str) -> usize {
        f.defs
            .iter()
            .position(|d| d.name == name)
            .unwrap_or_else(|| panic!("def '{name}' não encontrada em {}", f.rel_path))
    }

    #[test]
    fn unresolved_receiver_site_with_no_candidates_produces_no_edge() {
        let f = facts(
            Lang::Python,
            "class Greeter:\n    def run(self, param):\n        param.mystery()\n",
        );
        let files = [f];
        let mut interner = Interner::new();
        let import_bindings = vec![Vec::new()];
        let heritage = resolve_heritage(&files, &import_bindings, &mut interner);
        let dispatch_index = DispatchIndex::build(&files, &heritage, &mut interner);
        let out = resolve_lookup_fallback(
            &files,
            &import_bindings,
            &dispatch_index,
            &HashSet::new(),
            &mut interner,
        );
        // Nenhum candidato em Passo 1 (nada lexicamente visível chamado
        // "mystery") nem Passo 2 ("param" não resolve a nenhuma classe) ->
        // ausência total de sinal, nenhuma aresta fabricada.
        assert!(out.edges.is_empty());
    }

    #[test]
    fn unhandled_call_site_falls_back_to_lexically_visible_function_with_scope_resolution_reason() {
        // "helper" é uma função livre visível lexicamente; o site
        // "obj.helper()" tem receiver (não seria tentado pela Task 10,
        // que só cobre free-calls) e nenhum dos 8 casos da Task 9 o
        // resolveria (não construímos receiver_calls aqui — simulamos
        // diretamente um `handled` vazio, como se nenhum pass anterior
        // tivesse marcado o site). Passo 1 (cadeia léxica pelo NOME
        // "helper") deve achá-lo.
        let f = facts(
            Lang::Python,
            "def helper():\n    pass\n\nclass Greeter:\n    def run(self, obj):\n        obj.helper()\n",
        );
        let helper_idx = idx_of(&f, "helper") as u32;
        let files = [f];
        let mut interner = Interner::new();
        let import_bindings = vec![Vec::new()];
        let heritage = resolve_heritage(&files, &import_bindings, &mut interner);
        let dispatch_index = DispatchIndex::build(&files, &heritage, &mut interner);
        let out = resolve_lookup_fallback(
            &files,
            &import_bindings,
            &dispatch_index,
            &HashSet::new(),
            &mut interner,
        );

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, helper_idx);
        assert_eq!(e.ty, EdgeType::Calls);
        assert_eq!(e.reason, "scope-resolution: method");
    }

    #[test]
    fn unhandled_read_site_uses_field_reason() {
        // Mesma mecânica do teste anterior, mas via ACCESSES Read.
        // "counter" é um atributo de classe (Property) declarado no corpo
        // de `Greeter` -- vive no escopo de CLASSE de `Greeter`, ancestral
        // lexical do escopo de função de `run`, então a cadeia léxica do
        // Passo 1 o alcança subindo 1 nível a partir de `run`, mesmo o
        // receiver ("obj") não tendo nenhuma relação com essa classe.
        let f = facts(
            Lang::Python,
            "class Greeter:\n    counter = 0\n\n    def run(self, obj):\n        return obj.counter\n",
        );
        let counter_idx = idx_of(&f, "counter") as u32;
        let files = [f];
        let mut interner = Interner::new();
        let import_bindings = vec![Vec::new()];
        let heritage = resolve_heritage(&files, &import_bindings, &mut interner);
        let dispatch_index = DispatchIndex::build(&files, &heritage, &mut interner);
        let out = resolve_lookup_fallback(
            &files,
            &import_bindings,
            &dispatch_index,
            &HashSet::new(),
            &mut interner,
        );

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, counter_idx);
        assert_eq!(e.ty, EdgeType::Accesses);
        assert_eq!(e.reason, "scope-resolution: field");
    }

    #[test]
    fn multi_segment_receiver_resolves_via_type_binding_mro_walk() {
        // "Dog.owner.bark()" tem 3 segmentos -> nenhum dos 8 casos da Task
        // 9 sequer TENTA resolver (caso 1/3 excluem qualquer receiver com
        // ponto por gate) — mas o 1º segmento ("Dog") resolve a uma classe
        // local com um método "bark" próprio. Passo 2 deve achar via MRO
        // walk (mro_for(Dog) vazio -> só o nível 0, o próprio Dog).
        let f = facts(
            Lang::Python,
            "class Dog:\n    def bark(self):\n        pass\n\nclass Handler:\n    def process(self):\n        Dog.owner.bark()\n",
        );
        let bark_idx = idx_of(&f, "bark") as u32;
        let files = [f];
        let mut interner = Interner::new();
        let import_bindings = vec![Vec::new()];
        let heritage = resolve_heritage(&files, &import_bindings, &mut interner);
        let dispatch_index = DispatchIndex::build(&files, &heritage, &mut interner);
        let out = resolve_lookup_fallback(
            &files,
            &import_bindings,
            &dispatch_index,
            &HashSet::new(),
            &mut interner,
        );

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, bark_idx);
        assert_eq!(e.ty, EdgeType::Calls);
        assert_eq!(e.reason, "scope-resolution: method");
        // Confidence > 0 vindo só do sinal type-binding (+ eventual
        // aridade) -- não deveria ser 0/vazio.
        assert!(e.confidence > 0);
    }
}
