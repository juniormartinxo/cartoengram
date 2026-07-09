//! Pass 1 (SP3 Task 9): `resolve_receiver_calls` — o dispatcher de 8 casos
//! ordenados (`receiver-bound-calls.ts` do oráculo) que resolve `RefSite`s
//! COM receiver (`obj.m()`, `self.x`, `this.y = 1`, `Class.create()`, ...)
//! para arestas CALLS/ACCESSES de verdade, mais o fan-out de interface.
//!
//! ## Contrato I4 — ordem dos 8 casos é load-bearing
//!
//! Implementados como uma cadeia de funções `try_*`, testadas NESTA ORDEM
//! exata dentro de `resolve_site` — a PRIMEIRA que retorna `Some` vence,
//! nenhuma outra é sequer chamada para aquele site:
//!
//! 0. `try_super` — receiver reconhecido como super-chamada (por
//!    linguagem) → MRO walk pulando o próprio `self` (`find_member_in_
//!    ancestors`).
//! 1. `try_compound` — receiver composto de 2 segmentos (`svc.api`) →
//!    resolve o 1º segmento como namespace, o 2º como classe exportada
//!    daquele arquivo, então MRO walk (`resolve_via_owner`).
//! 2. `try_namespace` — receiver é 1 segmento e é ele mesmo um binding de
//!    namespace import → def exportada (por NOME, sem MRO) do arquivo
//!    alvo.
//! 3. `try_static_class` — receiver (1 segmento) resolve, via
//!    `ScopeTree::lookup`, a um binding class-like (`Class`/`Interface`/
//!    `Struct`/`Enum`/`Trait`) → MRO walk (`resolve_via_owner`).
//! 4. `try_typebinding_dotted` — SEMPRE `None` (ver seção "Lacuna de dado"
//!    abaixo).
//! 5. `try_typebinding_chained` — SEMPRE `None` (idem).
//! 6. `try_self_this` — receiver é literalmente `self` (Python/Rust) ou
//!    `this` (TS/JS/Tsx) → owner é a classe ENVOLVENTE do próprio site
//!    (achada por contenção de range, não por binding) → MRO walk
//!    (`resolve_via_owner`).
//! 7. `try_value_receiver_bridge` — SEMPRE `None` (ver seção "Lacuna de
//!    dado").
//!
//! Nenhum caso pré-semeia o conjunto de sites resolvidos de outro caso
//! (equivalente ao invariante I5 do oráculo) — cada site começa do zero em
//! `resolve_site`, chamado uma vez por site.
//!
//! ## Lacuna de dado: casos 4, 5 e 7 são SEMPRE vazios
//!
//! O oráculo (`receiver-bound-calls.ts`) resolve os casos 3/3b/4 (typeBinding
//! com ponto / encadeado / simples) a partir de uma anotação de tipo
//! declarada na variável (`u: models.User`) e o caso 5 a partir de um
//! objeto-literal usado como serviço (`const svc = { getUser() {...} }`).
//! **Nenhuma das 5 linguagens/Tasks 1-8 do cartoengram captura anotação de
//! tipo de variável nem objeto-literal-com-métodos** — não existe
//! `TypeBinding` (nem equivalente) em `parse.rs`/`scopes.rs`. Isso significa:
//!
//! - `try_typebinding_dotted`/`try_typebinding_chained` (casos 4/5) são
//!   estruturalmente inalcançáveis com os fatos disponíveis hoje — mantidos
//!   como funções reais (não removidos) só para preservar a ordem estrutural
//!   dos 8 casos e como ponto de extensão óbvio se uma task futura vier a
//!   capturar anotações de tipo.
//! - `try_value_receiver_bridge` (caso 7) é igualmente inalcançável — mesma
//!   razão, para objeto-literal-como-serviço.
//! - **`self`/`this` (caso 6) são a ÚNICA fonte de "typeBinding" que
//!   funciona no v1** — não são um typeBinding real, são SINTETIZADOS:
//!   o "tipo" de `self`/`this` é definido, por construção, como a classe que
//!   ENVOLVE o site (achada por contenção de range via
//!   `dispatch::owner_of_range`, o mesmo mecanismo que `dispatch.rs`/Task 8
//!   usa para achar donos de método) — não uma anotação de tipo real. Esta é
//!   exatamente a leitura do brief ("typeBinding simples (`self`/`this`
//!   sintetizado inclui)").
//!
//! Não é trabalho desta task estender `parse.rs` para capturar anotação de
//! tipo ou objeto-literal — YAGNI, nenhum consumidor concreto pede isso
//! ainda; ver progressão de decisão idêntica na Task 8 (aridade com
//! default/varargs).
//!
//! ## Fan-out de interface — mecanismo mecanicamente correto, mas
//! **PROVAVELMENTE INATINGÍVEL por qualquer padrão TS/JS válido** (achado
//! de revisão, severidade real — não uma limitação cosmética)
//!
//! **O gatilho real do oráculo não é o que este módulo implementa.** No
//! GitNexus real, `emitInterfaceDispatchFor` só é chamado dentro do "Case 4:
//! simple typeBinding" — isto é, uma VARIÁVEL ou PARÂMETRO anotado com o
//! tipo da interface (`function run(g: Greetable) { g.greet(); }`), nunca
//! nos casos "composto"/"estático"/"self-this" que este módulo usa como
//! gatilho (`resolve_via_owner`, atingido pelos casos 1/3/6). A revisão
//! desta task confirmou empiricamente, testando o padrão REAL (`function
//! run(g: Greetable) { g.greet(); }`): **zero arestas, nem primária nem
//! fan-out** — porque cartoengram não captura anotação de tipo de
//! parâmetro/variável em NENHUMA linguagem/task (a mesma lacuna de dado dos
//! casos 4/5/7, documentada acima). O ÚNICO jeito de disparar o fan-out
//! como está fiado hoje é chamar o NOME da interface como se fosse
//! invocável (`Greetable.greet()`, via caso 3 — estático) — o que **nem é
//! TypeScript válido**: interfaces são apagadas em runtime, `tsc`
//! rejeitaria essa chamada. Ou seja: **o mecanismo, do jeito que está
//! fiado, não deve aparecer em NENHUMA contagem real de CALLS
//! `interface-dispatch` sobre código TS/JS legítimo** — só existe hoje como
//! prova de que a MECÂNICA (inverter IMPLEMENTS, achar membro próprio por
//! implementador) funciona quando alimentada por um receiver sintético.
//!
//! **Por que não foi corrigido agora** (decisão consciente, escopo desta
//! correção): o fix de verdade — capturar anotação de tipo de
//! variável/parâmetro (`TypeBinding`, inexistente em `parse.rs`/`scopes.rs`
//! hoje) — é uma extensão de escopo GRANDE, não um fix aditivo barato como
//! o `ImplBlock` da Task 8. Fica registrado aqui e no relatório como
//! preocupação para a Task 13 (validação O5 contra o GitNexus real): **se
//! `interface-dispatch` nunca aparecer nas contagens de TS/JS, isso é
//! ESPERADO dado o estado atual do parser, não uma surpresa a investigar
//! do zero**.
//!
//! Mecânica implementada (correta quando de fato disparada): quando
//! `resolve_via_owner` recebe um `owner_global` cujo `NodeLabel` é
//! `Interface` — e, adicionalmente, cartoengram nunca captura
//! `method_signature`/`property_signature` de dentro de um corpo de
//! interface (só a query da PRÓPRIA `interface_declaration`, ver
//! `languages.rs` — mesma lacuna estrutural que a Task 8 documentou para
//! `trait` do Rust sem corpo, mas aqui para TS/JS, então `find_member`
//! nunca acharia nada no próprio owner de qualquer forma) — o caminho
//! normal é substituído inteiramente pelo fan-out: para CADA implementador
//! (invertendo as arestas IMPLEMENTS de `HeritageOutput.edges`), procura o
//! membro PRÓPRIO (`find_own_member`, sem MRO) com esse nome; cada achado
//! vira uma aresta CALLS `reason="interface-dispatch"`. Não há aresta
//! PRIMÁRIA nesta adaptação (diferente do oráculo, que tem primária+extra).
//! Se um dia `parse.rs` ganhar captura de `TypeBinding` E de membros de
//! interface, o caminho certo é (a) fiar o gatilho no caso 6 quando o
//! `owner_global` sintetizado vier de um typeBinding real, não só de
//! self/this, e (b) reverter esta substituição para "`find_member` no
//! próprio owner primeiro, fan-out como EXTRA depois", como o oráculo faz.
//!
//! Ambiguidade dentro do fan-out (um implementador com >1 candidato do
//! mesmo nome) é silenciosamente pulada (não conta em `ambiguous_count`,
//! espelhando o oráculo: só a resolução PRIMÁRIA registra supressão) — o
//! fan-out simplesmente não emite aresta para aquele implementador.
//!
//! ## `RefSiteId` — por que é um tipo novo, não `heritage::SiteId`
//!
//! `heritage::SiteId{file,def,heritage_idx}` é sobre CLÁUSULAS DE HERANÇA
//! (índices dentro de `DefFact.heritage`) — um espaço de dado
//! INTEIRAMENTE separado de `RefSite` (que vive em `FileFacts.refs`,
//! capturado desde a Task 1/3). `RefSiteId{file, ref_idx}` é a granularidade
//! certa para ESTE espaço: um `RefSite` é endereçável por posição dentro de
//! `FileFacts.refs`, não tem uma noção de "índice dentro de campo" como
//! heritage tem. Este é o `handled` que as Tasks 10/11 (futuras) vão
//! consumir/estender — contrato I2 real para o pipeline de ref-sites.
//!
//! ## `handled` — marca quando uma aresta é emitida OU quando o site é
//! ambíguo (correção pós-revisão)
//!
//! Diferente de `heritage::resolve_heritage` (que marca incondicionalmente,
//! pre-emit) e diferente do free-call pass (Task 10, que marca pós-tentativa
//! incondicional — exceção explícita documentada no plano SP3), esta pass
//! marca `handled` em DOIS casos: (1) >=1 aresta emitida (`Verdict::
//! Resolved`); (2) o site é AMBÍGUO (`Verdict::Ambiguous`, originado de
//! `MemberLookup::Ambiguous` em qualquer um dos 8 casos) — mesmo SEM
//! nenhuma aresta. Um site que nenhum dos 8 casos sequer reconheceu (nenhuma
//! aresta, nenhuma ambiguidade) continua FORA de `handled`, disponível para
//! os passes seguintes.
//!
//! **Por que marcar ambíguo mudou de posição depois da primeira versão
//! desta task**: a primeira versão lia o invariante I2 do plano ("site
//! entra em `handled` sse aresta emitida; exceções: free-call marca
//! pós-tentativa incondicional, heranças pre-marcam incondicional") de
//! forma LITERAL — como nenhuma exceção é listada para esta pass, um site
//! ambíguo (sem aresta) não entraria em `handled`. A revisão desta task leu
//! o oráculo real (`lookup-core.ts`/`tie-breaks.ts`) e confirmou
//! empiricamente que o resolvedor genérico de fallback (Task 11) **não tem
//! semântica de supressão por empate** — ele SEMPRE produz um vencedor via
//! desempate determinístico por id lexicográfico (`tie-breaks.ts:68-69`),
//! nunca "desiste" por ambiguidade. Se um site que este pass já sabe ser
//! ambíguo (>1 candidato, sem desempate por aridade) não for marcado
//! `handled`, a Task 11 o reprocessaria e **encontraria** um vencedor
//! arbitrário — violando o Global Constraint "Ambiguidade ⇒ supressão" do
//! plano de verdade (não uma divergência de comportamento tolerável, um bug
//! real que só apareceria quando a Task 11 fosse implementada seguindo o
//! texto do plano, que não menciona essa nuance de eliminação total do
//! resolvedor genérico). Corrigido no único ponto de despacho de `Verdict`
//! (`resolve_receiver_calls`, braço `Verdict::Ambiguous`) — não duplicado
//! dentro de cada `try_*`/`resolve_via_owner`, já que só o loop principal
//! tem `file_idx`/`ref_idx` à mão para montar o `RefSiteId`.
//!
//! ## `reason` (`global` vs `import-resolved`) — origem do binding, não
//! arquivo do alvo
//!
//! Regra adotada (Global Constraints desta task): a origem (`BindingOrigin`)
//! do binding que resolveu o RECEIVER decide o reason de uma aresta CALLS —
//! `Local` ⇒ `"global"`; `Import`/`Namespace`/`Reexport`/`Wildcard` ⇒
//! `"import-resolved"` — e NÃO uma comparação entre o arquivo do alvo achado
//! e o arquivo do site (que é o que o oráculo literalmente faz,
//! `memberDef.filePath !== parsed.filePath`). Os dois critérios coincidem na
//! prática esmagadora dos casos (receiver same-file ⇒ achado same-file;
//! receiver via import ⇒ achado no arquivo importado) mas DIVERGEM quando
//! herança cross-file entra em jogo: `self.speak()`/`Dog.create()` onde a
//! classe do receiver (`Dog`) é local (`Local`) mas o método efetivamente
//! encontrado (`speak`/`create`) vive numa classe ANCESTRAL importada de
//! outro arquivo — sob esta regra, o reason ainda é `"global"` (porque o
//! RECEIVER resolveu localmente), mesmo que o alvo final não esteja no
//! mesmo arquivo. Casos sem nenhum binding real por trás do receiver
//! (`self`/`this` sintetizado, caso 6; `super`, caso 0) adotam a convenção
//! `Local` por definição — a classe envolvente está SEMPRE no mesmo arquivo
//! do site, mesmo que a MRO alcance um ancestral importado.
//!
//! `ACCESSES` (Read/Write) IGNORA esta regra por completo — reason é sempre
//! literalmente `"read"`/`"write"` (nunca `global`/`import-resolved`),
//! confidence sempre 100 (1.0) — aplicado uniformemente nos 8 casos (ver
//! `make_edge`), inclusive no caso 0 (super), onde o oráculo (aparentemente
//! por legado) hardcoda `'global'`/0.85 mesmo p/ read/write via `super` — a
//! regra geral do brief desta task ("ACCESSES: ... reason `read`/`write`")
//! é seguida uniformemente aqui, não a inconsistência pontual do oráculo.
//!
//! ## Casos 1/5 — limitação de profundidade (YAGNI)
//!
//! `try_compound` (caso 1) só resolve receivers de EXATAMENTE 2 segmentos
//! (`svc.api`) na forma `namespace.Classe` — o vetor mínimo pedido. Um
//! receiver com 3+ segmentos (`a.b.c`) ou que contenha uma chamada
//! (`getSvc().field`) não tem estratégia de resolução aqui — retorna `None`
//! (cai pro próximo caso, que tipicamente também não resolve, deixando o
//! site livre para as Tasks 10/11). Generalizar para cadeias mais profundas
//! fica para quando um vetor de teste REAL exigir — nenhum dos vetores desta
//! task precisa disso.

use crate::languages::Lang;
use crate::parse::{FileFacts, RefKind, RefSite, scope_kind_for_label};
use crate::resolve::common::resolve_binding_recursive;
use crate::resolve::dispatch::{self, DispatchIndex, MemberLookup};
use crate::resolve::heritage::{self, HeritageOutput};
use crate::scopes::{Binding, BindingOrigin, CallerAnchor, LookupHit, ScopeKind, ScopeTree};
use cartoengram_graph::{EdgeType, Interner, NodeLabel, StrId};
use hashbrown::{HashMap, HashSet};

/// Confidence fixo de toda aresta CALLS emitida por este módulo (0.85).
pub const CALLS_CONFIDENCE: u8 = 85;
/// Confidence fixo de toda aresta ACCESSES emitida por este módulo (1.0).
pub const ACCESSES_CONFIDENCE: u8 = 100;

pub const REASON_GLOBAL: &str = "global";
pub const REASON_IMPORT_RESOLVED: &str = "import-resolved";
pub const REASON_READ: &str = "read";
pub const REASON_WRITE: &str = "write";
pub const REASON_INTERFACE_DISPATCH: &str = "interface-dispatch";

/// Identidade de um `RefSite` dentro do universo `facts` — granularidade
/// própria deste espaço de dado (ver docstring do módulo p/ por que não é
/// `heritage::SiteId`). `file`/`ref_idx` são índices LOCAIS (mesma
/// convenção de `heritage::SiteId`: úteis mesmo sem nenhum cálculo de
/// offset global).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RefSiteId {
    pub file: usize,
    pub ref_idx: usize,
}

/// Origem (caller) de uma `ReceiverEdge` — resultado direto de
/// `ScopeTree::caller_anchor`, promovido a índice GLOBAL de def quando há um
/// `Def`, ou o índice do arquivo quando cai no fallback de File (nenhum
/// Function/Method/Constructor/Class/Interface/Struct/Enum ancestral).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallerId {
    Def(u32),
    File(usize),
}

/// Uma aresta CALLS/ACCESSES resolvida por este pass.
#[derive(Clone, Debug, PartialEq)]
pub struct ReceiverEdge {
    pub source: CallerId,
    /// Índice GLOBAL do def-alvo (mesma convenção flat de
    /// `heritage::ResolvedEdge`/`DispatchIndex`).
    pub target: u32,
    /// `Calls` ou `Accesses` — nunca outro variante.
    pub ty: EdgeType,
    pub confidence: u8,
    pub reason: &'static str,
}

/// Saída de `resolve_receiver_calls`.
pub struct ReceiverCallsOutput {
    pub edges: Vec<ReceiverEdge>,
    /// Sites (com receiver) para os quais >=1 aresta foi emitida OU que
    /// foram julgados ambíguos (`ambiguous_count`) — ver docstring do
    /// módulo p/ a regra exata (correção pós-revisão: ambíguo também marca,
    /// para o resolvedor genérico de fallback nunca reprocessar um site que
    /// este pass já sabe não ter desempate).
    pub handled: HashSet<RefSiteId>,
    /// Sites suprimidos por ambiguidade em QUALQUER dos 8 casos
    /// (`MemberLookup::Ambiguous` do `find_member`/`find_own_member`) —
    /// exposto para o report da Task 12. Não inclui ambiguidade
    /// silenciosamente pulada DENTRO do fan-out de interface (ver docstring
    /// do módulo).
    pub ambiguous_count: u32,
}

/// Contexto somente-leitura de um site, montado uma vez por site e passado
/// aos 8 `try_*`. `interner` fica FORA (parâmetro separado de `resolve_
/// site`) de propósito — várias funções `try_*` precisam internar texto
/// (`&mut Interner`), o que colidiria com um `&self` se estivesse dentro
/// deste struct também emprestado por elas.
struct SiteCtx<'a> {
    facts: &'a [FileFacts],
    offsets: &'a [u32],
    rel_path_index: &'a HashMap<&'a str, usize>,
    labels: &'a [NodeLabel],
    implementors_by_interface: &'a HashMap<u32, Vec<u32>>,
    dispatch_index: &'a DispatchIndex,
    tree: &'a ScopeTree,
    ns_targets: &'a [(StrId, usize)],
    /// **HOTFIX (fast-follow SP3 #1)**: slice INTEIRA (todos os arquivos,
    /// não só o do site atual) de `ImportGraphOutput::module_bindings` —
    /// usada por `resolve_class_binding` (via `resolve_binding_recursive`)
    /// como fallback quando um `BindingTarget::ImportedFrom` aponta pra um
    /// arquivo que não define o nome literalmente, só reexporta (padrão
    /// "barrel file").
    import_bindings: &'a [Vec<(StrId, Binding)>],
    file_idx: usize,
    f: &'a FileFacts,
    site: &'a RefSite,
    receiver: &'a str,
    caller: CallerId,
}

/// Resultado de UM caso (`try_*`) — `None` (não bate) faz o dispatcher
/// tentar o próximo; `Some` termina a busca para aquele site.
enum CaseResult {
    Ambiguous,
    Found(Vec<ReceiverEdge>),
}

enum Verdict {
    NotHandled,
    Ambiguous,
    Resolved(Vec<ReceiverEdge>),
}

impl From<CaseResult> for Verdict {
    fn from(c: CaseResult) -> Self {
        match c {
            CaseResult::Ambiguous => Verdict::Ambiguous,
            CaseResult::Found(edges) => Verdict::Resolved(edges),
        }
    }
}

/// Resolve todos os `RefSite`s COM receiver (Call/Read/Write) de `facts`
/// através dos 8 casos ordenados, emitindo CALLS/ACCESSES + fan-out de
/// interface. `import_bindings`/`namespace_targets` devem vir de
/// `imports::finalize::ImportGraphOutput` (`module_bindings`/
/// `namespace_targets`, respectivamente); `heritage` de
/// `resolve::heritage::resolve_heritage`; `dispatch_index` de
/// `resolve::dispatch::DispatchIndex::build` — todos calculados sobre o
/// MESMO `facts`/`interner` (mesma convenção de todas as fases SP3
/// anteriores).
pub fn resolve_receiver_calls(
    facts: &[FileFacts],
    import_bindings: &[Vec<(StrId, Binding)>],
    namespace_targets: &[Vec<(StrId, usize)>],
    heritage: &HeritageOutput,
    dispatch_index: &DispatchIndex,
    interner: &mut Interner,
) -> ReceiverCallsOutput {
    let offsets = heritage::file_def_offsets(facts);
    let rel_path_index: HashMap<&str, usize> = facts
        .iter()
        .enumerate()
        .map(|(i, f)| (f.rel_path.as_str(), i))
        .collect();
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

    let labels: Vec<NodeLabel> = facts
        .iter()
        .flat_map(|f| f.defs.iter().map(|d| d.label))
        .collect();

    let mut implementors_by_interface: HashMap<u32, Vec<u32>> = HashMap::new();
    for e in &heritage.edges {
        if e.ty == EdgeType::Implements && labels[e.target as usize] == NodeLabel::Interface {
            implementors_by_interface
                .entry(e.target)
                .or_default()
                .push(e.source);
        }
    }

    let mut edges = Vec::new();
    let mut handled = HashSet::new();
    let mut ambiguous_count = 0u32;
    let empty_ns: Vec<(StrId, usize)> = Vec::new();

    for (file_idx, f) in facts.iter().enumerate() {
        let tree = &trees[file_idx];
        let ns_targets = namespace_targets
            .get(file_idx)
            .map(Vec::as_slice)
            .unwrap_or(&empty_ns);
        for (ref_idx, site) in f.refs.iter().enumerate() {
            let Some(receiver) = site.receiver.as_deref() else {
                continue;
            };
            if !matches!(site.kind, RefKind::Call | RefKind::Read | RefKind::Write) {
                continue;
            }

            let from_scope = tree.scope_at(site.start_byte);
            let caller =
                match tree.caller_anchor(from_scope, &f.defs, (site.start_byte, site.end_byte)) {
                    CallerAnchor::Def(local) => CallerId::Def(offsets[file_idx] + local as u32),
                    CallerAnchor::FileFallback => CallerId::File(file_idx),
                };

            let ctx = SiteCtx {
                facts,
                offsets: &offsets,
                rel_path_index: &rel_path_index,
                labels: &labels,
                implementors_by_interface: &implementors_by_interface,
                dispatch_index,
                tree,
                ns_targets,
                import_bindings,
                file_idx,
                f,
                site,
                receiver,
                caller,
            };

            match resolve_site(&ctx, interner) {
                Verdict::NotHandled => {}
                Verdict::Ambiguous => {
                    ambiguous_count += 1;
                    // Corrigido pós-revisão: um site ambíguo tem que ficar
                    // marcado como `handled` mesmo sem aresta — o
                    // resolvedor genérico de fallback (Task 11) não tem
                    // semântica de supressão por empate (o oráculo,
                    // `tie-breaks.ts`, sempre produz um vencedor via
                    // desempate determinístico por id); se este site não
                    // for marcado aqui, a Task 11 vai reprocessá-lo e
                    // encontrar um "vencedor" arbitrário, violando
                    // Ambiguidade=supressão. Ver docstring do módulo.
                    handled.insert(RefSiteId {
                        file: file_idx,
                        ref_idx,
                    });
                }
                Verdict::Resolved(mut new_edges) => {
                    edges.append(&mut new_edges);
                    handled.insert(RefSiteId {
                        file: file_idx,
                        ref_idx,
                    });
                }
            }
        }
    }

    ReceiverCallsOutput {
        edges,
        handled,
        ambiguous_count,
    }
}

/// O dispatcher dos 8 casos, na ordem load-bearing exata (contrato I4) —
/// ver docstring do módulo para a descrição de cada caso.
fn resolve_site(ctx: &SiteCtx, interner: &mut Interner) -> Verdict {
    let member_name = interner.intern(&ctx.site.name);
    let arity = ctx.site.arg_count;

    if let Some(r) = try_super(ctx, member_name, arity) {
        return r.into();
    }
    if let Some(r) = try_compound(ctx, interner, member_name, arity) {
        return r.into();
    }
    if let Some(r) = try_namespace(ctx, interner) {
        return r.into();
    }
    if let Some(r) = try_static_class(ctx, interner, member_name, arity) {
        return r.into();
    }
    if let Some(r) = try_typebinding_dotted(ctx) {
        return r.into();
    }
    if let Some(r) = try_typebinding_chained(ctx) {
        return r.into();
    }
    if let Some(r) = try_self_this(ctx, member_name, arity) {
        return r.into();
    }
    if let Some(r) = try_value_receiver_bridge(ctx) {
        return r.into();
    }
    Verdict::NotHandled
}

// ─── caso 0: super-receiver ─────────────────────────────────────────────

/// `true` se `receiver` é reconhecido como uma super-chamada na
/// linguagem `lang` — Python `super(...)` (sempre com parênteses, ver
/// gramática: `super().m()` produz receiver `"super()"`); TS/JS/Tsx
/// `super`/`super.x`/`super(...)`; Rust nunca (sem conceito de super).
fn is_super_receiver(lang: Lang, receiver: &str) -> bool {
    match lang {
        Lang::Python => receiver.starts_with("super("),
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => {
            receiver == "super" || receiver.starts_with("super.") || receiver.starts_with("super(")
        }
        Lang::Rust => false,
    }
}

fn try_super(ctx: &SiteCtx, member_name: StrId, arity: Option<u8>) -> Option<CaseResult> {
    if !is_super_receiver(ctx.f.lang, ctx.receiver) {
        return None;
    }
    let enclosing_local =
        dispatch::owner_of_range(ctx.f, ctx.site.start_byte, ctx.site.end_byte, None)?;
    let enclosing_global = ctx.offsets[ctx.file_idx] + enclosing_local as u32;
    match ctx
        .dispatch_index
        .find_member_in_ancestors(enclosing_global, member_name, arity)
    {
        MemberLookup::NotFound => None,
        MemberLookup::Ambiguous => Some(CaseResult::Ambiguous),
        MemberLookup::Found(target) => Some(CaseResult::Found(vec![make_edge(
            ctx.caller,
            target,
            ctx.site.kind,
            REASON_GLOBAL,
        )])),
    }
}

// ─── caso 1: receiver composto (namespace.Classe, 2 segmentos) ─────────

fn try_compound(
    ctx: &SiteCtx,
    interner: &mut Interner,
    member_name: StrId,
    arity: Option<u8>,
) -> Option<CaseResult> {
    if !(ctx.receiver.contains('.') || ctx.receiver.contains('(')) {
        return None;
    }
    let (head, rest) = ctx.receiver.split_once('.')?;
    if rest.is_empty() || rest.contains('.') {
        // 3+ segmentos ou cadeia mais profunda — não suportado (YAGNI, ver
        // docstring do módulo).
        return None;
    }
    let head_id = interner.intern(head);
    let target_file = namespace_target_file(ctx.ns_targets, head_id)?;
    let owner_local = find_unique(ctx.facts[target_file].defs.iter().enumerate().filter_map(
        |(i, d)| {
            (d.name == rest
                && d.exported
                && scope_kind_for_label(d.label) == Some(ScopeKind::Class))
            .then_some(i)
        },
    ))?;
    let owner_global = ctx.offsets[target_file] + owner_local as u32;
    resolve_via_owner(
        ctx,
        owner_global,
        member_name,
        arity,
        REASON_IMPORT_RESOLVED,
    )
}

// ─── caso 2: receiver é namespace import (def exportada, sem MRO) ──────

fn try_namespace(ctx: &SiteCtx, interner: &mut Interner) -> Option<CaseResult> {
    let recv_id = interner.intern(ctx.receiver);
    let target_file = namespace_target_file(ctx.ns_targets, recv_id)?;
    let local = find_unique(
        ctx.facts[target_file]
            .defs
            .iter()
            .enumerate()
            .filter_map(|(i, d)| (d.name == ctx.site.name && d.exported).then_some(i)),
    )?;
    let target_global = ctx.offsets[target_file] + local as u32;
    Some(CaseResult::Found(vec![make_edge(
        ctx.caller,
        target_global,
        ctx.site.kind,
        REASON_IMPORT_RESOLVED,
    )]))
}

// ─── caso 3: receiver resolve a classe (estático) ──────────────────────

fn try_static_class(
    ctx: &SiteCtx,
    interner: &mut Interner,
    member_name: StrId,
    arity: Option<u8>,
) -> Option<CaseResult> {
    if ctx.receiver.contains('.') || ctx.receiver.contains('(') {
        return None; // composto — já tentado (e falhou) no caso 1.
    }
    let recv_id = interner.intern(ctx.receiver);
    let from_scope = ctx.tree.scope_at(ctx.site.start_byte);
    let hit = ctx.tree.lookup(from_scope, recv_id);
    let class_hit = resolve_class_binding(
        hit,
        ctx.file_idx,
        ctx.facts,
        ctx.offsets,
        ctx.rel_path_index,
        ctx.import_bindings,
        interner,
    )?;
    let call_reason = match class_hit.origin {
        BindingOrigin::Local => REASON_GLOBAL,
        BindingOrigin::Import
        | BindingOrigin::Namespace
        | BindingOrigin::Reexport
        | BindingOrigin::Wildcard => REASON_IMPORT_RESOLVED,
    };
    resolve_via_owner(ctx, class_hit.owner_global, member_name, arity, call_reason)
}

// ─── casos 4/5: typeBinding com ponto / encadeado — SEMPRE None ────────

/// Caso 3 do oráculo (`typeRef.rawName` com ponto, ex. `models.User` numa
/// variável anotada `u: models.User`) — SEMPRE `None`, ver "Lacuna de dado"
/// na docstring do módulo.
fn try_typebinding_dotted(_ctx: &SiteCtx) -> Option<CaseResult> {
    None
}

/// Caso 3b do oráculo (`typeRef.rawName` tem ponto mas sem prefixo de
/// namespace — cadeia) — SEMPRE `None`, mesma razão do caso anterior.
fn try_typebinding_chained(_ctx: &SiteCtx) -> Option<CaseResult> {
    None
}

// ─── caso 6: typeBinding simples (self/this sintetizado) ───────────────

/// `true` se `receiver` é literalmente o identificador de auto-referência
/// da linguagem — Python/Rust `self`; TS/JS/Tsx `this`.
fn is_self_or_this(lang: Lang, receiver: &str) -> bool {
    match lang {
        Lang::Python | Lang::Rust => receiver == "self",
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => receiver == "this",
    }
}

fn try_self_this(ctx: &SiteCtx, member_name: StrId, arity: Option<u8>) -> Option<CaseResult> {
    if !is_self_or_this(ctx.f.lang, ctx.receiver) {
        return None;
    }
    let local = dispatch::owner_of_range(ctx.f, ctx.site.start_byte, ctx.site.end_byte, None)?;
    let owner_global = ctx.offsets[ctx.file_idx] + local as u32;
    resolve_via_owner(ctx, owner_global, member_name, arity, REASON_GLOBAL)
}

// ─── caso 7: value-receiver bridge — SEMPRE None ───────────────────────

/// Caso 5 do oráculo (objeto-literal usado como serviço) — SEMPRE `None`,
/// ver "Lacuna de dado" na docstring do módulo.
fn try_value_receiver_bridge(_ctx: &SiteCtx) -> Option<CaseResult> {
    None
}

// ─── mecânica compartilhada pelos casos 1/3/6 ──────────────────────────

/// Resolve `member_name` a partir de um owner (classe-like) já determinado
/// pelo caso chamador — `find_member` (MRO walk incluindo o próprio owner)
/// no caminho normal, OU o fan-out de interface (ver docstring do módulo)
/// quando `owner_global` é uma `Interface`.
fn resolve_via_owner(
    ctx: &SiteCtx,
    owner_global: u32,
    member_name: StrId,
    arity: Option<u8>,
    call_reason: &'static str,
) -> Option<CaseResult> {
    if ctx.labels[owner_global as usize] == NodeLabel::Interface {
        let impls = ctx.implementors_by_interface.get(&owner_global)?;
        let mut out = Vec::new();
        for &impl_global in impls {
            if let MemberLookup::Found(target) =
                ctx.dispatch_index
                    .find_own_member(impl_global, member_name, arity)
            {
                out.push(interface_dispatch_edge(ctx.caller, target));
            }
            // Ambiguidade ou NotFound num implementador específico: pula em
            // silêncio (não conta em `ambiguous_count`) — ver docstring do
            // módulo, mesmo comportamento do oráculo.
        }
        if out.is_empty() {
            None
        } else {
            Some(CaseResult::Found(out))
        }
    } else {
        match ctx
            .dispatch_index
            .find_member(owner_global, member_name, arity)
        {
            MemberLookup::NotFound => None,
            MemberLookup::Ambiguous => Some(CaseResult::Ambiguous),
            MemberLookup::Found(target) => Some(CaseResult::Found(vec![make_edge(
                ctx.caller,
                target,
                ctx.site.kind,
                call_reason,
            )])),
        }
    }
}

/// Aresta primária CALLS/ACCESSES — o `EdgeType`/confidence/reason
/// dependem do `RefKind` do site (ver docstring do módulo: ACCESSES ignora
/// `call_reason` por completo).
fn make_edge(
    caller: CallerId,
    target: u32,
    kind: RefKind,
    call_reason: &'static str,
) -> ReceiverEdge {
    let (ty, confidence, reason) = match kind {
        RefKind::Call => (EdgeType::Calls, CALLS_CONFIDENCE, call_reason),
        RefKind::Read => (EdgeType::Accesses, ACCESSES_CONFIDENCE, REASON_READ),
        RefKind::Write => (EdgeType::Accesses, ACCESSES_CONFIDENCE, REASON_WRITE),
    };
    ReceiverEdge {
        source: caller,
        target,
        ty,
        confidence,
        reason,
    }
}

/// Aresta de fan-out de interface — SEMPRE CALLS (mesmo se o site primário
/// fosse Read/Write, ver docstring do módulo), confidence 0.85, reason
/// `"interface-dispatch"`.
fn interface_dispatch_edge(caller: CallerId, target: u32) -> ReceiverEdge {
    ReceiverEdge {
        source: caller,
        target,
        ty: EdgeType::Calls,
        confidence: CALLS_CONFIDENCE,
        reason: REASON_INTERFACE_DISPATCH,
    }
}

/// `Some(x)` sse `it` tem EXATAMENTE 1 item (`x`); `None` se tiver 0 ou 2+
/// — "não adivinha" quando há mais de um candidato possível (mesmo espírito
/// de "ambiguidade ⇒ supressão", mas para resolução de OWNER, não de
/// membro — ver docstring do módulo: deliberadamente não soma a
/// `ambiguous_count`, que é reservada para `MemberLookup::Ambiguous`).
fn find_unique(mut it: impl Iterator<Item = usize>) -> Option<usize> {
    let first = it.next()?;
    if it.next().is_some() {
        None
    } else {
        Some(first)
    }
}

/// Índice do arquivo-alvo de um binding de namespace import chamado
/// `name_id` neste arquivo, ou `None` se não houver — `ns_targets` é
/// `ImportGraphOutput::namespace_targets[file_idx]`.
fn namespace_target_file(ns_targets: &[(StrId, usize)], name_id: StrId) -> Option<usize> {
    ns_targets
        .iter()
        .find(|(n, _)| *n == name_id)
        .map(|(_, t)| *t)
}

/// Resultado de `resolve_class_binding` — igual a `heritage::resolve_hit`
/// (traduz um `LookupHit` p/ índice global do def), mas TAMBÉM devolve
/// `BindingOrigin` (necessário para decidir `reason` — ver docstring do
/// módulo) e FILTRA por "class-like" (`scope_kind_for_label(label) ==
/// Some(ScopeKind::Class)`) — um binding que resolve a algo que não é
/// classe/interface/struct/enum/trait não serve o caso 3 (estático).
struct ClassBindingHit {
    owner_global: u32,
    origin: BindingOrigin,
}

/// Duplicação pequena e deliberada de `heritage::resolve_hit` (que não
/// devolve `origin` nem filtra por class-like — não vale mudar a
/// assinatura de uma função já testada da Task 7 por causa de uma
/// necessidade só desta task). Mesma árvore de decisão: `NotFound`/
/// `NamespaceOf` não resolvem (um namespace import não é, ele mesmo, uma
/// classe); `Def`/`ImportedFrom` traduzem para `(global, label)`, origin
/// vem do próprio `Binding` original (o de `hit`, não o de um binding
/// intermediário achado durante o fallback — ver nota abaixo).
///
/// **HOTFIX (fast-follow SP3 #1)**: delega a `resolve::common::
/// resolve_binding_recursive` (compartilhado com `free_calls::
/// resolve_scope_hit`) a tradução `BindingTarget -> (global, label)` —
/// inclui agora o fallback em `import_bindings[target_file]` quando `name`
/// não é um def LITERAL do arquivo-alvo (padrão "barrel file": `export *
/// from './outro'`, onde o arquivo intermediário não define nada, só
/// reexporta — ver docstring de `resolve/common.rs`). `origin` continua
/// vindo do binding ORIGINAL de `hit` (não do binding intermediário achado
/// durante o fallback) — inofensivo para `reason` (`try_static_class`
/// mapeia QUALQUER origin não-Local pra `REASON_IMPORT_RESOLVED`, e esta
/// função só entra no fallback a partir de um `BindingTarget::ImportedFrom`,
/// que nunca tem origin `Local`).
fn resolve_class_binding(
    hit: LookupHit,
    origin_file: usize,
    facts: &[FileFacts],
    offsets: &[u32],
    rel_path_index: &HashMap<&str, usize>,
    import_bindings: &[Vec<(StrId, Binding)>],
    interner: &mut Interner,
) -> Option<ClassBindingHit> {
    let LookupHit::Found { binding, .. } = hit else {
        return None;
    };
    let origin = binding.origin;
    let resolved = resolve_binding_recursive(
        binding,
        origin_file,
        facts,
        offsets,
        rel_path_index,
        import_bindings,
        interner,
    )?;
    if scope_kind_for_label(resolved.label) != Some(ScopeKind::Class) {
        return None;
    }
    Some(ClassBindingHit {
        owner_global: resolved.global,
        origin,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::Lang;
    use crate::parse::extract_facts;
    use crate::resolve::heritage::resolve_heritage;
    use crate::scopes::BindingTarget;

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

    /// Resolve o pipeline inteiro (heritage → dispatch → receiver_calls)
    /// para um único arquivo same-file, sem import nenhum — atalho comum
    /// aos testes desta seção.
    fn resolve_single_file(f: FileFacts) -> ReceiverCallsOutput {
        let mut interner = Interner::new();
        let files = [f];
        let heritage = resolve_heritage(&files, &[Vec::new()], &mut interner);
        let dispatch_index = DispatchIndex::build(&files, &heritage, &mut interner);
        resolve_receiver_calls(
            &files,
            &[Vec::new()],
            &[Vec::new()],
            &heritage,
            &dispatch_index,
            &mut interner,
        )
    }

    // --- construção/roundtrip dos tipos novos ---

    #[test]
    fn types_construct_and_compare() {
        let a = RefSiteId {
            file: 0,
            ref_idx: 1,
        };
        let b = a;
        assert_eq!(a, b);
        assert_ne!(
            a,
            RefSiteId {
                file: 0,
                ref_idx: 2
            }
        );

        assert_eq!(CallerId::Def(3), CallerId::Def(3));
        assert_ne!(CallerId::Def(3), CallerId::File(3));

        let e1 = ReceiverEdge {
            source: CallerId::File(0),
            target: 1,
            ty: EdgeType::Calls,
            confidence: CALLS_CONFIDENCE,
            reason: REASON_GLOBAL,
        };
        let e2 = e1.clone();
        assert_eq!(e1, e2);
        assert_eq!(e1.confidence, 85);
    }

    // --- self.helper() same-file (Python) ---

    #[test]
    fn self_call_resolves_to_own_method_same_file() {
        let f = facts(
            Lang::Python,
            "class Greeter:\n    def helper(self):\n        pass\n\n    def run(self):\n        self.helper()\n",
        );
        let helper_idx = idx_of(&f, "helper") as u32;
        let out = resolve_single_file(f);

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, helper_idx);
        assert_eq!(e.ty, EdgeType::Calls);
        assert_eq!(e.confidence, 85);
        assert_eq!(e.reason, "global");
        assert!(matches!(e.source, CallerId::Def(_)));
        assert_eq!(out.ambiguous_count, 0);
        assert_eq!(out.handled.len(), 1);
    }

    // --- obj.method() herdado via MRO (diamante) ---

    #[test]
    fn self_call_resolves_inherited_method_via_diamond_mro() {
        // D(B, C), B(A), C(A) — só A define `speak`; `self.speak()` dentro
        // de D precisa caminhar o MRO (BFS first-seen) até achar A.
        let f = facts(
            Lang::Python,
            "class A:\n    def speak(self):\n        pass\n\nclass B(A):\n    pass\n\nclass C(A):\n    pass\n\nclass D(B, C):\n    def bark(self):\n        self.speak()\n",
        );
        let speak_idx = idx_of(&f, "speak") as u32;
        let out = resolve_single_file(f);

        assert_eq!(out.edges.len(), 1);
        assert_eq!(out.edges[0].target, speak_idx);
        assert_eq!(out.edges[0].reason, "global");
    }

    // --- ns.func() via namespace import (cross-file, import-resolved) ---

    #[test]
    fn namespace_receiver_call_resolves_cross_file_exported_def() {
        let other = facts_named(
            Lang::TypeScript,
            "other.ts",
            "export function helper() {}\n",
        );
        let main = facts_named(
            Lang::TypeScript,
            "main.ts",
            "import * as ns from './other';\n\nfunction run() {\n  ns.helper();\n}\n",
        );
        let helper_idx = idx_of(&other, "helper") as u32; // offset[0] + 0

        let mut interner = Interner::new();
        let ns_key = interner.intern("ns");
        let files = [other, main];
        let namespace_targets = vec![Vec::new(), vec![(ns_key, 0usize)]];
        let import_bindings = vec![
            Vec::new(),
            vec![(
                ns_key,
                Binding {
                    target: BindingTarget::NamespaceOf("other.ts".to_string()),
                    origin: BindingOrigin::Namespace,
                },
            )],
        ];
        let heritage = resolve_heritage(&files, &import_bindings, &mut interner);
        let dispatch_index = DispatchIndex::build(&files, &heritage, &mut interner);
        let out = resolve_receiver_calls(
            &files,
            &import_bindings,
            &namespace_targets,
            &heritage,
            &dispatch_index,
            &mut interner,
        );

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, helper_idx);
        assert_eq!(e.ty, EdgeType::Calls);
        assert_eq!(e.confidence, 85);
        assert_eq!(e.reason, "import-resolved");
    }

    // --- estático Class.create() via MRO ---

    #[test]
    fn static_class_receiver_resolves_via_mro() {
        let f = facts(
            Lang::Python,
            "class Animal:\n    def create(self):\n        pass\n\nclass Dog(Animal):\n    pass\n\ndef make():\n    Dog.create()\n",
        );
        let create_idx = idx_of(&f, "create") as u32;
        let out = resolve_single_file(f);

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, create_idx);
        assert_eq!(e.reason, "global");
        assert_eq!(e.confidence, 85);
    }

    // --- this.count = 1 -> ACCESSES Write, confidence 1.0 ---

    #[test]
    fn this_write_emits_accesses_edge() {
        let f = facts(
            Lang::TypeScript,
            "class Counter {\n  count: number = 0;\n\n  bump(): void {\n    this.count = 1;\n  }\n}\n",
        );
        let count_idx = idx_of(&f, "count") as u32;
        let out = resolve_single_file(f);

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, count_idx);
        assert_eq!(e.ty, EdgeType::Accesses);
        assert_eq!(e.confidence, 100);
        assert_eq!(e.reason, "write");
    }

    // --- this.count (read) -> ACCESSES Read, confidence 1.0 ---

    #[test]
    fn this_read_emits_accesses_edge() {
        let f = facts(
            Lang::TypeScript,
            "class Counter {\n  count: number = 0;\n\n  get(): number {\n    return this.count;\n  }\n}\n",
        );
        let count_idx = idx_of(&f, "count") as u32;
        let out = resolve_single_file(f);

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, count_idx);
        assert_eq!(e.ty, EdgeType::Accesses);
        assert_eq!(e.confidence, 100);
        assert_eq!(e.reason, "read");
    }

    // --- interface com 2 impls -> fan-out (MECÂNICA, não padrão TS real —
    // ver docstring do módulo: `Greetable.greet()` não é TypeScript válido
    // (interfaces são apagadas em runtime); este teste prova só que
    // "inverter IMPLEMENTS + achar membro próprio por implementador"
    // funciona quando ALGUM caso entrega um owner Interface — o gatilho
    // REAL do oráculo (variável/parâmetro tipado) está bloqueado pela
    // mesma lacuna de typeBinding dos casos 4/5/7 e não é exercitado aqui) ---

    #[test]
    fn interface_receiver_fans_out_to_each_implementor() {
        let f = facts(
            Lang::TypeScript,
            "interface Greetable {\n  greet(): void;\n}\n\nclass Dog implements Greetable {\n  greet(): void {}\n}\n\nclass Cat implements Greetable {\n  greet(): void {}\n}\n\nfunction run() {\n  Greetable.greet();\n}\n",
        );
        let greet_indices: Vec<u32> = f
            .defs
            .iter()
            .enumerate()
            .filter(|(_, d)| d.name == "greet")
            .map(|(i, _)| i as u32)
            .collect();
        assert_eq!(greet_indices.len(), 2, "esperava Dog.greet e Cat.greet");
        let dog_greet_idx = greet_indices[0];
        let cat_greet_idx = greet_indices[1];

        let out = resolve_single_file(f);

        assert_eq!(out.edges.len(), 2);
        for e in &out.edges {
            assert_eq!(e.ty, EdgeType::Calls);
            assert_eq!(e.confidence, 85);
            assert_eq!(e.reason, "interface-dispatch");
        }
        let mut targets: Vec<u32> = out.edges.iter().map(|e| e.target).collect();
        targets.sort_unstable();
        let mut expected = vec![dog_greet_idx, cat_greet_idx];
        expected.sort_unstable();
        assert_eq!(targets, expected);
        assert_eq!(out.ambiguous_count, 0);
        assert_eq!(out.handled.len(), 1);
    }

    // --- overload ambíguo => 0 arestas + contador, MAS handled (correção
    // pós-revisão: sem isso, a Task 11 reprocessaria e encontraria um
    // "vencedor" arbitrário via desempate determinístico, violando
    // Ambiguidade=supressão — ver docstring do módulo) ---

    #[test]
    fn ambiguous_overload_suppresses_edges_increments_counter_and_marks_handled() {
        let f = facts(
            Lang::Python,
            "class Calc:\n    def add(self, x):\n        pass\n\n    def add(self, x, y):\n        pass\n\n    def compute(self):\n        self.add()\n",
        );
        let out = resolve_single_file(f);

        assert!(out.edges.is_empty());
        assert_eq!(out.ambiguous_count, 1);
        // Marcado handled MESMO sem aresta nenhuma — impede que a Task 11
        // (fallback evidence-weighted, sem semântica de supressão por
        // empate) reprocesse este site e produza um vencedor arbitrário.
        assert_eq!(out.handled.len(), 1);
    }

    // --- caso 1: receiver composto namespace.Classe (2 segmentos) ---

    #[test]
    fn compound_receiver_resolves_namespace_dot_class() {
        let other = facts_named(
            Lang::TypeScript,
            "other.ts",
            "export class Api {\n  get(): void {}\n}\n",
        );
        let main = facts_named(
            Lang::TypeScript,
            "main.ts",
            "import * as svc from './other';\n\nfunction run() {\n  svc.Api.get();\n}\n",
        );
        let get_idx = idx_of(&other, "get") as u32;

        let mut interner = Interner::new();
        let svc_key = interner.intern("svc");
        let files = [other, main];
        let namespace_targets = vec![Vec::new(), vec![(svc_key, 0usize)]];
        let import_bindings = vec![
            Vec::new(),
            vec![(
                svc_key,
                Binding {
                    target: BindingTarget::NamespaceOf("other.ts".to_string()),
                    origin: BindingOrigin::Namespace,
                },
            )],
        ];
        let heritage = resolve_heritage(&files, &import_bindings, &mut interner);
        let dispatch_index = DispatchIndex::build(&files, &heritage, &mut interner);
        let out = resolve_receiver_calls(
            &files,
            &import_bindings,
            &namespace_targets,
            &heritage,
            &dispatch_index,
            &mut interner,
        );

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.target, get_idx);
        assert_eq!(e.ty, EdgeType::Calls);
        assert_eq!(e.reason, "import-resolved");
    }

    // --- HOTFIX (fast-follow SP3 #1): receiver estático (caso 3) cujo
    // binding aponta pra um "barrel file" que não tem NENHUM DefFact próprio
    // — o nome da classe só existe em `module_bindings[barrel]` (Task 6).
    // Mesma causa raiz do teste análogo em `free_calls.rs`, mas exercitando
    // `resolve_class_binding`/`try_static_class` (a OUTRA metade do fix) em
    // vez de `resolve_scope_hit`/`try_scope_chain` ---

    #[test]
    fn static_class_receiver_resolves_through_barrel_reexport_fallback() {
        let shapes = facts_named(
            Lang::TypeScript,
            "shapes.ts",
            "export class Circle {\n  area(): number {\n    return 1;\n  }\n}\n",
        );
        let barrel = facts_named(Lang::TypeScript, "barrel.ts", "");
        let consumer = facts_named(
            Lang::TypeScript,
            "consumer.ts",
            "import { Circle } from './barrel';\n\nfunction use(): number {\n  return Circle.area();\n}\n",
        );
        let area_idx = idx_of(&shapes, "area") as u32; // offsets[0] + 1 (Circle é 0, area é 1)

        let mut interner = Interner::new();
        let circle_key = interner.intern("Circle");
        let files = [shapes, barrel, consumer];
        let import_bindings = vec![
            Vec::new(),
            // module_bindings[barrel] — o que a Task 6 materializaria para
            // `export * from './shapes'` (Wildcard): barrel.ts não tem
            // NENHUM DefFact próprio, só esta entrada.
            vec![(
                circle_key,
                Binding {
                    target: BindingTarget::ImportedFrom {
                        file: "shapes.ts".to_string(),
                        name: "Circle".to_string(),
                    },
                    origin: BindingOrigin::Wildcard,
                },
            )],
            // module_bindings[consumer] — Named import comum de `Circle` a
            // partir de barrel.ts.
            vec![(
                circle_key,
                Binding {
                    target: BindingTarget::ImportedFrom {
                        file: "barrel.ts".to_string(),
                        name: "Circle".to_string(),
                    },
                    origin: BindingOrigin::Import,
                },
            )],
        ];
        let heritage = resolve_heritage(&files, &import_bindings, &mut interner);
        let dispatch_index = DispatchIndex::build(&files, &heritage, &mut interner);
        let out = resolve_receiver_calls(
            &files,
            &import_bindings,
            &[Vec::new(), Vec::new(), Vec::new()],
            &heritage,
            &dispatch_index,
            &mut interner,
        );

        assert_eq!(
            out.edges.len(),
            1,
            "esperava 1 CALLS consumer.use -> shapes.Circle.area via fallback barrel"
        );
        let e = &out.edges[0];
        assert_eq!(e.target, area_idx);
        assert_eq!(e.ty, EdgeType::Calls);
        assert_eq!(e.reason, "import-resolved");
    }

    // --- teste de contrato de ordem: caso 3 (static) vence caso 6 (self) ---

    #[test]
    fn contract_order_case3_static_wins_over_case6_self_when_name_collides() {
        // Fixture adversarial DE PROPÓSITO: uma classe chamada literalmente
        // `self` (sintaticamente válido em Python — `self` não é palavra
        // reservada) colide, por lookup léxico, com o `self` sintetizado do
        // caso 6 dentro de QUALQUER método do arquivo. Se o dispatcher
        // seguir a ordem certa (caso 3 ANTES do caso 6), `self.speak()`
        // dentro de `Dog.bark` resolve para `speak` da classe `self`
        // (achada via `ScopeTree::lookup`, caso 3) — NÃO para `Animal.speak`
        // (que é o que o caso 6, se rodasse primeiro, encontraria via MRO a
        // partir da classe ENVOLVENTE real, `Dog`). Prova a ordem, não que a
        // resolução "certa" vença — o objetivo do teste é justamente
        // demonstrar que o caso de MENOR índice tem precedência incondicional.
        let f = facts(
            Lang::Python,
            "class self:\n    def speak(self):\n        pass\n\nclass Animal:\n    def speak(self):\n        pass\n\nclass Dog(Animal):\n    def bark(self):\n        self.speak()\n",
        );
        // Índices do `speak` declarado dentro da classe `self` (1ª
        // ocorrência na ordem de declaração do arquivo) e do `speak` de
        // `Animal` (2ª ocorrência).
        let speak_indices: Vec<u32> = f
            .defs
            .iter()
            .enumerate()
            .filter(|(_, d)| d.name == "speak")
            .map(|(i, _)| i as u32)
            .collect();
        assert_eq!(speak_indices.len(), 2, "esperava self.speak e Animal.speak");
        let self_speak_idx = speak_indices[0];
        let animal_speak_idx = speak_indices[1];

        let out = resolve_single_file(f);

        assert_eq!(out.edges.len(), 1);
        // Caso 3 (estático) vence: alvo é o `speak` de dentro da classe
        // `self`, NÃO o de `Animal` (que o caso 6 teria achado).
        assert_eq!(out.edges[0].target, self_speak_idx);
        assert_ne!(out.edges[0].target, animal_speak_idx);
    }
}
