//! Índice de dispatch (SP3 Task 8): para cada def de classe/struct/
//! interface/enum/trait, o MRO (ordem de resolução de método — BFS
//! first-seen sobre `heritage::HeritageOutput::parents`, Task 7) e a busca
//! de membro por nome (`find_member`), considerando sombreamento (método
//! próprio elimina ancestrais) e aridade.
//!
//! ## Reaproveitamento de `heritage::file_def_offsets`
//!
//! A Task 7 já resolve a inversão índice-global → `(file, local_idx)`
//! (`file_def_offsets`, agora `pub(crate)` em `heritage.rs`) — esta task a
//! reaproveita em vez de duplicar a lógica (recomendação da revisão da
//! Task 7): "membros próprios por nome" de uma classe vivem em
//! `FileFacts.defs`, endereçáveis só por `(file, local_idx)`, nunca pelo
//! índice global sozinho — `DispatchIndex::build` usa o mesmo offset para
//! traduzir nos dois sentidos.
//!
//! ## "Membros próprios" — como são determinados
//!
//! Não existe, em `DefFact`/`FileFacts`, nenhum campo "def X pertence à
//! classe Y" — a única informação disponível é o RANGE de bytes de cada
//! def. Para Python/TS/JS/Tsx isso basta: o node de uma classe (capturado
//! por tree-sitter) inclui o corpo inteiro, então um método é sempre um
//! sub-range do range da classe que o contém. Critério de ownership
//! adotado: "menor Class-scope (`scope_kind_for_label`) do MESMO arquivo
//! cujo range contém estritamente o range do candidato a membro" — mesma
//! ideia de "menor span contendo a linha" que `build.rs` já usa para achar
//! o caller de uma CALLS tier-1; trata nesting corretamente (uma classe
//! aninhada não perde membro pra outer).
//!
//! **Rust — correção pós-review**: um bloco `impl S { fn m() {} }` NÃO está
//! contido no range do `struct`/`enum` a que se refere — são nodes IRMÃOS
//! no nível do módulo (ver o comentário de `scope_kind_for_label` em
//! `parse.rs` e o push do `ScopeFact` via `cap_scope`/`@scope.node` em
//! `extract_facts`, que usa o range do PRÓPRIO `impl_item`, não o do
//! struct). A primeira versão desta task documentava isso como limitação
//! ACEITA (sem dado suficiente em `FileFacts` pra resolver) — a revisão da
//! Task 8 encontrou EMPIRICAMENTE que isso quebrava dispatch de método
//! Rust mesmo SEM herança nenhuma envolvida (`struct Dog; impl Dog { fn
//! bark(&self) {} }` ⇒ `find_member(Dog, "bark", ..)` retornava
//! `NotFound`), crítico o bastante (Rust é uma das 5 linguagens) pra
//! justificar uma extensão mínima de `parse.rs`/`FileFacts`:
//! `FileFacts::impl_blocks: Vec<ImplBlock>` (novo — ver `parse.rs`), um
//! `ImplBlock { start_byte, end_byte, self_name }` por bloco `impl` do
//! arquivo (com ou sem trait), reaproveitando o MESMO campo `type:` de
//! `impl_item` que `pending_impl_heritage` já lia (só que agora também
//! persistido, não descartado após o merge de heritage). `tightest_owner`
//! consulta essa lista como FALLBACK quando a contenção direta em
//! `f.defs` não acha nada — ver docstring de `tightest_owner` pro
//! algoritmo completo. `ScopeFact` (Task 4) não foi tocado (é `Copy`;
//! adicionar um campo `String` ali quebraria essa propriedade e afetaria
//! `ScopeTree::build`, Task 4 já aprovada) — `ImplBlock` é um tipo NOVO e
//! paralelo, não uma extensão de `ScopeFact`.
//!
//! ## Rust: `mro_for` sempre vazio
//!
//! Rust é `qualified-syntax` (plano SP3, Global Constraints): `impl Trait
//! for S` cria a aresta IMPLEMENTS na Task 7 (`heritage::parents`), mas
//! isso não significa dispatch automático de método herdado em Rust — não
//! existe `super.m()` implícito. Por isso `DispatchIndex::build` zera o
//! MRO de QUALQUER def cujo arquivo seja `Lang::Rust`, incondicionalmente,
//! mesmo quando `parents` (Task 7) tem entradas reais para aquele def.
//!
//! ## Extensões reaproveitadas pela Task 9 (`resolve::receiver_calls`)
//!
//! `tightest_owner` foi refatorada para delegar a `owner_of_range`
//! (`pub(crate)`, mesmo algoritmo, generalizado para um range de bytes cru
//! em vez de exigir um `DefFact` já existente) — usada pela Task 9 para
//! achar a classe ENVOLVENTE de um `RefSite` (`self`/`this`/`super`, que
//! não são `DefFact`s). `find_member_in_ancestors` (caminha só `mro_for`,
//! sem `class_def`) e `find_own_member` (só os membros PRÓPRIOS, sem
//! caminhar `mro_for` nenhum) são variantes aditivas de `find_member` —
//! nenhuma delas muda o comportamento de `find_member`/`mro_for` em si;
//! todos os 11 testes desta task continuam verdes sem alteração.
//!
//! ## Modelo de aridade (decisão desta task)
//!
//! O brief pede (semântica 4) que aridade com "default params/varargs"
//! vire `Unknown` (não elimina). `DefFact.arg_count` (Task 1) é só uma
//! contagem simples de parâmetros (`Option<u8>`) — não existe, em lugar
//! nenhum do `DefFact` atual, dado sobre "esse parâmetro tem default" ou
//! "essa função é variádica". Implementar a semântica literal do brief
//! exigiria estender `DefFact` (min/max aridade, ou uma flag de
//! variadic/default) — mudança em `parse.rs`, fora do `Files` desta task,
//! com efeito colateral potencial nas Tasks 1-7 já aprovadas.
//!
//! Adotada a Opção A (recomendada pela orientação desta task): comparação
//! de aridade EXATA — `Compatible` quando `def.arg_count == Some(call_
//! arity)` (ambos concretos e iguais); `Incompatible` quando ambos são
//! `Some` e DIFERENTES; `Unknown` quando QUALQUER um dos dois lados é
//! `None` (aridade desconhecida do call site OU da def). Estender
//! `DefFact` com min/max aridade fica para quando alguma task REAL
//! precisar disso (YAGNI) — evita estender o parser sem consumidor
//! concreto.

use crate::languages::Lang;
use crate::parse::{FileFacts, scope_kind_for_label};
use crate::resolve::heritage::{HeritageOutput, file_def_offsets};
use crate::scopes::ScopeKind;
use cartoengram_graph::{Interner, StrId};
use hashbrown::{HashMap, HashSet};
use std::collections::VecDeque;

/// Resultado da comparação de aridade entre um call site e um candidato a
/// membro (ver docstring do módulo para o modelo adotado).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArityCompat {
    Compatible,
    Unknown,
    Incompatible,
}

/// Resultado de `DispatchIndex::find_member`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberLookup {
    /// Índice GLOBAL do def encontrado — único sobrevivente após o filtro
    /// de aridade no nível (`self` ou um ancestral do MRO) em que o nome
    /// foi achado.
    Found(u32),
    /// Mais de 1 sobrevivente no mesmo nível sem desempate por aridade —
    /// supressão de fato é responsabilidade de quem consome (Tasks 9/10).
    Ambiguous,
    /// Nome não encontrado em nenhum nível de `[self, ...mro]`.
    NotFound,
}

/// Índice de dispatch: por def GLOBAL (mesma convenção de índice global
/// flat de `heritage::HeritageOutput` — `offset[file] + local_idx`), o MRO
/// (Task 8) e os membros próprios por nome (ver docstring do módulo).
pub struct DispatchIndex {
    /// MRO por def GLOBAL — BFS first-seen sobre `parents`, sem `self`.
    /// Vazio para defs sem heritage resolvida e, incondicionalmente, para
    /// QUALQUER def cujo arquivo seja Rust (ver docstring do módulo).
    mro: Vec<Vec<u32>>,
    /// `(dono GLOBAL, nome interned) -> defs GLOBAIS` declarados
    /// DIRETAMENTE dentro do dono (nunca herdados) — ver docstring do
    /// módulo para o critério de ownership. Nunca contém uma entrada com
    /// `Vec` vazio (a chave só existe quando ≥1 candidato existe).
    own_members: HashMap<(u32, StrId), Vec<u32>>,
    /// Aridade por def GLOBAL — cópia achatada de `DefFact.arg_count`
    /// (evita reter `&[FileFacts]`/recalcular offsets a cada chamada de
    /// `find_member`).
    arities: Vec<Option<u8>>,
}

impl DispatchIndex {
    /// Constrói o índice a partir de TODOS os defs de TODOS os arquivos
    /// (`facts`) e do `HeritageOutput::parents` já resolvido pela Task 7.
    /// `interner` deve ser o MESMO usado para produzir os `StrId`
    /// consultados depois em `find_member` (mesma convenção de
    /// `resolve_heritage`).
    pub fn build(
        facts: &[FileFacts],
        heritage: &HeritageOutput,
        interner: &mut Interner,
    ) -> DispatchIndex {
        let offsets = file_def_offsets(facts);
        let total_defs: usize = facts.iter().map(|f| f.defs.len()).sum();

        let mut arities: Vec<Option<u8>> = vec![None; total_defs];
        let mut is_rust: Vec<bool> = vec![false; total_defs];
        let mut own_members: HashMap<(u32, StrId), Vec<u32>> = HashMap::new();

        for (file_idx, f) in facts.iter().enumerate() {
            let base = offsets[file_idx];
            let file_is_rust = f.lang == Lang::Rust;
            for (local_idx, d) in f.defs.iter().enumerate() {
                let g = base + local_idx as u32;
                arities[g as usize] = d.arg_count;
                is_rust[g as usize] = file_is_rust;
            }
            for local_idx in 0..f.defs.len() {
                let Some(owner_local) = tightest_owner(f, local_idx) else {
                    continue;
                };
                let owner_global = base + owner_local as u32;
                let member_global = base + local_idx as u32;
                let name_id = interner.intern(&f.defs[local_idx].name);
                own_members
                    .entry((owner_global, name_id))
                    .or_default()
                    .push(member_global);
            }
        }

        let mro: Vec<Vec<u32>> = (0..total_defs as u32)
            .map(|g| {
                if is_rust[g as usize] {
                    Vec::new()
                } else {
                    compute_mro(g, &heritage.parents)
                }
            })
            .collect();

        DispatchIndex {
            mro,
            own_members,
            arities,
        }
    }

    /// Ancestrais de `class_def` em ordem BFS first-seen, sem `self`.
    /// Vazio quando `class_def` não tem pais (`parents` vazio) ou quando o
    /// arquivo de `class_def` é Rust (ver docstring do módulo). Índice
    /// fora do intervalo conhecido também retorna vazio (defensivo).
    pub fn mro_for(&self, class_def: u32) -> &[u32] {
        self.mro
            .get(class_def as usize)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Acha o def que responde por `name` (com aridade `arity`, quando
    /// conhecida) a partir de `class_def`, andando `[class_def,
    /// ...mro_for(class_def)]` em ordem — método próprio sombreia
    /// qualquer ancestral: para no primeiro nível com QUALQUER candidato
    /// pelo nome, mesmo que a aridade não bata (a supressão por aridade é
    /// responsabilidade de quem consome, Tasks 9/10). Dentro de cada
    /// nível, remove candidatos `Incompatible` SÓ SE existir ≥1
    /// `Compatible` no mesmo nível (não elimina tudo quando só há
    /// `Incompatible`); >1 sobrevivente sem desempate ⇒ `Ambiguous`.
    pub fn find_member(&self, class_def: u32, name: StrId, arity: Option<u8>) -> MemberLookup {
        let mro = self.mro_for(class_def);
        let chain = std::iter::once(class_def).chain(mro.iter().copied());
        for owner in chain {
            let Some(candidates) = self.own_members.get(&(owner, name)) else {
                continue;
            };
            return self.pick(candidates, arity);
        }
        MemberLookup::NotFound
    }

    /// Como `find_member`, mas caminha SÓ os ANCESTRAIS de `class_def` (via
    /// `mro_for`), sem incluir o próprio `class_def` — extraído em SP3
    /// Task 9 (`resolve::receiver_calls`) para o caso 0 (super-receiver):
    /// `super.m()`/`super().m()` precisa pular o método do PRÓPRIO
    /// `class_def` (senão resolveria para si mesmo — um self-loop — em vez
    /// de subir para o ancestral que `super` de fato invoca).
    pub fn find_member_in_ancestors(
        &self,
        class_def: u32,
        name: StrId,
        arity: Option<u8>,
    ) -> MemberLookup {
        for &owner in self.mro_for(class_def) {
            let Some(candidates) = self.own_members.get(&(owner, name)) else {
                continue;
            };
            return self.pick(candidates, arity);
        }
        MemberLookup::NotFound
    }

    /// Como `find_member`, mas olha SÓ os membros PRÓPRIOS de `class_def`
    /// (sem caminhar `mro_for` nenhum) — extraído em SP3 Task 9
    /// (`resolve::receiver_calls`) para o fan-out de interface: cada
    /// implementador de uma interface é checado por um método PRÓPRIO com o
    /// nome procurado (nunca herdado de outro ancestral do implementador),
    /// espelhando o oráculo (`pickOverload` ali usa `lookupAllByOwner`
    /// direto, não uma cadeia).
    pub fn find_own_member(&self, class_def: u32, name: StrId, arity: Option<u8>) -> MemberLookup {
        match self.own_members.get(&(class_def, name)) {
            Some(candidates) => self.pick(candidates, arity),
            None => MemberLookup::NotFound,
        }
    }

    /// Aridade (`DefFact.arg_count`) do def GLOBAL `def_global` — accessor
    /// mínimo criado para o resolvedor genérico de fallback (SP3 Task 11,
    /// `resolve::lookup`), que precisa computar o veredito de aridade
    /// (`arity_compat`) de forma INDEPENDENTE de `find_member`/
    /// `find_own_member` (que já filtram aridade internamente pra decidir
    /// sobrevivência, mas nunca expõem o veredito em si) para alimentar o
    /// sinal de evidência `arity_compatible`/`arity_incompatible` do motor
    /// evidence-weighted. `None` (índice fora do intervalo conhecido) é
    /// defensivo — não deveria acontecer com um `def_global` vindo de
    /// `find_own_member`/`find_member`.
    pub(crate) fn arity_of(&self, def_global: u32) -> Option<u8> {
        self.arities.get(def_global as usize).copied().flatten()
    }

    fn pick(&self, candidates: &[u32], arity: Option<u8>) -> MemberLookup {
        let any_compatible = candidates
            .iter()
            .any(|&m| arity_compat(self.arities[m as usize], arity) == ArityCompat::Compatible);
        let survivors: Vec<u32> = candidates
            .iter()
            .copied()
            .filter(|&m| {
                !(any_compatible
                    && arity_compat(self.arities[m as usize], arity) == ArityCompat::Incompatible)
            })
            .collect();
        match survivors.as_slice() {
            // Defensivo: `own_members` nunca guarda uma chave com Vec
            // vazio (ver docstring do campo), então este braço não
            // deveria ser alcançável — mas `NotFound` é a resposta segura
            // se algum dia deixar de valer.
            [] => MemberLookup::NotFound,
            [only] => MemberLookup::Found(*only),
            _ => MemberLookup::Ambiguous,
        }
    }
}

/// BFS first-seen sobre `parents` (Task 7), a partir dos pais DIRETOS de
/// `class_def` (`class_def` nunca aparece no próprio resultado, mesmo em
/// ciclo de heritage). Ordem de descoberta == ordem de saída: cada def só
/// entra na fila uma vez (marcado visitado já no enqueue), então
/// dequeue preserva a ordem de primeira descoberta.
///
/// `pub(crate)` (não só `fn` privada): SP3 Task 11-B (`resolve::mro_meta`)
/// reaproveita esta MESMA função como `gatherAncestors` do oráculo — a
/// linearização BFS "first-wins" usada (a) como MRO principal para
/// TS/JS/Tsx (estratégia `default` do oráculo) e (b) como fallback quando
/// `mro_meta::c3_linearize` falha (hierarquia inconsistente/cíclica). Isto
/// NÃO é "reaproveitar `DispatchIndex::mro_for` para C3" (proibido pelo
/// controlador) — é reaproveitar o helper BFS PURO subjacente, exatamente
/// como o próprio oráculo faz (`gatherAncestors` é importado por
/// `mro-processor.ts` E por `model/resolve.ts`, compartilhado entre as
/// duas fases). C3 em si é um algoritmo NOVO e separado, implementado do
/// zero em `mro_meta.rs`.
pub(crate) fn compute_mro(class_def: u32, parents: &[Vec<u32>]) -> Vec<u32> {
    let mut visited: HashSet<u32> = HashSet::new();
    visited.insert(class_def);
    let mut order = Vec::new();
    let mut frontier: VecDeque<u32> = VecDeque::new();

    let direct = parents
        .get(class_def as usize)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    for &p in direct {
        if visited.insert(p) {
            order.push(p);
            frontier.push_back(p);
        }
    }
    while let Some(cur) = frontier.pop_front() {
        let ps = parents.get(cur as usize).map(Vec::as_slice).unwrap_or(&[]);
        for &p in ps {
            if visited.insert(p) {
                order.push(p);
                frontier.push_back(p);
            }
        }
    }
    order
}

/// Dono (índice LOCAL do def, no MESMO arquivo) de `f.defs[local_idx]`. Fina
/// camada sobre `owner_of_range` (ver docstring lá para o algoritmo
/// completo) — só extrai o range do candidato e exclui ele mesmo da busca
/// (um def nunca é dono de si mesmo).
fn tightest_owner(f: &FileFacts, local_idx: usize) -> Option<usize> {
    let d = &f.defs[local_idx];
    owner_of_range(f, d.start_byte, d.end_byte, Some(local_idx))
}

/// Dono (índice LOCAL do def, no MESMO arquivo) de um range de bytes
/// arbitrário `[start_byte, end_byte)` — generalização de `tightest_owner`
/// (que só chamava isto com o range de um `DefFact` já existente)
/// extraída em SP3 Task 9 (`resolve::receiver_calls`) para achar a classe
/// ENVOLVENTE de um `RefSite` (`self`/`this`/`super`), que não é um
/// `DefFact` — é só um range de bytes cru. `exclude_local_idx`, quando
/// `Some`, pula esse índice como candidato a dono (usado por
/// `tightest_owner`, que nunca quer que um def seja dono de si mesmo; sites
/// de referência passam `None`, já que nunca coincidem com o índice de um
/// def). Dois caminhos:
///
/// 1. **Contenção direta em `f.defs`** (Python/TS/JS/Tsx, e Rust p/
///    declarações que moram DENTRO do próprio node de classe — ex.:
///    assinatura de método de trait, campo de struct): o MENOR range que
///    contém ESTRITAMENTE o range dado, entre os defs cujo label forma
///    Class-scope (`scope_kind_for_label`).
/// 2. **Fallback via `f.impl_blocks`** (Rust apenas — correção pós-review
///    da Task 8): quando (1) não acha nada, procura um `ImplBlock` cujo
///    range contenha o range dado (método declarado num `impl S { .. }`/
///    `impl Trait for S { .. }`, que é IRMÃO do `struct`/`enum`/`trait`,
///    não seu filho — por isso (1) sozinho nunca encontra) e resolve
///    `self_name` pro DefFact Class-like com esse nome no MESMO arquivo.
///
/// `None` quando nenhum dos dois caminhos acha um dono (range realmente
/// top-level, sem classe/impl envolvente).
pub(crate) fn owner_of_range(
    f: &FileFacts,
    start_byte: u32,
    end_byte: u32,
    exclude_local_idx: Option<usize>,
) -> Option<usize> {
    let mut best: Option<(u32, usize)> = None; // (span, owner_local_idx)
    for (owner_idx, owner) in f.defs.iter().enumerate() {
        if Some(owner_idx) == exclude_local_idx {
            continue;
        }
        if scope_kind_for_label(owner.label) != Some(ScopeKind::Class) {
            continue;
        }
        if owner.start_byte <= start_byte && end_byte <= owner.end_byte {
            let span = owner.end_byte - owner.start_byte;
            if best.is_none_or(|(best_span, _)| span < best_span) {
                best = Some((span, owner_idx));
            }
        }
    }
    if let Some((_, idx)) = best {
        return Some(idx);
    }
    let block = f
        .impl_blocks
        .iter()
        .find(|b| b.start_byte <= start_byte && end_byte <= b.end_byte)?;
    f.defs.iter().position(|owner| {
        owner.name == block.self_name && scope_kind_for_label(owner.label) == Some(ScopeKind::Class)
    })
}

/// Modelo de aridade EXATA (Opção A — ver docstring do módulo).
///
/// `pub(crate)` (não só `fn` privada): SP3 Task 11-A (`resolve::lookup`)
/// reaproveita esta MESMA função para computar o veredito de aridade de
/// forma independente de `find_member`/`find_own_member` (ver `arity_of`)
/// — evita duplicar o modelo de compatibilidade já testado nesta task.
pub(crate) fn arity_compat(def_arity: Option<u8>, call_arity: Option<u8>) -> ArityCompat {
    match (def_arity, call_arity) {
        (Some(d), Some(c)) if d == c => ArityCompat::Compatible,
        (Some(_), Some(_)) => ArityCompat::Incompatible,
        _ => ArityCompat::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::extract_facts;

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

    /// Como `idx_of`, mas para nomes duplicados no mesmo arquivo (ex.:
    /// dois métodos "foo" em classes diferentes, ou dois overloads
    /// textuais do mesmo nome) — `nth` é a posição entre as ocorrências,
    /// na mesma ordem em que `f.defs` já vem (start_line asc).
    fn idx_of_nth(f: &FileFacts, name: &str, nth: usize) -> usize {
        f.defs
            .iter()
            .enumerate()
            .filter(|(_, d)| d.name == name)
            .nth(nth)
            .map(|(i, _)| i)
            .unwrap_or_else(|| panic!("def '{name}' (nth={nth}) não encontrada em {}", f.rel_path))
    }

    /// `HeritageOutput` mínimo pros testes de `DispatchIndex` — constrói
    /// direto (sem rodar `resolve_heritage`) porque estes testes exercitam
    /// SÓ o consumo de `parents`, não a resolução de heritage em si (já
    /// coberta pelos testes da Task 7).
    fn heritage_output(total_defs: usize, edges: Vec<(u32, Vec<u32>)>) -> HeritageOutput {
        let mut parents = vec![Vec::new(); total_defs];
        for (idx, ps) in edges {
            parents[idx as usize] = ps;
        }
        HeritageOutput {
            edges: Vec::new(),
            parents,
            handled_sites: HashSet::new(),
        }
    }

    // --- construção/roundtrip dos tipos novos ---

    #[test]
    fn types_construct_and_compare() {
        assert_eq!(ArityCompat::Compatible, ArityCompat::Compatible);
        assert_ne!(ArityCompat::Compatible, ArityCompat::Incompatible);
        assert_ne!(ArityCompat::Unknown, ArityCompat::Incompatible);

        let f1 = MemberLookup::Found(3);
        let f2 = f1;
        assert_eq!(f1, f2);
        assert_ne!(MemberLookup::Found(1), MemberLookup::Found(2));
        assert_ne!(MemberLookup::Ambiguous, MemberLookup::NotFound);
    }

    #[test]
    fn arity_compat_exact_match_rules() {
        assert_eq!(arity_compat(Some(2), Some(2)), ArityCompat::Compatible);
        assert_eq!(arity_compat(Some(2), Some(3)), ArityCompat::Incompatible);
        assert_eq!(arity_compat(None, Some(3)), ArityCompat::Unknown);
        assert_eq!(arity_compat(Some(2), None), ArityCompat::Unknown);
        assert_eq!(arity_compat(None, None), ArityCompat::Unknown);
    }

    // --- semântica 1: BFS first-seen sobre diamante ---

    #[test]
    fn bfs_first_seen_diamond_over_parents() {
        let f = facts(
            Lang::Python,
            "class A:\n    pass\n\nclass B:\n    pass\n\nclass C:\n    pass\n\nclass D:\n    pass\n",
        );
        let a = idx_of(&f, "A") as u32;
        let b = idx_of(&f, "B") as u32;
        let c = idx_of(&f, "C") as u32;
        let d = idx_of(&f, "D") as u32;
        let total = f.defs.len();
        let heritage = heritage_output(total, vec![(d, vec![b, c]), (b, vec![a]), (c, vec![a])]);
        let mut interner = Interner::new();
        let idx = DispatchIndex::build(&[f], &heritage, &mut interner);

        assert_eq!(idx.mro_for(d), &[b, c, a]);
        // sanity adicional: sem duplicar A mesmo achado por dois caminhos.
        assert_eq!(idx.mro_for(d).len(), 3);
    }

    // --- semântica 2: Rust — mro_for sempre vazio ---

    #[test]
    fn rust_mro_for_always_empty_even_with_parents() {
        let f = facts(
            Lang::Rust,
            "trait Greetable {\n    fn greet(&self);\n}\n\nstruct Dog;\n\nimpl Greetable for Dog {\n    fn greet(&self) {}\n}\n",
        );
        let greetable = idx_of(&f, "Greetable") as u32;
        let dog = idx_of(&f, "Dog") as u32;
        let total = f.defs.len();
        let heritage = heritage_output(total, vec![(dog, vec![greetable])]);
        let mut interner = Interner::new();
        let idx = DispatchIndex::build(&[f], &heritage, &mut interner);

        assert!(idx.mro_for(dog).is_empty());
    }

    // --- correção pós-review: dispatch de método Rust via bloco `impl`
    // (achado empírico do revisor — `impl` é IRMÃO do `struct`/`enum` a
    // que se refere, nunca seu filho; sem consultar `FileFacts::impl_blocks`
    // (novo, `parse.rs`), `tightest_owner` nunca achava o dono de um método
    // Rust, mesmo sem herança nenhuma envolvida) ---

    #[test]
    fn rust_own_method_in_bare_impl_block_is_found() {
        let f = facts(
            Lang::Rust,
            "struct Dog;\n\nimpl Dog {\n    fn bark(&self) {}\n}\n",
        );
        let dog = idx_of(&f, "Dog") as u32;
        let bark = idx_of(&f, "bark") as u32;
        let total = f.defs.len();
        let heritage = heritage_output(total, Vec::new());
        let mut interner = Interner::new();
        let idx = DispatchIndex::build(&[f], &heritage, &mut interner);
        let bark_name = interner.intern("bark");

        // `bark` não tem trait nem herança — reproduz EXATAMENTE o probe do
        // revisor: `struct Dog; impl Dog { fn bark(&self) {} }`.
        assert_eq!(
            idx.find_member(dog, bark_name, Some(0)),
            MemberLookup::Found(bark)
        );
    }

    #[test]
    fn rust_own_method_in_trait_impl_block_is_found_alongside_implements_edge() {
        use crate::resolve::heritage::resolve_heritage;

        let f = facts(
            Lang::Rust,
            "trait Greetable {\n    fn greet(&self);\n}\n\nstruct Dog;\n\nimpl Greetable for Dog {\n    fn greet(&self) {}\n}\n",
        );
        let greetable = idx_of(&f, "Greetable") as u32;
        let dog = idx_of(&f, "Dog") as u32;
        // A declaração `fn greet(&self);` dentro do trait (sem corpo) vira
        // `function_signature_item` na gramática — não casa
        // `(function_item ...)` da query, então não gera `DefFact` — só a
        // implementação dentro do `impl` (com corpo) aparece em `f.defs`.
        let greet_impl = idx_of(&f, "greet") as u32;
        let files = [f];
        let mut interner = Interner::new();

        // Heritage de VERDADE (Task 7), não construída à mão — prova que a
        // correção desta task não interfere na aresta IMPLEMENTS que a
        // Task 7 já emite pra `impl Greetable for Dog`.
        let heritage = resolve_heritage(&files, &[Vec::new()], &mut interner);
        assert_eq!(heritage.edges.len(), 1);
        assert_eq!(heritage.edges[0].source, dog);
        assert_eq!(heritage.edges[0].target, greetable);

        let idx = DispatchIndex::build(&files, &heritage, &mut interner);
        let greet_name = interner.intern("greet");

        // mro_for continua vazio (regra Rust intacta).
        assert!(idx.mro_for(dog).is_empty());
        // find_member acha o método PRÓPRIO de Dog (via impl_blocks), não
        // a declaração do trait.
        assert_eq!(
            idx.find_member(dog, greet_name, Some(1)),
            MemberLookup::Found(greet_impl)
        );
    }

    // --- semântica 5 (vetor extra do brief): método próprio sombreia herdado ---

    #[test]
    fn own_method_shadows_inherited_even_with_incompatible_arity() {
        let f = facts(
            Lang::Python,
            "class A:\n    def foo(self, a, b, c, d):\n        pass\n\nclass D(A):\n    def foo(self):\n        pass\n",
        );
        let a_class = idx_of(&f, "A") as u32;
        let d_class = idx_of(&f, "D") as u32;
        let a_foo = idx_of_nth(&f, "foo", 0) as u32; // arg_count Some(5): self+a+b+c+d
        let d_foo = idx_of_nth(&f, "foo", 1) as u32; // arg_count Some(1): self
        let total = f.defs.len();
        let heritage = heritage_output(total, vec![(d_class, vec![a_class])]);
        let mut interner = Interner::new();
        let idx = DispatchIndex::build(&[f], &heritage, &mut interner);
        let foo_name = interner.intern("foo");

        // Chamada com aridade 5 bateria em cheio com A.foo — mas D já tem
        // "foo" próprio, então o sombreamento nunca deveria consultar A,
        // mesmo com a aridade do próprio D batendo errado.
        assert_eq!(
            idx.find_member(d_class, foo_name, Some(5)),
            MemberLookup::Found(d_foo)
        );
        // Sanity: A.foo existe e é indexado corretamente (prova que o
        // resultado acima não é um falso-positivo por A.foo não existir).
        assert_eq!(
            idx.find_member(a_class, foo_name, Some(5)),
            MemberLookup::Found(a_foo)
        );
    }

    // --- semântica 3/4: filtro de aridade (desempate + Unknown não elimina) ---

    fn calc_fixture() -> (FileFacts, u32, u32, u32) {
        let f = facts(
            Lang::Python,
            "class Calc:\n    def add(self, x):\n        pass\n\n    def add(self, x, y):\n        pass\n",
        );
        let calc = idx_of(&f, "Calc") as u32;
        let add2 = idx_of_nth(&f, "add", 0) as u32; // self+x = arg_count 2
        let add3 = idx_of_nth(&f, "add", 1) as u32; // self+x+y = arg_count 3
        (f, calc, add2, add3)
    }

    #[test]
    fn arity_disambiguates_between_overloads_at_same_level() {
        let (f, calc, add2, add3) = calc_fixture();
        let total = f.defs.len();
        let heritage = heritage_output(total, Vec::new());
        let mut interner = Interner::new();
        let idx = DispatchIndex::build(&[f], &heritage, &mut interner);
        let add_name = interner.intern("add");

        assert_eq!(
            idx.find_member(calc, add_name, Some(3)),
            MemberLookup::Found(add3)
        );
        assert_eq!(
            idx.find_member(calc, add_name, Some(2)),
            MemberLookup::Found(add2)
        );
    }

    #[test]
    fn ambiguous_when_more_than_one_survivor_without_tiebreak() {
        let (f, calc, _add2, _add3) = calc_fixture();
        let total = f.defs.len();
        let heritage = heritage_output(total, Vec::new());
        let mut interner = Interner::new();
        let idx = DispatchIndex::build(&[f], &heritage, &mut interner);
        let add_name = interner.intern("add");

        // Aridade do call site desconhecida (`None`) ⇒ Unknown pros dois
        // candidatos, nenhum removido (não há Compatible pra justificar
        // remoção de Incompatible, e Unknown nunca é removido) ⇒ 2
        // sobreviventes no mesmo nível, sem desempate ⇒ Ambiguous.
        assert_eq!(
            idx.find_member(calc, add_name, None),
            MemberLookup::Ambiguous
        );
    }

    // --- membro herdado, achado via MRO quando self não tem o nome ---

    #[test]
    fn inherited_member_found_via_mro_when_self_lacks_it() {
        let f = facts(
            Lang::Python,
            "class A:\n    def foo(self):\n        pass\n\nclass D(A):\n    pass\n",
        );
        let a_class = idx_of(&f, "A") as u32;
        let d_class = idx_of(&f, "D") as u32;
        let a_foo = idx_of(&f, "foo") as u32;
        let total = f.defs.len();
        let heritage = heritage_output(total, vec![(d_class, vec![a_class])]);
        let mut interner = Interner::new();
        let idx = DispatchIndex::build(&[f], &heritage, &mut interner);
        let foo_name = interner.intern("foo");

        assert_eq!(
            idx.find_member(d_class, foo_name, Some(1)),
            MemberLookup::Found(a_foo)
        );
    }

    // --- nome ausente em self e em todo o MRO ---

    #[test]
    fn not_found_when_name_absent_in_self_and_mro() {
        let f = facts(
            Lang::Python,
            "class A:\n    pass\n\nclass D(A):\n    pass\n",
        );
        let a_class = idx_of(&f, "A") as u32;
        let d_class = idx_of(&f, "D") as u32;
        let total = f.defs.len();
        let heritage = heritage_output(total, vec![(d_class, vec![a_class])]);
        let mut interner = Interner::new();
        let idx = DispatchIndex::build(&[f], &heritage, &mut interner);
        let missing = interner.intern("missing");

        assert_eq!(
            idx.find_member(d_class, missing, Some(0)),
            MemberLookup::NotFound
        );
    }
}
