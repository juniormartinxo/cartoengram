//! Pass 2 (SP3 Task 10): `resolve_free_calls` — resolve `RefSite{Call}`
//! SEM receiver (`foo()`, chamadas livres) que ainda não estão em `handled`
//! (o `HashSet<RefSiteId>` produzido pela Task 9, `resolve::
//! receiver_calls`) — segundo pass da cadeia de emissão (contrato I1:
//! heranças pre-emit → receiver-bound (Task 9) → **free-call (esta task)**
//! → lookup genérico (Task 11) → imports).
//!
//! ## Investigação: `new X()` TS/JS não gerava NENHUM `RefSite`
//!
//! Confirmado empiricamente ANTES de implementar (probe descartável,
//! `to_sexp()` de `new Foo(1, 2); new ns.Bar(); new Foo<T>(1);` nas
//! gramáticas reais TS e JS): `new_expression` tem campos `constructor:`
//! (um `identifier` simples no caso comum, ou um `member_expression` no
//! caso composto `new ns.Bar()`) e `arguments:` — e a query tree-sitter de
//! `languages.rs` (Tasks 1-9) só capturava `call_expression`, NUNCA
//! `new_expression`. Ou seja: não era "falta resolver o construtor", era
//! que o site nem existia ainda nos fatos capturados — `f.refs` ficava
//! vazio pra `new Foo()`.
//!
//! Extensão ADITIVA e barata implementada (mesmo espírito do fix de
//! `ImplBlock` da Task 8): `(new_expression constructor: (identifier)
//! @call.name)` adicionada a `TS_QUERY`/`JS_QUERY` (reaproveita a MESMA
//! capture `@call.name`/`cap_call` — nenhuma capture nova registrada em
//! `build_bundle`); `parse.rs::call_site_context` estendido para tratar o
//! pai `new_expression` como mais um free call (sem receiver, mas COM
//! aridade real via o próprio campo `arguments` do `new_expression` —
//! antes desta extensão, `receiver`/`arg_count` teriam virado `(None,
//! None)`, perdendo a aridade). Só casa `constructor:` SIMPLES (um
//! `identifier`) — `new ns.Bar()` (composto, `member_expression`) não gera
//! `RefSite::Call` (mesmo YAGNI dos casos 1/5 de `receiver_calls.rs`, sem
//! vetor de teste pedindo isso). Rust nunca precisa disso (`X::new()` já
//! tem receiver via `scoped_identifier`, resolvido pela Task 9); Python
//! `X()` já era capturado normalmente como `call_expression` (Python não
//! tem sintaxe de construtor dedicada).
//!
//! Efeito colateral esperado e ACEITO: qualquer `new X()` pré-existente no
//! corpus agora também produz um `RefSite::Call`, o que faz o pass SP1
//! (`build.rs`, tier-1 same-file, ainda ativo — a substituição pela
//! pipeline SP3 só acontece na Task 12) enxergar mais uma aresta CALLS
//! quando o alvo é same-file — por isso a fixture golden
//! (`crates/ingest/tests/golden/edges.jsonl`, que já tinha `new App()` em
//! `app.js`) precisou ser regenerada (`UPDATE_GOLDEN=1`) para incluir
//! `boot@11 -> App@1`, único diff.
//!
//! ## `constructorCallTargetsClass` — por que NÃO precisa de caso especial
//!
//! O oráculo trata "forma construtora" como um caso à parte, mas aqui ela
//! emerge de graça do scope-chain genérico (`try_scope_chain`, ver
//! abaixo): resolvendo o NOME chamado (`Foo` em `new Foo()`, ou `X` em
//! `X()` Python) via `ScopeTree::lookup` **sem filtrar por label** (ao
//! contrário do caso 3 — `try_static_class` — de `receiver_calls.rs`, que
//! FILTRA por class-like porque ali o "nome" é um RECEIVER, que só faz
//! sentido se for classe) — se o binding resolvido apontar pra uma
//! `Class`/`Struct`/`Interface`/`Enum`/`Trait`, a aresta CALLS já aponta
//! pra ELA mesma (não pra um "construtor" sintetizado), exatamente o
//! comportamento `constructorCallTargetsClass`. Zero código extra: é a
//! MESMA resolução genérica que atende chamadas de função comuns.
//!
//! ## Ordem dos 3 sub-mecanismos por site
//!
//! 1. **`try_scope_chain`** — `ScopeTree::lookup` do nome chamado a partir
//!    do escopo do site; SEM filtro de label (cobre função comum E
//!    "forma construtora", ver acima). `reason`: `BindingOrigin::Local` ⇒
//!    `"local-call"`; `Import`/`Namespace`/`Reexport`/`Wildcard` ⇒
//!    `"import-resolved"` (mesma convenção de origem-decide-reason da
//!    Task 9, mas com os literais PRÓPRIOS desta task — `"local-call"`,
//!    não `"global"` — confirmados pela tabela de confidences do design
//!    doc, §5.4: "CALLS via passes (receiver-bound, free-call, super) |
//!    0.85 | `global` / `import-resolved` / `local-call`" — exatamente 3
//!    reasons compartilhados pela família Task9+Task10, nenhum novo).
//! 2. **`try_implicit_this`** — só tentado se (1) não achou nada.
//!    `dispatch::owner_of_range` acha a classe ENVOLVENTE do site (mesmo
//!    mecanismo do caso 6/`try_self_this` de `receiver_calls.rs`, mas sem
//!    exigir texto `self`/`this` — aqui o "receiver implícito" é a
//!    ausência total de receiver dentro de um corpo de método) e
//!    `DispatchIndex::find_member` (self + MRO, sombreamento) procura o
//!    nome chamado como se fosse `self.nome()`/`this.nome()`. Único jeito
//!    de este sub-caso divergir de (1): o nome NÃO está diretamente
//!    vinculado no escopo da classe do site (ex.: método HERDADO de uma
//!    classe ancestral — `build_tree_with_bindings` só registra os
//!    PRÓPRIOS `DefFact`s de um arquivo no escopo que os envolve, nunca os
//!    de uma classe ancestral) — só MRO alcança. `reason` sempre
//!    `"local-call"` (convenção "self/this sintetizado ⇒ Local",
//!    idêntica à Task 9). Ambíguo ⇒ suprime (sem aresta), mas o site
//!    ainda fica `handled` (ver seção dedicada abaixo).
//! 3. **`try_global_fallback`** — só tentado se (1) e (2) não acharam
//!    nada; gated por linguagem (`Lang::JavaScript`/`Lang::Rust` SOMENTE —
//!    Python/TypeScript/Tsx NUNCA, confirmado na tabela §5.5 do design
//!    doc: "global free-call fallback | não | não | **sim** | **sim**").
//!    Busca o nome chamado em TODOS os defs do workspace (índice
//!    `by_name`, sem filtro de label — mesma postura de (1): não
//!    restringe por tipo, deixa a ambiguidade real decidir), por
//!    exatidão de nome. Exatamente 1 candidato ⇒ resolve (`reason:
//!    "global"` — reaproveita o MESMO literal/constante de
//!    `receiver_calls::REASON_GLOBAL`, não um 4º reason nunca mencionado
//!    na tabela); >1 candidato ⇒ suprime (ambíguo).
//!
//! Nenhum dos 3 sub-mecanismos filtra candidatos por `NodeLabel` — decisão
//! deliberada e uniforme (YAGNI): tanto `try_scope_chain` quanto
//! `try_global_fallback` deixam qualquer def (função, classe, struct,
//! variável...) ser candidato, e é exatamente essa ausência de filtro que
//! faz `constructorCallTargetsClass` emergir de graça em (1).
//!
//! ## `handled` — marca INCONDICIONALMENTE pós-tentativa (contrato I2,
//! exceção Task 10 — DIFERENTE da Task 9)
//!
//! Ao contrário de `receiver_calls::resolve_receiver_calls` (que só marca
//! `handled` quando ≥1 aresta é emitida OU o site é ambíguo — um site
//! "não reconhecido por nenhum dos 8 casos" fica DE FORA, disponível pros
//! passes seguintes), esta pass marca `handled` para TODO site que
//! processa, mesmo quando os 3 sub-mecanismos falham por completo (0
//! arestas, não ambíguo — simplesmente NotFound em tudo). Esta é a
//! exceção "free-call marca pós-tentativa incondicional" citada
//! explicitamente no plano SP3 (linha do invariante I2) — motivo: um
//! free-call site sem receiver que não resolveu aqui não deveria ser
//! RETENTADO pela Task 11 (resolvedor genérico de fallback), que — ao
//! contrário deste pass — NUNCA "desiste" (sempre produz um vencedor via
//! desempate determinístico por id, mesma razão documentada em
//! `receiver_calls.rs` pra por que um site AMBÍGUO precisa ficar
//! `handled`). Se este pass deixasse um free-call NotFound fora de
//! `handled`, a Task 11 o reprocessaria e inventaria um vencedor
//! arbitrário — o mesmo bug de fundo, só que pra um universo de sites
//! maior (aqui, TODO NotFound, não só os ambíguos).
//!
//! ## `handled_in`/`handled` de saída — UNIÃO, não filtro isolado
//!
//! `resolve_free_calls` recebe `handled_in: &HashSet<RefSiteId>` (a saída
//! da Task 9) e devolve, em `FreeCallsOutput::handled`, a UNIÃO de
//! `handled_in` + os sites que esta pass processou. Note que, por
//! construção, a INTERSEÇÃO entre "sites que a Task 9 processa" (só
//! `site.receiver.is_some()`) e "sites que esta pass processa" (só
//! `site.receiver.is_none()`) é sempre VAZIA — então, hoje, filtrar por
//! `handled_in` nunca de fato pula nenhum site na prática (testado mesmo
//! assim, `site_already_handled_by_previous_pass_is_skipped_and_preserved`,
//! porque é um contrato explícito do plano, não uma consequência
//! acidental). A razão de existir: a Task 11 precisa de UM `HashSet`
//! consolidado cobrindo heranças + receiver-bound + free-call — devolver a
//! união aqui poupa a Task 11 de ter que mesclar múltiplos `handled` de
//! passes anteriores ela mesma.
//!
//! ## Reaproveitamento (YAGNI — não reimplementa nada da Task 7/8/9)
//!
//! `RefSiteId`/`CallerId`/`CALLS_CONFIDENCE`/`REASON_GLOBAL`/
//! `REASON_IMPORT_RESOLVED` vêm de `receiver_calls` (não redefinidos);
//! `heritage::build_tree_with_bindings`/`heritage::file_def_offsets`
//! (mesmo `ScopeTree` + bindings de qualquer pass anterior);
//! `dispatch::owner_of_range`/`DispatchIndex::find_member` (Task 8/9, sem
//! nenhuma variante nova). Rust `X::new()` (via receiver `scoped_
//! identifier`) NÃO é tocado aqui — já é resolvido pela Task 9 (caso 3,
//! estático) porque tem receiver; reimplementá-lo aqui seria duplicação,
//! não extensão (YAGNI, ver brief).

use crate::languages::Lang;
use crate::parse::{FileFacts, RefKind};
use crate::resolve::dispatch::{self, DispatchIndex, MemberLookup};
use crate::resolve::heritage;
use crate::resolve::receiver_calls::{
    CALLS_CONFIDENCE, CallerId, REASON_GLOBAL, REASON_IMPORT_RESOLVED, RefSiteId,
};
use crate::scopes::{
    Binding, BindingOrigin, BindingTarget, CallerAnchor, LookupHit, ScopeId, ScopeTree,
};
use cartoengram_graph::{EdgeType, Interner, StrId};
use hashbrown::{HashMap, HashSet};

/// Reason exclusivo desta task (distinto do `REASON_GLOBAL` de
/// `receiver_calls` — mesma "família" de 3 literais fixos da tabela de
/// confidences do design doc, mas `"local-call"` é usado APENAS pelo
/// scope-chain/implicit-this same-file desta pass, nunca pelos 8 casos da
/// Task 9).
pub const REASON_LOCAL_CALL: &str = "local-call";

/// Uma aresta CALLS resolvida por este pass — sempre `EdgeType::Calls`
/// (free calls nunca geram ACCESSES: só sites `RefKind::Call` chegam
/// aqui).
#[derive(Clone, Debug, PartialEq)]
pub struct FreeCallEdge {
    pub source: CallerId,
    /// Índice GLOBAL do def-alvo (mesma convenção flat de
    /// `heritage::ResolvedEdge`/`receiver_calls::ReceiverEdge`).
    pub target: u32,
    pub ty: EdgeType,
    pub confidence: u8,
    pub reason: &'static str,
}

/// Saída de `resolve_free_calls`.
pub struct FreeCallsOutput {
    pub edges: Vec<FreeCallEdge>,
    /// UNIÃO de `handled_in` (recebido, tipicamente a saída da Task 9) com
    /// os sites que esta pass processou — ver docstring do módulo pra por
    /// que é uma união, não só os sites novos.
    pub handled: HashSet<RefSiteId>,
    /// Sites suprimidos por ambiguidade (implicit-this via
    /// `MemberLookup::Ambiguous`, OU fallback global com >1 candidato) —
    /// exposto para o report da Task 12, mesma convenção de
    /// `receiver_calls::ReceiverCallsOutput::ambiguous_count`.
    pub ambiguous_count: u32,
}

fn make_edge(caller: CallerId, target: u32, reason: &'static str) -> FreeCallEdge {
    FreeCallEdge {
        source: caller,
        target,
        ty: EdgeType::Calls,
        confidence: CALLS_CONFIDENCE,
        reason,
    }
}

/// Resultado de `resolve_site` — um free-call site nunca gera mais de 1
/// aresta (sem fan-out, ao contrário do caso de interface-dispatch da
/// Task 9).
enum Verdict {
    NotHandled,
    Ambiguous,
    Resolved(FreeCallEdge),
}

/// Igual a `receiver_calls::resolve_class_binding`/`heritage::resolve_hit`
/// no formato geral (traduz um `LookupHit` pra índice global do def), mas
/// SEM o filtro "class-like" de `resolve_class_binding` (aqui QUALQUER
/// label é candidato válido — ver docstring do módulo, seção
/// `constructorCallTargetsClass`) e retornando `BindingOrigin` (que
/// `heritage::resolve_hit` não devolve). Duplicação pequena e deliberada
/// (mesmo padrão já registrado em `receiver_calls.rs`: "não vale mudar a
/// assinatura de uma função já testada de outra task por uma necessidade
/// só desta task").
struct ScopeHit {
    global: u32,
    origin: BindingOrigin,
}

fn resolve_scope_hit(
    hit: LookupHit,
    origin_file: usize,
    facts: &[FileFacts],
    offsets: &[u32],
    rel_path_index: &HashMap<&str, usize>,
) -> Option<ScopeHit> {
    let LookupHit::Found { binding, .. } = hit else {
        return None;
    };
    let origin = binding.origin;
    let global = match binding.target {
        BindingTarget::Def(local_idx) => {
            facts[origin_file].defs.get(local_idx)?;
            offsets[origin_file] + local_idx as u32
        }
        BindingTarget::ImportedFrom { file, name } => {
            let &target_file = rel_path_index.get(file.as_str())?;
            let (local_idx, _) = facts[target_file]
                .defs
                .iter()
                .enumerate()
                .find(|(_, d)| d.name == name)?;
            offsets[target_file] + local_idx as u32
        }
        BindingTarget::NamespaceOf(_) => return None,
    };
    Some(ScopeHit { global, origin })
}

/// Contexto somente-leitura de um free-call site, montado uma vez por
/// site — mesmo padrão de `receiver_calls::SiteCtx`.
struct FreeCallCtx<'a> {
    facts: &'a [FileFacts],
    offsets: &'a [u32],
    rel_path_index: &'a HashMap<&'a str, usize>,
    f: &'a FileFacts,
    file_idx: usize,
    site: &'a crate::parse::RefSite,
    caller: CallerId,
    from_scope: ScopeId,
    tree: &'a ScopeTree,
    name_id: StrId,
    arity: Option<u8>,
    dispatch_index: &'a DispatchIndex,
    by_name: &'a HashMap<StrId, Vec<u32>>,
}

// ─── sub-mecanismo 1: scope-chain (cobre constructorCallTargetsClass) ──

fn try_scope_chain(ctx: &FreeCallCtx) -> Option<FreeCallEdge> {
    let hit = ctx.tree.lookup(ctx.from_scope, ctx.name_id);
    let resolved = resolve_scope_hit(
        hit,
        ctx.file_idx,
        ctx.facts,
        ctx.offsets,
        ctx.rel_path_index,
    )?;
    let reason = match resolved.origin {
        BindingOrigin::Local => REASON_LOCAL_CALL,
        BindingOrigin::Import
        | BindingOrigin::Namespace
        | BindingOrigin::Reexport
        | BindingOrigin::Wildcard => REASON_IMPORT_RESOLVED,
    };
    Some(make_edge(ctx.caller, resolved.global, reason))
}

// ─── sub-mecanismo 2: implicit-this (self/this sintetizado, MRO) ───────

fn try_implicit_this(ctx: &FreeCallCtx) -> Option<Verdict> {
    let owner_local =
        dispatch::owner_of_range(ctx.f, ctx.site.start_byte, ctx.site.end_byte, None)?;
    let owner_global = ctx.offsets[ctx.file_idx] + owner_local as u32;
    match ctx
        .dispatch_index
        .find_member(owner_global, ctx.name_id, ctx.arity)
    {
        MemberLookup::NotFound => None,
        MemberLookup::Ambiguous => Some(Verdict::Ambiguous),
        MemberLookup::Found(target) => Some(Verdict::Resolved(make_edge(
            ctx.caller,
            target,
            REASON_LOCAL_CALL,
        ))),
    }
}

// ─── sub-mecanismo 3: fallback global (nome único, gated JS/Rust) ──────

fn try_global_fallback(ctx: &FreeCallCtx) -> Option<Verdict> {
    if !matches!(ctx.f.lang, Lang::JavaScript | Lang::Rust) {
        return None;
    }
    let candidates = ctx.by_name.get(&ctx.name_id)?;
    match candidates.as_slice() {
        // Defensivo: `by_name` nunca guarda uma chave com Vec vazio (só
        // insere ao achar um def) — mas `None` é a resposta segura.
        [] => None,
        [only] => Some(Verdict::Resolved(make_edge(
            ctx.caller,
            *only,
            REASON_GLOBAL,
        ))),
        _ => Some(Verdict::Ambiguous),
    }
}

fn resolve_site(ctx: &FreeCallCtx) -> Verdict {
    if let Some(edge) = try_scope_chain(ctx) {
        return Verdict::Resolved(edge);
    }
    if let Some(v) = try_implicit_this(ctx) {
        return v;
    }
    if let Some(v) = try_global_fallback(ctx) {
        return v;
    }
    Verdict::NotHandled
}

/// Resolve todos os `RefSite{Call}` SEM receiver de `facts` que ainda não
/// estão em `handled_in` (a saída de `receiver_calls::
/// resolve_receiver_calls`, Task 9) — ver docstring do módulo para os 3
/// sub-mecanismos e a semântica de `handled` (união, marcação
/// incondicional pós-tentativa). `import_bindings` deve vir de
/// `imports::finalize::ImportGraphOutput::module_bindings`;
/// `dispatch_index` de `resolve::dispatch::DispatchIndex::build` — mesma
/// convenção de todas as fases SP3 anteriores (mesmo `facts`/`interner`).
pub fn resolve_free_calls(
    facts: &[FileFacts],
    import_bindings: &[Vec<(StrId, Binding)>],
    dispatch_index: &DispatchIndex,
    handled_in: &HashSet<RefSiteId>,
    interner: &mut Interner,
) -> FreeCallsOutput {
    let offsets = heritage::file_def_offsets(facts);
    let rel_path_index: HashMap<&str, usize> = facts
        .iter()
        .enumerate()
        .map(|(i, f)| (f.rel_path.as_str(), i))
        .collect();

    // Índice nome-interned -> defs GLOBAIS com esse nome, em TODOS os
    // arquivos (usado só pelo fallback global, sub-mecanismo 3) — sem
    // filtro de label (ver docstring do módulo).
    let mut by_name: HashMap<StrId, Vec<u32>> = HashMap::new();
    for (file_idx, f) in facts.iter().enumerate() {
        for (local_idx, d) in f.defs.iter().enumerate() {
            let id = interner.intern(&d.name);
            by_name
                .entry(id)
                .or_default()
                .push(offsets[file_idx] + local_idx as u32);
        }
    }

    let empty_bindings: Vec<(StrId, Binding)> = Vec::new();
    let trees: Vec<ScopeTree> = facts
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
    let mut handled = handled_in.clone();
    let mut ambiguous_count = 0u32;

    for (file_idx, f) in facts.iter().enumerate() {
        let tree = &trees[file_idx];
        for (ref_idx, site) in f.refs.iter().enumerate() {
            if site.receiver.is_some() || !matches!(site.kind, RefKind::Call) {
                continue;
            }
            let id = RefSiteId {
                file: file_idx,
                ref_idx,
            };
            if handled.contains(&id) {
                continue;
            }

            let from_scope = tree.scope_at(site.start_byte);
            let caller =
                match tree.caller_anchor(from_scope, &f.defs, (site.start_byte, site.end_byte)) {
                    CallerAnchor::Def(local) => CallerId::Def(offsets[file_idx] + local as u32),
                    CallerAnchor::FileFallback => CallerId::File(file_idx),
                };
            let name_id = interner.intern(&site.name);

            let ctx = FreeCallCtx {
                facts,
                offsets: &offsets,
                rel_path_index: &rel_path_index,
                f,
                file_idx,
                site,
                caller,
                from_scope,
                tree,
                name_id,
                arity: site.arg_count,
                dispatch_index,
                by_name: &by_name,
            };

            let verdict = resolve_site(&ctx);
            // Marca handled INCONDICIONALMENTE, pós-tentativa — ver
            // docstring do módulo (exceção Task 10, diferente da Task 9).
            handled.insert(id);
            match verdict {
                Verdict::NotHandled => {}
                Verdict::Ambiguous => ambiguous_count += 1,
                Verdict::Resolved(edge) => edges.push(edge),
            }
        }
    }

    FreeCallsOutput {
        edges,
        handled,
        ambiguous_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::Lang;
    use crate::parse::extract_facts;
    use crate::resolve::heritage::resolve_heritage;

    fn facts(lang: Lang, src: &str) -> FileFacts {
        let mut parser = tree_sitter::Parser::new();
        extract_facts(&mut parser, lang, "test-file", src)
    }

    fn facts_named(lang: Lang, rel_path: &str, src: &str) -> FileFacts {
        let mut parser = tree_sitter::Parser::new();
        extract_facts(&mut parser, lang, rel_path, src)
    }

    fn idx_of(f: &FileFacts, name: &str) -> usize {
        f.defs
            .iter()
            .position(|d| d.name == name)
            .unwrap_or_else(|| panic!("def '{name}' não encontrada em {}", f.rel_path))
    }

    fn resolve_single_file(f: FileFacts) -> FreeCallsOutput {
        resolve_single_file_with_handled(f, HashSet::new())
    }

    fn resolve_single_file_with_handled(
        f: FileFacts,
        handled_in: HashSet<RefSiteId>,
    ) -> FreeCallsOutput {
        let mut interner = Interner::new();
        let files = [f];
        let import_bindings = vec![Vec::new()];
        let heritage = resolve_heritage(&files, &import_bindings, &mut interner);
        let dispatch_index = DispatchIndex::build(&files, &heritage, &mut interner);
        resolve_free_calls(
            &files,
            &import_bindings,
            &dispatch_index,
            &handled_in,
            &mut interner,
        )
    }

    // --- construção/roundtrip dos tipos novos ---

    #[test]
    fn types_construct_and_compare() {
        let e1 = FreeCallEdge {
            source: CallerId::File(0),
            target: 1,
            ty: EdgeType::Calls,
            confidence: CALLS_CONFIDENCE,
            reason: REASON_LOCAL_CALL,
        };
        let e2 = e1.clone();
        assert_eq!(e1, e2);
        assert_eq!(e1.confidence, 85);
        assert_eq!(e1.reason, "local-call");
    }

    // --- chamada local (scope-chain, same-file) ---

    #[test]
    fn local_call_same_file_resolves_via_scope_chain() {
        let f = facts(
            Lang::Python,
            "def helper():\n    pass\n\ndef run():\n    helper()\n",
        );
        let helper_idx = idx_of(&f, "helper") as u32;
        let run_idx = idx_of(&f, "run") as u32;
        let out = resolve_single_file(f);

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, helper_idx);
        assert_eq!(e.ty, EdgeType::Calls);
        assert_eq!(e.confidence, 85);
        assert_eq!(e.reason, "local-call");
        assert_eq!(e.source, CallerId::Def(run_idx));
        assert_eq!(out.ambiguous_count, 0);
        assert_eq!(out.handled.len(), 1);
    }

    // --- via named import (cross-file, import-resolved) ---

    #[test]
    fn call_via_named_import_resolves_cross_file() {
        let other = facts_named(
            Lang::TypeScript,
            "other.ts",
            "export function helper() {}\n",
        );
        let main = facts_named(
            Lang::TypeScript,
            "main.ts",
            "import { helper } from './other';\n\nfunction run() {\n  helper();\n}\n",
        );
        let helper_idx = idx_of(&other, "helper") as u32; // offset[0] + 0

        let mut interner = Interner::new();
        let helper_key = interner.intern("helper");
        let files = [other, main];
        let import_bindings = vec![
            Vec::new(),
            vec![(
                helper_key,
                Binding {
                    target: BindingTarget::ImportedFrom {
                        file: "other.ts".to_string(),
                        name: "helper".to_string(),
                    },
                    origin: BindingOrigin::Import,
                },
            )],
        ];
        let heritage = resolve_heritage(&files, &import_bindings, &mut interner);
        let dispatch_index = DispatchIndex::build(&files, &heritage, &mut interner);
        let out = resolve_free_calls(
            &files,
            &import_bindings,
            &dispatch_index,
            &HashSet::new(),
            &mut interner,
        );

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, helper_idx);
        assert_eq!(e.reason, "import-resolved");
        assert_eq!(e.confidence, 85);
    }

    // --- new X() TS/JS: constructorCallTargetsClass ---

    #[test]
    fn new_expression_constructor_call_resolves_to_class_same_file() {
        let f = facts(
            Lang::TypeScript,
            "class Foo {}\n\nfunction make() {\n  new Foo();\n}\n",
        );
        let foo_idx = idx_of(&f, "Foo") as u32;
        let make_idx = idx_of(&f, "make") as u32;
        let out = resolve_single_file(f);

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, foo_idx);
        assert_eq!(e.reason, "local-call");
        assert_eq!(e.source, CallerId::Def(make_idx));
    }

    // --- implicit-this: chamada livre resolve membro HERDADO via MRO ---

    #[test]
    fn implicit_this_free_call_resolves_to_inherited_member_via_mro() {
        let f = facts(
            Lang::Python,
            "class Animal:\n    def speak(self):\n        pass\n\nclass Dog(Animal):\n    def bark(self):\n        speak()\n",
        );
        let speak_idx = idx_of(&f, "speak") as u32;
        let bark_idx = idx_of(&f, "bark") as u32;
        let out = resolve_single_file(f);

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, speak_idx);
        assert_eq!(e.reason, "local-call");
        assert_eq!(e.source, CallerId::Def(bark_idx));
    }

    // --- fallback global: único candidato resolve em JS ---

    #[test]
    fn global_fallback_unique_candidate_resolves_in_javascript() {
        let a = facts_named(
            Lang::JavaScript,
            "a.js",
            "function run() {\n  doWork();\n}\n",
        );
        let b = facts_named(Lang::JavaScript, "b.js", "function doWork() {}\n");
        let dowork_idx = a.defs.len() as u32 + idx_of(&b, "doWork") as u32;

        let mut interner = Interner::new();
        let files = [a, b];
        let import_bindings = vec![Vec::new(), Vec::new()];
        let heritage = resolve_heritage(&files, &import_bindings, &mut interner);
        let dispatch_index = DispatchIndex::build(&files, &heritage, &mut interner);
        let out = resolve_free_calls(
            &files,
            &import_bindings,
            &dispatch_index,
            &HashSet::new(),
            &mut interner,
        );

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, dowork_idx);
        assert_eq!(e.reason, "global");
        assert_eq!(out.ambiguous_count, 0);
    }

    // --- fallback global: único candidato resolve em Rust ---

    #[test]
    fn global_fallback_unique_candidate_resolves_in_rust() {
        let a = facts_named(Lang::Rust, "a.rs", "fn run() {\n    do_work();\n}\n");
        let b = facts_named(Lang::Rust, "b.rs", "fn do_work() {}\n");
        let dowork_idx = a.defs.len() as u32 + idx_of(&b, "do_work") as u32;

        let mut interner = Interner::new();
        let files = [a, b];
        let import_bindings = vec![Vec::new(), Vec::new()];
        let heritage = resolve_heritage(&files, &import_bindings, &mut interner);
        let dispatch_index = DispatchIndex::build(&files, &heritage, &mut interner);
        let out = resolve_free_calls(
            &files,
            &import_bindings,
            &dispatch_index,
            &HashSet::new(),
            &mut interner,
        );

        assert_eq!(out.edges.len(), 1);
        assert_eq!(out.edges[0].target, dowork_idx);
        assert_eq!(out.edges[0].reason, "global");
    }

    // --- fallback global: gate por linguagem, NÃO resolve em Python ---

    #[test]
    fn global_fallback_unique_candidate_does_not_resolve_in_python() {
        let a = facts_named(Lang::Python, "a.py", "def run():\n    doWork()\n");
        let b = facts_named(Lang::Python, "b.py", "def doWork():\n    pass\n");

        let mut interner = Interner::new();
        let files = [a, b];
        let import_bindings = vec![Vec::new(), Vec::new()];
        let heritage = resolve_heritage(&files, &import_bindings, &mut interner);
        let dispatch_index = DispatchIndex::build(&files, &heritage, &mut interner);
        let out = resolve_free_calls(
            &files,
            &import_bindings,
            &dispatch_index,
            &HashSet::new(),
            &mut interner,
        );

        assert!(out.edges.is_empty());
        assert_eq!(out.ambiguous_count, 0);
        // I2 (exceção Task 10): mesmo sem resolver nada, o site fica
        // handled — marcação incondicional pós-tentativa.
        assert_eq!(out.handled.len(), 1);
    }

    // --- fallback global: gate por linguagem, NÃO resolve em TypeScript ---

    #[test]
    fn global_fallback_unique_candidate_does_not_resolve_in_typescript() {
        let a = facts_named(
            Lang::TypeScript,
            "a.ts",
            "function run() {\n  doWork();\n}\n",
        );
        let b = facts_named(Lang::TypeScript, "b.ts", "function doWork() {}\n");

        let mut interner = Interner::new();
        let files = [a, b];
        let import_bindings = vec![Vec::new(), Vec::new()];
        let heritage = resolve_heritage(&files, &import_bindings, &mut interner);
        let dispatch_index = DispatchIndex::build(&files, &heritage, &mut interner);
        let out = resolve_free_calls(
            &files,
            &import_bindings,
            &dispatch_index,
            &HashSet::new(),
            &mut interner,
        );

        assert!(out.edges.is_empty());
        assert_eq!(out.handled.len(), 1);
    }

    // --- fallback global: 2 candidatos ⇒ suprime, mas ainda handled ---

    #[test]
    fn global_fallback_two_candidates_suppresses_but_marks_handled() {
        let caller = facts_named(
            Lang::JavaScript,
            "caller.js",
            "function run() {\n  doWork();\n}\n",
        );
        let b1 = facts_named(Lang::JavaScript, "b1.js", "function doWork() {}\n");
        let b2 = facts_named(Lang::JavaScript, "b2.js", "function doWork() {}\n");

        let mut interner = Interner::new();
        let files = [caller, b1, b2];
        let import_bindings = vec![Vec::new(), Vec::new(), Vec::new()];
        let heritage = resolve_heritage(&files, &import_bindings, &mut interner);
        let dispatch_index = DispatchIndex::build(&files, &heritage, &mut interner);
        let out = resolve_free_calls(
            &files,
            &import_bindings,
            &dispatch_index,
            &HashSet::new(),
            &mut interner,
        );

        assert!(out.edges.is_empty());
        assert_eq!(out.ambiguous_count, 1);
        assert_eq!(out.handled.len(), 1);
    }

    // --- top-level ⇒ caller é o File node ---

    #[test]
    fn top_level_call_caller_is_file_node() {
        let f = facts(Lang::Python, "def helper():\n    pass\n\nhelper()\n");
        let helper_idx = idx_of(&f, "helper") as u32;
        let out = resolve_single_file(f);

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, helper_idx);
        assert_eq!(e.source, CallerId::File(0));
        assert_eq!(e.reason, "local-call");
    }

    // --- site já handled por pass anterior (Task 9) — não retenta, e o
    // handled de saída é a UNIÃO (contrato pra Task 11) ---

    #[test]
    fn site_already_handled_by_previous_pass_is_skipped_and_preserved() {
        let f = facts(
            Lang::Python,
            "def helper():\n    pass\n\ndef run():\n    helper()\n",
        );
        assert_eq!(f.refs.len(), 1, "esperava só o RefSite de helper()");
        let mut pre_handled = HashSet::new();
        pre_handled.insert(RefSiteId {
            file: 0,
            ref_idx: 0,
        });
        let out = resolve_single_file_with_handled(f, pre_handled.clone());

        assert!(out.edges.is_empty());
        assert_eq!(out.handled, pre_handled);
    }
}
