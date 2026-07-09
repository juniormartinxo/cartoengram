//! Pass 2 (SP3 Task 10): `resolve_free_calls` — resolve `RefSite{Call}`
//! SEM receiver (`foo()`, chamadas livres) que ainda não estão em `handled`
//! (o `HashSet<RefSiteId>` produzido pela Task 9, `resolve::
//! receiver_calls`) — segundo pass da cadeia de emissão (contrato I1:
//! heranças pre-emit → receiver-bound (Task 9) → **free-call (esta task)**
//! → lookup genérico (Task 11) → imports).
//!
//! **Correção pós-revisão**: a primeira versão desta task documentava as
//! decisões de ordem/reason como tomadas "sem acesso ao oráculo real". Isso
//! estava ERRADO — o oráculo (`~/apps/community/GitNexus/gitnexus/src/
//! core/ingestion/scope-resolution/passes/free-call-fallback.ts`, 876
//! linhas) estava acessível o tempo todo neste ambiente; a nota anterior
//! induzia revisões futuras ao mesmo engano. A revisão desta correção leu o
//! arquivo INTEIRO linha a linha (mais `method-registry.ts` para
//! `lookupAllByOwner`) e encontrou 4 divergências reais (Important),
//! corrigidas abaixo — a docstring atual já reflete o comportamento
//! verificado contra o código real, não interpretação.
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
//! ## `constructorCallTargetsClass` — unificado em `try_scope_chain`, MAS
//! com preferência por Constructor explícito (achado #3 da revisão)
//!
//! O oráculo trata "forma construtora" (`site.callForm === 'constructor'`)
//! como um branch dedicado (`pickConstructorOrClass`), discriminado por uma
//! marcação de SINTAXE que este port não captura (`RefSite` não tem
//! `callForm` — TS/JS `new X()` e Python `X()` chegam como o MESMO
//! `RefKind::Call` sem receiver). Aqui, o mesmo efeito é obtido de forma
//! unificada dentro de `try_scope_chain`: resolve o NOME chamado via
//! `ScopeTree::lookup` **sem filtrar por label** (cobre função comum E
//! "forma construtora" na mesma passada) — mas quando o binding resolvido
//! é `NodeLabel::Class`, a Task 9 (self/this) e o próprio oráculo
//! (`pickConstructorOrClass`, `free-call-fallback.ts:744-776`: "return the
//! X class's explicit Constructor def... or the Class def itself when no
//! explicit Constructor exists") concordam que o alvo de verdade é o
//! CONSTRUCTOR explícito da classe quando ele existe — só cai pra Class
//! quando a classe não tem `constructor` próprio. `constructorCallTargetsClass:
//! true` (sempre Class, nunca procura Constructor) é opt-in só de
//! Swift/Dart no oráculo — nenhuma das 5 linguagens do cartoengram usa essa
//! opção, então o comportamento certo aqui é SEMPRE preferir o Constructor.
//! `find_constructor_member` implementa isso via `DispatchIndex::
//! find_own_member` (SEM MRO — um Constructor é sempre membro PRÓPRIO,
//! nunca herdado) filtrando pelo nome literal `"constructor"` (o mesmo
//! texto que `refine_label`/`parse.rs` já usa pra rotular `NodeLabel::
//! Constructor` em TS/JS/Tsx — Python/Rust nunca produzem esse label, então
//! a busca simplesmente não acha nada e cai pro Class, sem efeito colateral
//! nessas linguagens).
//!
//! ## Ordem dos 3 sub-mecanismos por site — CORRIGIDA (achado Minor #1)
//!
//! A primeira versão tentava scope-chain ANTES de implicit-this. O oráculo
//! faz o INVERSO (`free-call-fallback.ts:165-233`: `pickImplicitThisOverload`
//! roda primeiro; scope-chain só quando `fnDef === undefined` depois
//! disso). Corrigido para bater com a ordem real:
//!
//! 1. **`try_implicit_this`** — `dispatch::owner_of_range` acha a classe
//!    ENVOLVENTE do site (mesmo mecanismo do caso 6/`try_self_this` de
//!    `receiver_calls.rs`, mas sem exigir texto `self`/`this` — aqui o
//!    "receiver implícito" é a ausência total de receiver dentro de um
//!    corpo de método) e `DispatchIndex::find_own_member` procura o nome
//!    chamado como se fosse `self.nome()`/`this.nome()`.
//!
//!    **Achado de revisão (Important #1, o mais sério)**: a primeira
//!    versão usava `find_member` (self + MRO, sombreamento) — MAS o
//!    oráculo (`pickImplicitThisOverload`, via `model.methods.
//!    lookupAllByOwner`) usa lookup EXATO por `(ownerNodeId, methodName)`
//!    — SEM caminhar herança (confirmado em `method-registry.ts:175-180`:
//!    chave `${ownerNodeId}\0${methodName}`, `register()` nunca propaga
//!    pra descendentes). Isso bate com a própria redação do brief
//!    ("implicit-this (MESMO escopo de classe)") e é semanticamente
//!    load-bearing, não cosmético: o design da Task 11 reserva
//!    `type_binding_by_mro_depth [0.50,0.42,0.36,0.32,0.30]` como
//!    evidência DEGRADANTE por profundidade de MRO no resolvedor genérico,
//!    que roda só sobre sites `NÃO handled`. Resolver um método HERDADO
//!    aqui, com confidence FIXA 0.85 e `handled` incondicional, rouba
//!    definitivamente esse site da Task 11 — substituindo uma confiança
//!    degradante correta por uma fixa e superestimada. Corrigido:
//!    `find_own_member` (sem MRO) — um método herdado que não é próprio da
//!    classe envolvente NÃO resolve aqui, fica pra Task 11.
//!
//!    `reason` sempre `"local-call"` (convenção "self/this sintetizado ⇒
//!    Local", idêntica à Task 9 — membros próprios são sempre same-file
//!    dado como `DispatchIndex::own_members` é construído hoje, ver
//!    docstring de `dispatch.rs`). Ambíguo ⇒ suprime (sem aresta), mas o
//!    site ainda fica `handled`.
//! 2. **`try_scope_chain`** — só tentado se (1) não achou nada.
//!    `ScopeTree::lookup` do nome chamado a partir do escopo do site; SEM
//!    filtro de label (cobre função comum E "forma construtora", com
//!    preferência por Constructor explícito — ver seção acima).
//! 3. **`try_global_fallback`** — só tentado se (1) e (2) não acharam
//!    nada; gated por linguagem (`Lang::JavaScript`/`Lang::Rust` SOMENTE —
//!    Python/TypeScript/Tsx NUNCA, confirmado na tabela §5.5 do design doc
//!    E no oráculo: `options.allowGlobalFallback`). Busca o nome chamado
//!    em TODOS os defs do workspace, por exatidão de nome.
//!
//!    **Achado de revisão (Important #4)**: a primeira versão usava um
//!    único índice `by_name` sem filtro de `NodeLabel` — qualquer def
//!    (inclusive `Variable`/`Property`) entrava, podendo mudar resultado
//!    de ambiguidade quando nomes colidem entre tipos diferentes. O
//!    oráculo usa DOIS índices separados e filtrados
//!    (`buildGlobalCallableIndex`: `Function|Method|Constructor`;
//!    `buildGlobalClassIndex`: `Class|Struct|Interface` — linhas 528-583).
//!    Corrigido: `global_callables`/`global_classes`, tentados nessa
//!    ordem (callable primeiro — reduz risco de uma classe global
//!    homônima sequestrar uma chamada de função comum, já que este port
//!    não tem o `site.callForm` que discrimina os dois casos no oráculo);
//!    um candidato único do índice de classes passa pela MESMA preferência
//!    por Constructor explícito de `try_scope_chain`, e um `Interface`
//!    nunca é aceito como alvo final (`globalClass.type === 'Interface' ?
//!    undefined : ...`, linha 157 do oráculo — Interfaces não são
//!    instanciáveis).
//!
//! Exatamente 1 candidato ⇒ resolve; >1 candidato ⇒ suprime (ambíguo).
//!
//! ## `reason` — regra UNIFORME por comparação de arquivo (achado
//! Important #2, corrige a versão anterior)
//!
//! A primeira versão usava `REASON_GLOBAL` ("global") pro fallback global —
//! **essa string NUNCA aparece em `free-call-fallback.ts`** (confirmado
//! por leitura completa + grep: zero ocorrências de `'global'` no arquivo)
//! — é uma string de OUTRO arquivo (`receiver-bound-calls.ts`, Task 9, com
//! significado semântico diferente: lá "global" indica que o RECEIVER
//! resolveu localmente mesmo quando o alvo herdado é cross-file). O
//! oráculo computa `reason` de forma UNIFORME para toda resolução
//! bem-sucedida (construtor, implicit-this, scope-chain, OU fallback
//! global), em UM ÚNICO PONTO (linha 452-455): `fnDef.filePath !==
//! parsed.filePath ? 'import-resolved' : 'local-call'`. Corrigido: os 3
//! sub-mecanismos não computam mais `reason` cada um a seu modo — cada
//! `try_*` devolve só `(target_global, target_file_idx)`; o `reason` final
//! é computado UMA VEZ, no loop principal, comparando `target_file_idx`
//! com o `file_idx` do site (exatamente a regra do oráculo). Para
//! `try_implicit_this`, `target_file_idx` é sempre `ctx.file_idx` (membros
//! próprios são same-file, dado como `own_members` é construído hoje) —
//! resultado idêntico ao `"local-call"` hardcoded anterior, mas agora
//! calculado pela MESMA regra, não uma exceção.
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
//! maior (aqui, TODO NotFound, não só os ambíguos). É exatamente por isso
//! que o achado #1 (implicit-this sem MRO) importa: um método herdado
//! precisa ficar `NotFound` AQUI (não "resolvido errado com confidence
//! alta") para a Task 11 ter a chance de aplicar sua evidência degradante
//! por profundidade de MRO.
//!
//! **ADENDO (SP3 Task 12, achado de revisão Important #1)**: marcar
//! `handled` incondicionalmente é correto pro contrato I2 (evita
//! reprocessamento pela Task 11), mas tem um efeito colateral pro REPORT
//! agregado da Task 12 (`pipeline::analyze`): olhando só `handled`, um
//! site `Verdict::NotHandled` (zero candidatos em qualquer sub-mecanismo —
//! o caso mais comum de código real, uma chamada pra algo de stdlib/lib
//! externa nunca definido no repo) fica INDISTINGUÍVEL de um site
//! genuinamente resolvido. `FreeCallsOutput::not_handled_count` foi
//! adicionado (extensão aditiva, sem mudar nenhum comportamento de
//! resolução/marcação já testado) exatamente pra essa distinção — a Task
//! 12 soma este contador ao cálculo de `refs_unresolved` do report.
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
//! `RefSiteId`/`CallerId`/`CALLS_CONFIDENCE`/`REASON_IMPORT_RESOLVED` vêm
//! de `receiver_calls` (não redefinidos; `REASON_GLOBAL` NÃO é mais usado
//! aqui, ver achado #2); `heritage::build_tree_with_bindings`/`heritage::
//! file_def_offsets` (mesmo `ScopeTree` + bindings de qualquer pass
//! anterior); `dispatch::owner_of_range`/`DispatchIndex::find_own_member`
//! (Task 8/9, sem nenhuma variante nova). Rust `X::new()` (via receiver
//! `scoped_identifier`) NÃO é tocado aqui — já é resolvido pela Task 9
//! (caso 3, estático) porque tem receiver; reimplementá-lo aqui seria
//! duplicação, não extensão (YAGNI, ver brief).

use crate::languages::Lang;
use crate::parse::{FileFacts, RefKind, RefSite};
use crate::resolve::common::resolve_binding_recursive;
use crate::resolve::dispatch::{self, DispatchIndex, MemberLookup};
use crate::resolve::heritage;
use crate::resolve::receiver_calls::{
    CALLS_CONFIDENCE, CallerId, REASON_IMPORT_RESOLVED, RefSiteId,
};
use crate::scopes::{Binding, CallerAnchor, LookupHit, ScopeId, ScopeTree};
use cartoengram_graph::{EdgeType, Interner, NodeLabel, StrId};
use hashbrown::{HashMap, HashSet};

/// Reason exclusivo desta task (distinto do `REASON_GLOBAL` de
/// `receiver_calls`, que esta pass NÃO usa mais — ver achado #2 na
/// docstring do módulo). `"local-call"` é usado quando o alvo resolvido
/// está no MESMO arquivo do site; `REASON_IMPORT_RESOLVED` quando está em
/// outro — regra ÚNICA e uniforme (`file_reason`), aplicada a TODOS os
/// sub-mecanismos no ponto de emissão da aresta, nunca dentro de cada
/// `try_*`.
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
    /// **SP3 Task 12, achado de revisão Important #1**: sites processados
    /// por este pass (`site.receiver.is_none()`, `RefKind::Call`) cujos 3
    /// sub-mecanismos (implicit-this/scope-chain/global-fallback) falharam
    /// por completo — `Verdict::NotHandled`, ZERO candidatos em qualquer
    /// nível, NÃO uma ambiguidade (`ambiguous_count` já cobre "achei >1
    /// sem desempate"; isto é "não achei nada"). Estes sites AINDA são
    /// marcados `handled` incondicionalmente (contrato I2 — ver docstring
    /// do módulo), o que os torna INDISTINGUÍVEIS de um site resolvido
    /// olhando só `handled`/`edges`/`ambiguous_count`. Sem este contador, o
    /// caso mais comum de código real (chamada livre pra algo de
    /// stdlib/lib externa, nunca definido no repo) era absorvido em
    /// silêncio pelo report da Task 12 (`refs_unresolved` ficava 0 quando
    /// deveria ser >=1) — ver `pipeline::analyze`.
    pub not_handled_count: u32,
}

/// `reason` de uma aresta CALLS deste pass — regra ÚNICA e uniforme
/// (achado de revisão #2): `target_file != caller_file` ⇒
/// `import-resolved`; mesmo arquivo ⇒ `local-call`. Espelha
/// `fnDef.filePath !== parsed.filePath ? 'import-resolved' : 'local-call'`
/// do oráculo (`free-call-fallback.ts:454`), computado UMA VEZ no ponto de
/// emissão da aresta — nenhum `try_*` decide `reason` sozinho.
fn file_reason(caller_file: usize, target_file: usize) -> &'static str {
    if target_file != caller_file {
        REASON_IMPORT_RESOLVED
    } else {
        REASON_LOCAL_CALL
    }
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
/// Task 9). `Resolved` carrega só o def-alvo + o arquivo onde ele vive —
/// `reason` é computado depois, uma única vez, via `file_reason` (achado
/// #2).
enum Verdict {
    NotHandled,
    Ambiguous,
    Resolved { target: u32, target_file: usize },
}

/// Igual a `receiver_calls::resolve_class_binding`/`heritage::resolve_hit`
/// no formato geral (traduz um `LookupHit` pra índice global do def), mas
/// SEM o filtro "class-like" de `resolve_class_binding` (aqui QUALQUER
/// label é candidato válido — ver docstring do módulo, seção
/// `constructorCallTargetsClass`) e devolvendo o ÍNDICE DO ARQUIVO do alvo
/// (em vez de `BindingOrigin` — não precisamos mais disso, `reason` agora
/// vem só da comparação de arquivo, achado #2). Duplicação pequena e
/// deliberada (mesmo padrão já registrado em `receiver_calls.rs`: "não
/// vale mudar a assinatura de uma função já testada de outra task por uma
/// necessidade só desta task").
///
/// **HOTFIX (fast-follow SP3 #1)**: delega a `resolve::common::
/// resolve_binding_recursive` (compartilhado com `receiver_calls::
/// resolve_class_binding`) a tradução `BindingTarget -> (global,
/// target_file)` — inclui agora o fallback em `import_bindings[target_file]`
/// quando `name` não é um def LITERAL do arquivo-alvo (padrão "barrel
/// file" — ver docstring de `resolve/common.rs`).
fn resolve_scope_hit(
    hit: LookupHit,
    origin_file: usize,
    facts: &[FileFacts],
    offsets: &[u32],
    rel_path_index: &HashMap<&str, usize>,
    import_bindings: &[Vec<(StrId, Binding)>],
    interner: &mut Interner,
) -> Option<(u32, usize)> {
    let LookupHit::Found { binding, .. } = hit else {
        return None;
    };
    let resolved = resolve_binding_recursive(
        binding,
        origin_file,
        facts,
        offsets,
        rel_path_index,
        import_bindings,
        interner,
    )?;
    Some((resolved.global, resolved.target_file))
}

/// Contexto somente-leitura de um free-call site, montado uma vez por
/// site — mesmo padrão de `receiver_calls::SiteCtx`.
struct FreeCallCtx<'a> {
    facts: &'a [FileFacts],
    offsets: &'a [u32],
    rel_path_index: &'a HashMap<&'a str, usize>,
    labels: &'a [NodeLabel],
    f: &'a FileFacts,
    file_idx: usize,
    site: &'a RefSite,
    from_scope: ScopeId,
    tree: &'a ScopeTree,
    name_id: StrId,
    ctor_name_id: StrId,
    arity: Option<u8>,
    dispatch_index: &'a DispatchIndex,
    /// `simpleName -> [(arquivo, def GLOBAL)]` — só `Function`/`Method`/
    /// `Constructor` (achado #4: índice FILTRADO, espelha
    /// `buildGlobalCallableIndex` do oráculo).
    global_callables: &'a HashMap<StrId, Vec<(usize, u32)>>,
    /// `simpleName -> [(arquivo, def GLOBAL)]` — só `Class`/`Struct`/
    /// `Interface` (achado #4: espelha `buildGlobalClassIndex`).
    global_classes: &'a HashMap<StrId, Vec<(usize, u32)>>,
    /// **HOTFIX (fast-follow SP3 #1)**: slice INTEIRA de `ImportGraphOutput::
    /// module_bindings` — usada por `resolve_scope_hit` (via
    /// `resolve_binding_recursive`) como fallback quando um `BindingTarget::
    /// ImportedFrom` aponta pra um arquivo que não define o nome
    /// literalmente, só reexporta (padrão "barrel file").
    import_bindings: &'a [Vec<(StrId, Binding)>],
}

/// Acha o Constructor EXPLÍCITO de `class_global` (membro PRÓPRIO — nunca
/// herdado, `find_own_member` sem MRO — um constructor não é algo que se
/// herda por MRO nas 5 linguagens do cartoengram) pelo nome literal
/// `"constructor"` (mesma convenção de `refine_label` em `parse.rs`, que
/// só rotula `NodeLabel::Constructor` em TS/JS/Tsx quando o nome do método
/// é exatamente esse texto — Python/Rust nunca produzem esse label, então
/// esta busca nunca acha nada nessas linguagens, caindo pro fallback Class
/// sem efeito colateral). Ambíguo (>1 constructor sem desempate de
/// aridade) é tratado como "não achou" aqui — cai pro Class, não suprime o
/// site inteiro (divergência deliberada do oráculo, que usa `ctors[0]`
/// como fallback determinístico; nenhum vetor de teste desta correção
/// exercita múltiplos constructors, e inventar semântica de "primeiro
/// registrado" abriria escopo além do pedido pela revisão).
fn find_constructor_member(ctx: &FreeCallCtx, class_global: u32, arity: Option<u8>) -> Option<u32> {
    match ctx
        .dispatch_index
        .find_own_member(class_global, ctx.ctor_name_id, arity)
    {
        MemberLookup::Found(target) => Some(target),
        MemberLookup::NotFound | MemberLookup::Ambiguous => None,
    }
}

/// `Some(pick)` só quando `candidates` tem EXATAMENTE 1 item (`(arquivo,
/// def)`); `None` implícito via `PickResult::NotFound`/`Ambiguous` — ver
/// enum abaixo. Compartilhado por `try_global_fallback` pros dois índices
/// (callables/classes).
enum PickResult {
    NotFound,
    Found((usize, u32)),
    Ambiguous,
}

fn pick_unique(candidates: Option<&Vec<(usize, u32)>>) -> PickResult {
    match candidates.map(Vec::as_slice) {
        None | Some([]) => PickResult::NotFound,
        Some([only]) => PickResult::Found(*only),
        Some(_) => PickResult::Ambiguous,
    }
}

// ─── sub-mecanismo 1: implicit-this (self/this sintetizado, SEM MRO — ───
// ─── achado de revisão Important #1) ────────────────────────────────────

fn try_implicit_this(ctx: &FreeCallCtx) -> Option<Verdict> {
    let owner_local =
        dispatch::owner_of_range(ctx.f, ctx.site.start_byte, ctx.site.end_byte, None)?;
    let owner_global = ctx.offsets[ctx.file_idx] + owner_local as u32;
    // `find_own_member` (NÃO `find_member`): espelha `lookupAllByOwner` do
    // oráculo, chave EXATA `(owner, name)`, sem caminhar herança — ver
    // docstring do módulo, achado #1.
    match ctx
        .dispatch_index
        .find_own_member(owner_global, ctx.name_id, ctx.arity)
    {
        MemberLookup::NotFound => None,
        MemberLookup::Ambiguous => Some(Verdict::Ambiguous),
        MemberLookup::Found(target) => Some(Verdict::Resolved {
            target,
            // Membros próprios são sempre same-file, dado como
            // `DispatchIndex::own_members` é construído hoje (ver
            // docstring de `dispatch.rs`) — `target_file` = arquivo do
            // OWNER = arquivo do site.
            target_file: ctx.file_idx,
        }),
    }
}

// ─── sub-mecanismo 2: scope-chain (cobre constructorCallTargetsClass, ──
// ─── com preferência por Constructor explícito — achado #3) ───────────

fn try_scope_chain(ctx: &FreeCallCtx, interner: &mut Interner) -> Option<(u32, usize)> {
    let hit = ctx.tree.lookup(ctx.from_scope, ctx.name_id);
    let (global, target_file) = resolve_scope_hit(
        hit,
        ctx.file_idx,
        ctx.facts,
        ctx.offsets,
        ctx.rel_path_index,
        ctx.import_bindings,
        interner,
    )?;
    if ctx.labels[global as usize] == NodeLabel::Class {
        if let Some(ctor) = find_constructor_member(ctx, global, ctx.arity) {
            return Some((ctor, target_file));
        }
    }
    Some((global, target_file))
}

// ─── sub-mecanismo 3: fallback global (nome único, gated JS/Rust, ─────
// ─── índices filtrados por tipo — achado #4) ───────────────────────────

fn try_global_fallback(ctx: &FreeCallCtx) -> Option<Verdict> {
    if !matches!(ctx.f.lang, Lang::JavaScript | Lang::Rust) {
        return None;
    }
    match pick_unique(ctx.global_callables.get(&ctx.name_id)) {
        PickResult::Found((target_file, target)) => {
            return Some(Verdict::Resolved {
                target,
                target_file,
            });
        }
        PickResult::Ambiguous => return Some(Verdict::Ambiguous),
        PickResult::NotFound => {}
    }
    match pick_unique(ctx.global_classes.get(&ctx.name_id)) {
        PickResult::Found((target_file, target)) => {
            // Interface nunca é alvo final (paridade com o oráculo:
            // `globalClass.type === 'Interface' ? undefined : ...`,
            // Interfaces não são instanciáveis).
            if ctx.labels[target as usize] == NodeLabel::Interface {
                return None;
            }
            let final_target = if ctx.labels[target as usize] == NodeLabel::Class {
                find_constructor_member(ctx, target, ctx.arity).unwrap_or(target)
            } else {
                target
            };
            Some(Verdict::Resolved {
                target: final_target,
                target_file,
            })
        }
        PickResult::Ambiguous => Some(Verdict::Ambiguous),
        PickResult::NotFound => None,
    }
}

/// Ordem exata (achado de revisão Minor #1 — corrigida pra bater com
/// `free-call-fallback.ts:165-233`): implicit-this ANTES de scope-chain.
/// Sem efeito observável hoje em nenhum vetor de teste construtível com o
/// modelo de dados atual (`ScopeTree` não captura shadowing por variável
/// local — só Module/Class/Function — então não há como um site chegar a
/// AMBOS os mecanismos com sucesso e alvos DIFERENTES; ou ambos falham, ou
/// só um dos dois tem êxito), mas importa estruturalmente pra bater com o
/// oráculo e ficar pronta se uma task futura capturar shadowing de
/// variável.
fn resolve_site(ctx: &FreeCallCtx, interner: &mut Interner) -> Verdict {
    if let Some(v) = try_implicit_this(ctx) {
        return v;
    }
    if let Some((target, target_file)) = try_scope_chain(ctx, interner) {
        return Verdict::Resolved {
            target,
            target_file,
        };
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
    let labels: Vec<NodeLabel> = facts
        .iter()
        .flat_map(|f| f.defs.iter().map(|d| d.label))
        .collect();
    let ctor_name_id = interner.intern("constructor");

    // Dois índices SEPARADOS e filtrados por tipo (achado de revisão
    // Important #4 — espelha `buildGlobalCallableIndex`/
    // `buildGlobalClassIndex` do oráculo, em vez de um único índice sem
    // filtro): `global_callables` (Function/Method/Constructor, pra
    // chamadas comuns) e `global_classes` (Class/Struct/Interface, pra
    // forma construtora). Usados só pelo fallback global, sub-mecanismo 3.
    let mut global_callables: HashMap<StrId, Vec<(usize, u32)>> = HashMap::new();
    let mut global_classes: HashMap<StrId, Vec<(usize, u32)>> = HashMap::new();
    for (file_idx, f) in facts.iter().enumerate() {
        for (local_idx, d) in f.defs.iter().enumerate() {
            let bucket = match d.label {
                NodeLabel::Function | NodeLabel::Method | NodeLabel::Constructor => {
                    Some(&mut global_callables)
                }
                NodeLabel::Class | NodeLabel::Struct | NodeLabel::Interface => {
                    Some(&mut global_classes)
                }
                _ => None,
            };
            if let Some(bucket) = bucket {
                let id = interner.intern(&d.name);
                bucket
                    .entry(id)
                    .or_default()
                    .push((file_idx, offsets[file_idx] + local_idx as u32));
            }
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
    let mut not_handled_count = 0u32;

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
                labels: &labels,
                f,
                file_idx,
                site,
                from_scope,
                tree,
                name_id,
                ctor_name_id,
                arity: site.arg_count,
                dispatch_index,
                global_callables: &global_callables,
                global_classes: &global_classes,
                import_bindings,
            };

            let verdict = resolve_site(&ctx, interner);
            // Marca handled INCONDICIONALMENTE, pós-tentativa — ver
            // docstring do módulo (exceção Task 10, diferente da Task 9).
            handled.insert(id);
            match verdict {
                Verdict::NotHandled => not_handled_count += 1,
                Verdict::Ambiguous => ambiguous_count += 1,
                Verdict::Resolved {
                    target,
                    target_file,
                } => {
                    let reason = file_reason(file_idx, target_file);
                    edges.push(make_edge(caller, target, reason));
                }
            }
        }
    }

    FreeCallsOutput {
        edges,
        handled,
        ambiguous_count,
        not_handled_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::Lang;
    use crate::parse::extract_facts;
    use crate::resolve::heritage::resolve_heritage;
    use crate::scopes::{BindingOrigin, BindingTarget};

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
        assert_eq!(out.not_handled_count, 0);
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
        assert_eq!(out.not_handled_count, 0);
    }

    // --- new X() TS/JS: constructorCallTargetsClass (só quando NÃO há
    // Constructor explícito — ver pickConstructorOrClass no oráculo) ---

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
        assert_eq!(out.not_handled_count, 0);
    }

    // --- HOTFIX (fast-follow SP3 #2): Rust `struct_expression` (`Point {
    // x: 1, y: 2 }`) — captura nova em `languages.rs`/`parse.rs`, ZERO
    // mudança neste arquivo. Prova a alegação da investigação do SP3 (Task
    // 13/2): uma vez que o site chega como `RefSite{Call, receiver:None,
    // name:"Point"}`, `try_scope_chain` resolve pro Struct pela MESMA
    // trilha de `new_expression` TS/JS (`ScopeTree::lookup("Point")` acha o
    // Struct; como `NodeLabel::Struct != NodeLabel::Class`, não entra no
    // branch de preferência por Constructor — aponta direto pro Struct) ---

    #[test]
    fn rust_struct_expression_free_call_resolves_to_struct_same_file() {
        let f = facts(
            Lang::Rust,
            "struct Point {\n    x: i32,\n    y: i32,\n}\n\nfn make() {\n    Point { x: 1, y: 2 };\n}\n",
        );
        let point_idx = idx_of(&f, "Point") as u32;
        let make_idx = idx_of(&f, "make") as u32;
        let out = resolve_single_file(f);

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, point_idx);
        assert_eq!(e.reason, "local-call");
        assert_eq!(e.source, CallerId::Def(make_idx));
        assert_eq!(out.not_handled_count, 0);
    }

    // --- Achado de revisão (Important #3): `new Foo()` deve preferir o
    // Constructor EXPLÍCITO de Foo quando ele existe (pickConstructorOrClass
    // do oráculo), não apontar sempre pra Class ---

    #[test]
    fn new_expression_constructor_call_prefers_explicit_constructor_over_class() {
        let f = facts(
            Lang::TypeScript,
            "class Foo {\n  constructor() {}\n}\n\nfunction make() {\n  new Foo();\n}\n",
        );
        let foo_idx = idx_of(&f, "Foo") as u32;
        let ctor_idx = idx_of(&f, "constructor") as u32;
        assert_ne!(foo_idx, ctor_idx);
        let out = resolve_single_file(f);

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, ctor_idx);
        assert_ne!(e.target, foo_idx);
        assert_eq!(e.reason, "local-call");
        assert_eq!(out.not_handled_count, 0);
    }

    // --- Achado de revisão (Important #1): `pickImplicitThisOverload` do
    // oráculo usa `lookupAllByOwner` — chave EXATA `(ownerNodeId,
    // methodName)`, SEM caminhar herança (`method-registry.ts:175-180`).
    // Uma chamada livre a um método HERDADO (não próprio da classe
    // envolvente) NÃO deve resolver aqui — fica pro resolvedor genérico da
    // Task 11, que degrada confidence por profundidade de MRO
    // (`type_binding_by_mro_depth`). Resolver isso aqui com confidence FIXA
    // 0.85 + handled incondicional roubaria o site da Task 11. ---

    #[test]
    fn implicit_this_never_walks_mro_inherited_member_left_unresolved_for_task11() {
        let f = facts(
            Lang::Python,
            "class Animal:\n    def speak(self):\n        pass\n\nclass Dog(Animal):\n    def bark(self):\n        speak()\n",
        );
        let out = resolve_single_file(f);

        // Nem scope-chain (heritage não injeta bindings léxicas) nem
        // implicit-this (sem MRO, "speak" não é próprio de Dog) resolvem;
        // fallback global gated off (Python) — 0 arestas.
        assert!(out.edges.is_empty());
        assert_eq!(out.ambiguous_count, 0);
        // Achado de revisão Important #1 (pós-Task 12): este é EXATAMENTE
        // o caso `Verdict::NotHandled` — zero candidatos em qualquer
        // sub-mecanismo, não uma ambiguidade — que `not_handled_count`
        // precisa capturar (sem isso, `pipeline::analyze` não conseguia
        // distinguir este site de um site genuinamente resolvido, ambos
        // apareciam só como `handled`).
        assert_eq!(out.not_handled_count, 1);
        // Mas o site fica handled (I2 — marcação incondicional
        // pós-tentativa), para a Task 11 não seguir esta mesma trilha.
        assert_eq!(out.handled.len(), 1);
    }

    // --- Achado de revisão Important #1 (pós-Task 12, `pipeline::analyze`):
    // reprodução da fixture MÍNIMA do revisor — chamada livre pra um nome
    // que nunca existe em lugar nenhum (stdlib/lib externa, o caso mais
    // comum de código real). Sem `not_handled_count`, este site era
    // absorvido em `handled` sem deixar rastro — `report.refs_unresolved`
    // (Task 12) ficava sistematicamente 0 quando deveria ser >=1. ---

    #[test]
    fn free_call_to_totally_unknown_name_increments_not_handled_count() {
        let f = facts(
            Lang::Python,
            "def caller():\n    return totally_unknown_external_call()\n",
        );
        let out = resolve_single_file(f);

        assert!(
            out.edges.is_empty(),
            "nenhum candidato existe pra 'totally_unknown_external_call' em lugar nenhum"
        );
        assert_eq!(out.ambiguous_count, 0);
        assert_eq!(out.not_handled_count, 1);
        assert_eq!(out.handled.len(), 1);
    }

    // --- implicit-this: método PRÓPRIO (sem MRO) achado via
    // `find_own_member` mesmo quando scope-chain NÃO alcança (Rust: dois
    // blocos `impl` SEPARADOS pro mesmo struct são escopos IRMÃOS na
    // ScopeTree — "bark" não é léxicamente visível de dentro de "run", só
    // via `dispatch_index`/`owner_of_range`) ---

    #[test]
    fn implicit_this_resolves_own_member_across_separate_rust_impl_blocks() {
        let f = facts(
            Lang::Rust,
            "struct Dog;\n\nimpl Dog {\n    fn bark(&self) {}\n}\n\nimpl Dog {\n    fn run(&self) {\n        bark();\n    }\n}\n",
        );
        let bark_idx = idx_of(&f, "bark") as u32;
        let run_idx = idx_of(&f, "run") as u32;
        let out = resolve_single_file(f);

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, bark_idx);
        assert_eq!(e.reason, "local-call");
        assert_eq!(e.source, CallerId::Def(run_idx));
        assert_eq!(out.not_handled_count, 0);
    }

    // --- fallback global: único candidato resolve em JS (cross-file ⇒
    // reason "import-resolved", NÃO "global" — Achado de revisão Important
    // #2: "global" nunca aparece em free-call-fallback.ts do oráculo, é
    // uma string de receiver-bound-calls.ts (Task 9), semântica diferente;
    // a regra real é UNIFORME: `fnDef.filePath !== parsed.filePath` em
    // TODOS os sub-mecanismos) ---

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
        assert_eq!(e.reason, "import-resolved");
        assert_eq!(out.ambiguous_count, 0);
        assert_eq!(out.not_handled_count, 0);
    }

    // --- fallback global: único candidato resolve em Rust (idem, reason
    // "import-resolved") ---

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
        assert_eq!(out.edges[0].reason, "import-resolved");
        assert_eq!(out.not_handled_count, 0);
    }

    // --- Achado de revisão (Important #4): índice do fallback global tem
    // que ser FILTRADO por tipo (Function/Method/Constructor) — uma
    // Property com o MESMO nome simples em outro arquivo não pode contar
    // como candidato nem gerar ambiguidade espúria (o oráculo usa DOIS
    // índices separados, `buildGlobalCallableIndex`/`buildGlobalClassIndex`) ---

    #[test]
    fn global_fallback_ignores_non_callable_defs_with_colliding_name() {
        let caller = facts_named(
            Lang::JavaScript,
            "caller.js",
            "function run() {\n  doWork();\n}\n",
        );
        let b = facts_named(Lang::JavaScript, "b.js", "function doWork() {}\n");
        // Property de mesmo nome simples "doWork" em outro arquivo — não é
        // Function/Method/Constructor, não deveria entrar no índice do
        // fallback de chamadas comuns.
        let noise = facts_named(
            Lang::JavaScript,
            "noise.js",
            "class Widget {\n  doWork = 1;\n}\n",
        );
        let dowork_idx = caller.defs.len() as u32 + idx_of(&b, "doWork") as u32;

        let mut interner = Interner::new();
        let files = [caller, b, noise];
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

        assert_eq!(out.edges.len(), 1);
        assert_eq!(out.edges[0].target, dowork_idx);
        assert_eq!(out.ambiguous_count, 0);
        assert_eq!(out.not_handled_count, 0);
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
        // Achado de revisão Important #1 (pós-Task 12): fallback global
        // gated off em Python + scope-chain sem candidato ⇒
        // `Verdict::NotHandled` — zero sinal, distinto de ambiguidade.
        assert_eq!(out.not_handled_count, 1);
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
        assert_eq!(out.ambiguous_count, 0);
        assert_eq!(out.not_handled_count, 1);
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
        // Ambiguidade (>1 candidato) é distinta de "não achei nada" —
        // `not_handled_count` fica em 0 aqui, `ambiguous_count` já cobre
        // este caso.
        assert_eq!(out.not_handled_count, 0);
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
        assert_eq!(out.not_handled_count, 0);
    }

    // --- HOTFIX (fast-follow SP3 #1): free call cujo binding aponta pra um
    // "barrel file" (`export * from './shape'`) que não tem NENHUM DefFact
    // próprio — o nome só existe em `module_bindings[barrel]` (Task 6). A
    // busca antiga (`facts[target].defs.iter().find(name)`) sempre falhava
    // aqui, mesmo o binding já existindo. Reproduz o padrão real da fixture
    // `tests/fixtures-sp3/wildcard-reexport/` (`barrel.ts` reexportando
    // `unitArea` de `shape.ts`, `consumer.ts` chamando `unitArea()` sem
    // receiver). `import_bindings[barrel]` é construído à mão aqui
    // simulando EXATAMENTE o que `imports::finalize::finalize_imports`
    // materializaria para `export * from './shape'` (Wildcard) — não
    // exercitamos o pipeline de imports completo neste teste, só a fronteira
    // de contrato que `resolve_free_calls` consome (`module_bindings`) ---

    #[test]
    fn free_call_resolves_through_barrel_reexport_fallback_into_module_bindings() {
        let shape = facts_named(
            Lang::TypeScript,
            "shape.ts",
            "export function unitArea(): number {\n  return 1;\n}\n",
        );
        let barrel = facts_named(Lang::TypeScript, "barrel.ts", "");
        let consumer = facts_named(
            Lang::TypeScript,
            "consumer.ts",
            "import { unitArea } from './barrel';\n\nfunction use(): number {\n  return unitArea();\n}\n",
        );
        let unitarea_idx = idx_of(&shape, "unitArea") as u32; // offsets[0] + 0

        let mut interner = Interner::new();
        let unitarea_key = interner.intern("unitArea");
        let files = [shape, barrel, consumer];
        let import_bindings = vec![
            Vec::new(),
            // module_bindings[barrel] — o que a Task 6 materializaria para
            // `export * from './shape'` (Wildcard): barrel.ts não tem
            // NENHUM DefFact próprio, só esta entrada.
            vec![(
                unitarea_key,
                Binding {
                    target: BindingTarget::ImportedFrom {
                        file: "shape.ts".to_string(),
                        name: "unitArea".to_string(),
                    },
                    origin: BindingOrigin::Wildcard,
                },
            )],
            // module_bindings[consumer] — Named import comum de `unitArea`
            // a partir de barrel.ts.
            vec![(
                unitarea_key,
                Binding {
                    target: BindingTarget::ImportedFrom {
                        file: "barrel.ts".to_string(),
                        name: "unitArea".to_string(),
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

        assert_eq!(
            out.edges.len(),
            1,
            "esperava 1 CALLS consumer.use -> shape.unitArea via fallback barrel"
        );
        let e = &out.edges[0];
        assert_eq!(e.target, unitarea_idx);
        assert_eq!(e.ty, EdgeType::Calls);
        assert_eq!(e.reason, "import-resolved");
        assert_eq!(out.not_handled_count, 0);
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
        // O site nem chega a ser tentado (pula antes de `resolve_site`,
        // já estava em `handled_in`) — não conta como `NotHandled`.
        assert_eq!(out.not_handled_count, 0);
    }
}
