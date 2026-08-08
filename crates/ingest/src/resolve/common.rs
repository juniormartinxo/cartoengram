//! Helper compartilhado entre `receiver_calls` (Task 9) e `free_calls`
//! (Task 10) — hotfix pós-SP3, primeiro dos 2 fast-follows registrados na
//! aceitação do SP3 (`wildcard-reexport`, ver
//! `tests/fixtures-sp3/goldens/wildcard-reexport.json`).
//!
//! Resolve um `Binding` (obtido de `scopes::ScopeTree::lookup`) até um Def
//! real, incluindo o fallback de cadeias de reexport/wildcard ("barrel
//! file": `export * from './outro'`) que a Task 6
//! (`imports::finalize::finalize_imports`) já materializa em
//! `ImportGraphOutput::module_bindings`, mas que os dois tradutores
//! binding→índice originais desta pass (`receiver_calls::
//! resolve_class_binding`/`free_calls::resolve_scope_hit`) nunca
//! consultavam — só olhavam `facts[target_file].defs` por NOME LITERAL,
//! falhando sempre que o arquivo-alvo de um `BindingTarget::ImportedFrom`
//! não define o nome ele mesmo, só reexporta.
//!
//! ## Causa raiz
//!
//! Um "barrel file" (`barrel.ts` fazendo `export * from './shape'`) não tem
//! NENHUM `DefFact` próprio para os nomes que reexporta — eles só existem
//! como entradas em `module_bindings[barrel]` (Task 6, `ImportKind::
//! Wildcard`/`Reexport`). Quando `consumer.ts` importa um nome desse barrel
//! (`import { unitArea } from './barrel'`), o binding materializado em
//! `consumer.ts` é `ImportedFrom { file: "barrel.ts", name: "unitArea" }` —
//! um ponteiro CEGO que a Task 6 nunca valida (só `ImportKind::Reexport`
//! passa pelo fixpoint com SCC — via `PendingReexport`; `Named`/`Alias`/
//! `Namespace`/`Wildcard` são materializados sem checar se o arquivo-alvo de
//! fato define o nome). Resolver esse binding exige olhar ALÉM de
//! `facts[barrel].defs` (vazio) — em `module_bindings[barrel]`, onde a
//! PRÓPRIA materialização de `barrel.ts` já resolveu (ou não) o mesmo nome.
//!
//! ## Proteção de ciclo — necessária AQUI mesmo a Task 6 já protegendo
//! `Reexport` com Tarjan SCC + fixpoint bounded
//!
//! O fixpoint da Task 6 SÓ acompanha `ImportKind::Reexport` (via a lista
//! `pending`) — `Named`/`Alias` são materializados sem NENHUMA validação: a
//! Task 6 sempre cria o `Binding::ImportedFrom` apontando pro arquivo-alvo
//! resolvido pelo path resolution, mesmo que esse arquivo NUNCA de fato
//! defina (nem reexporte) o nome. Isso significa que um par de arquivos com
//! imports NOMEADOS mutuamente circulares (`a.ts` faz `import { X } from
//! './b'`, `b.ts` faz `import { X } from './a'`, nenhum dos dois jamais
//! define `X`) produz um par de `module_bindings` que, se seguidos cegamente
//! por este fallback, ciclam para sempre — SEM que a Task 6 tenha deixado
//! nenhum rastro disso (ela nunca tenta resolver `Named`/`Alias` além do 1º
//! hop, então nunca detecta esse ciclo especificamente).
//!
//! `visited` (seed: só `origin_file`, o arquivo cujo `ScopeTree` produziu o
//! binding inicial) aborta com `None` assim que um arquivo já atravessado
//! NESTA cadeia reaparecer como alvo de um novo hop. Nenhuma cadeia
//! LEGÍTIMA (que sempre progride estritamente em direção a um Def real,
//! nunca "volta") revisita um arquivo já visitado nesta mesma busca — não há
//! falso positivo possível.
//!
//! ## Por que um LOOP, não recursão de pilha de verdade
//!
//! O brief pede uma resolução "recursiva" — implementado aqui como um loop
//! com estado mutável (`cur_binding`/`cur_file`) em vez de uma função que
//! chama a si mesma: mesmo efeito observável, sem risco de estouro de pilha
//! por cadeia de reexport anormalmente longa, e mais simples de instrumentar
//! com um único `HashSet` de proteção de ciclo (sem precisar passá-lo
//! adiante em cada chamada recursiva).
use crate::parse::FileFacts;
use crate::scopes::{Binding, BindingTarget};
use cartoengram_graph::{Interner, NodeLabel, StrId};
use hashbrown::{HashMap, HashSet};

/// Resultado de `resolve_binding_recursive` — carrega `target_file` (além do
/// índice global/label) porque `free_calls::resolve_scope_hit` precisa dele
/// para computar `reason` via comparação de arquivo (`file_reason`);
/// `receiver_calls::resolve_class_binding` usa só `global`/`label`.
pub(crate) struct RecursiveBindingHit {
    pub global: u32,
    pub target_file: usize,
    pub label: NodeLabel,
}

/// Resolve `binding` (obtido de `ScopeTree::lookup` em `origin_file`) até um
/// Def real, seguindo `BindingTarget::ImportedFrom` — com fallback em
/// `import_bindings[target_file]` (`ImportGraphOutput::module_bindings`,
/// Task 6) quando `name` não é um def LITERAL do arquivo-alvo (padrão
/// "barrel file" — ver docstring do módulo). `BindingTarget::Def` é
/// terminal (mesmo comportamento de antes do fix: resolve direto, sem
/// fallback — usado quando o binding original já é local ao próprio
/// arquivo). `BindingTarget::NamespaceOf` nunca resolve a um Def único
/// (mesmo comportamento de antes do fix) — um namespace import não é, ele
/// mesmo, uma def endereçável.
///
/// `interner` precisa ser mutável porque `name` (o texto cru do
/// `BindingTarget::ImportedFrom`, um `String`) precisa virar `StrId` para
/// comparar com as chaves já internadas de `import_bindings[target_file]`
/// (mesma convenção de internar-para-comparar já usada nos `try_*` deste
/// arquivo/`free_calls.rs`).
pub(crate) fn resolve_binding_recursive(
    binding: Binding,
    origin_file: usize,
    facts: &[FileFacts],
    offsets: &[u32],
    rel_path_index: &HashMap<&str, usize>,
    import_bindings: &[Vec<(StrId, Binding)>],
    interner: &mut Interner,
) -> Option<RecursiveBindingHit> {
    let mut visited: HashSet<usize> = HashSet::new();
    visited.insert(origin_file);
    let mut cur_binding = binding;
    let mut cur_file = origin_file;
    loop {
        match cur_binding.target {
            BindingTarget::Def(local_idx) => {
                let d = facts[cur_file].defs.get(local_idx)?;
                return Some(RecursiveBindingHit {
                    global: offsets[cur_file] + local_idx as u32,
                    target_file: cur_file,
                    label: d.label,
                });
            }
            BindingTarget::ImportedFrom { file, name } => {
                let &target_file = rel_path_index.get(file.as_str())?;
                if let Some((local_idx, d)) = facts[target_file]
                    .defs
                    .iter()
                    .enumerate()
                    .find(|(_, d)| d.name == name)
                {
                    return Some(RecursiveBindingHit {
                        global: offsets[target_file] + local_idx as u32,
                        target_file,
                        label: d.label,
                    });
                }
                // Fallback (o fix): `name` não é def literal em
                // `target_file` — pode ser um binding materializado por
                // reexport/wildcard (Task 6) dentro do PRÓPRIO
                // `import_bindings[target_file]`. Protege contra ciclo
                // ANTES de seguir adiante (ver docstring do módulo).
                if !visited.insert(target_file) {
                    return None;
                }
                let name_id = interner.intern(&name);
                let next = import_bindings
                    .get(target_file)
                    .and_then(|bs| bs.iter().rev().find(|(k, _)| *k == name_id))
                    .map(|(_, b)| b.clone())?;
                cur_binding = next;
                cur_file = target_file;
            }
            BindingTarget::NamespaceOf(_) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::Lang;
    use crate::scopes::BindingOrigin;
    use hashbrown::HashMap as HbHashMap;

    fn file_with_defs(rel_path: &str, def_names: &[&str]) -> FileFacts {
        use crate::parse::DefFact;
        use cartoengram_graph::NodeLabel;
        FileFacts {
            rel_path: rel_path.to_string(),
            lang: Lang::TypeScript,
            loc: 1,
            defs: def_names
                .iter()
                .map(|n| DefFact {
                    label: NodeLabel::Function,
                    name: n.to_string(),
                    start_line: 1,
                    end_line: 1,
                    exported: true,
                    arg_count: None,
                    start_byte: 0,
                    end_byte: 1,
                    heritage: Vec::new(),
                })
                .collect(),
            refs: Vec::new(),
            imports: Vec::new(),
            scopes: Vec::new(),
            impl_blocks: Vec::new(),
            decorators: Vec::new(),
            fetch_calls: Vec::new(),
            syntax_errors: false,
            jsx_call_sites: 0,
        }
    }

    fn offsets_for(facts: &[FileFacts]) -> Vec<u32> {
        let mut offsets = Vec::with_capacity(facts.len());
        let mut acc = 0u32;
        for f in facts {
            offsets.push(acc);
            acc += f.defs.len() as u32;
        }
        offsets
    }

    fn rel_path_index(facts: &[FileFacts]) -> HbHashMap<&str, usize> {
        facts
            .iter()
            .enumerate()
            .map(|(i, f)| (f.rel_path.as_str(), i))
            .collect()
    }

    // --- Def direto (mesmo comportamento de antes do fix, sem nenhum hop) ---

    #[test]
    fn def_target_resolves_directly_without_recursion() {
        let facts = vec![file_with_defs("a.ts", &["foo"])];
        let offsets = offsets_for(&facts);
        let rpi = rel_path_index(&facts);
        let mut interner = Interner::new();
        let binding = Binding {
            target: BindingTarget::Def(0),
            origin: BindingOrigin::Local,
        };
        let hit = resolve_binding_recursive(
            binding,
            0,
            &facts,
            &offsets,
            &rpi,
            &[Vec::new()],
            &mut interner,
        )
        .expect("Def local deveria resolver direto");
        assert_eq!(hit.global, 0);
        assert_eq!(hit.target_file, 0);
    }

    // --- NamespaceOf nunca resolve (mesmo comportamento de antes do fix) ---

    #[test]
    fn namespace_of_target_never_resolves() {
        let facts = vec![file_with_defs("a.ts", &[])];
        let offsets = offsets_for(&facts);
        let rpi = rel_path_index(&facts);
        let mut interner = Interner::new();
        let binding = Binding {
            target: BindingTarget::NamespaceOf("b.ts".to_string()),
            origin: BindingOrigin::Namespace,
        };
        let hit = resolve_binding_recursive(
            binding,
            0,
            &facts,
            &offsets,
            &rpi,
            &[Vec::new()],
            &mut interner,
        );
        assert!(hit.is_none());
    }

    // --- ImportedFrom literal (1 hop, sem fallback — já existia antes do
    // fix) ---

    #[test]
    fn imported_from_resolves_literal_def_without_fallback() {
        let facts = vec![
            file_with_defs("a.ts", &[]),
            file_with_defs("b.ts", &["foo"]),
        ];
        let offsets = offsets_for(&facts);
        let rpi = rel_path_index(&facts);
        let mut interner = Interner::new();
        let binding = Binding {
            target: BindingTarget::ImportedFrom {
                file: "b.ts".to_string(),
                name: "foo".to_string(),
            },
            origin: BindingOrigin::Import,
        };
        let hit = resolve_binding_recursive(
            binding,
            0,
            &facts,
            &offsets,
            &rpi,
            &[Vec::new(), Vec::new()],
            &mut interner,
        )
        .expect("def literal em b.ts deveria resolver");
        assert_eq!(hit.global, offsets[1]);
        assert_eq!(hit.target_file, 1);
    }

    // --- O FIX: barrel sem defs próprios, fallback em module_bindings até
    // achar o Def real 2 hops adiante ---

    #[test]
    fn imported_from_falls_back_into_module_bindings_through_barrel_chain() {
        // consumer.ts importa "foo" de barrel.ts (ImportedFrom{barrel,foo});
        // barrel.ts NÃO define "foo" (nenhum DefFact) — só reexporta de
        // shape.ts (module_bindings[barrel] tem foo -> ImportedFrom{shape,
        // foo}, materializado pela Task 6 via Wildcard/Reexport); shape.ts
        // define "foo" literalmente. 2 hops totais, 1 deles via fallback.
        let facts = vec![
            file_with_defs("consumer.ts", &[]),
            file_with_defs("barrel.ts", &[]), // sem defs — o cerne do bug
            file_with_defs("shape.ts", &["foo"]),
        ];
        let offsets = offsets_for(&facts);
        let rpi = rel_path_index(&facts);
        let mut interner = Interner::new();
        let foo_key = interner.intern("foo");
        let import_bindings = vec![
            Vec::new(),
            vec![(
                foo_key,
                Binding {
                    target: BindingTarget::ImportedFrom {
                        file: "shape.ts".to_string(),
                        name: "foo".to_string(),
                    },
                    origin: BindingOrigin::Wildcard,
                },
            )],
            Vec::new(),
        ];
        let binding = Binding {
            target: BindingTarget::ImportedFrom {
                file: "barrel.ts".to_string(),
                name: "foo".to_string(),
            },
            origin: BindingOrigin::Import,
        };
        let hit = resolve_binding_recursive(
            binding,
            0,
            &facts,
            &offsets,
            &rpi,
            &import_bindings,
            &mut interner,
        )
        .expect("fallback em module_bindings[barrel] deveria achar shape.foo");
        assert_eq!(hit.global, offsets[2]);
        assert_eq!(hit.target_file, 2);
    }

    // --- Proteção de ciclo: 2 arquivos importando o MESMO nome um do outro,
    // nome nunca definido em lugar nenhum — a recursão TERMINA (None), não
    // trava ---

    #[test]
    fn cyclic_fallback_terminates_with_none_instead_of_looping_forever() {
        // a.ts importa X de b.ts (residual, nunca literal); b.ts importa X
        // de a.ts (idem) — nenhum dos dois jamais define X. Simula o caso
        // que a Task 6 NÃO protege (`Named`/`Alias` são materializados sem
        // validação, só `Reexport` passa pelo fixpoint com SCC — ver
        // docstring do módulo).
        let facts = vec![file_with_defs("a.ts", &[]), file_with_defs("b.ts", &[])];
        let offsets = offsets_for(&facts);
        let rpi = rel_path_index(&facts);
        let mut interner = Interner::new();
        let x_key = interner.intern("X");
        let import_bindings = vec![
            vec![(
                x_key,
                Binding {
                    target: BindingTarget::ImportedFrom {
                        file: "b.ts".to_string(),
                        name: "X".to_string(),
                    },
                    origin: BindingOrigin::Import,
                },
            )],
            vec![(
                x_key,
                Binding {
                    target: BindingTarget::ImportedFrom {
                        file: "a.ts".to_string(),
                        name: "X".to_string(),
                    },
                    origin: BindingOrigin::Import,
                },
            )],
        ];
        // Ponto de entrada: um `ScopeTree::lookup` em a.ts (origin_file=0)
        // achou o binding "X" -> ImportedFrom{b.ts, X} (o binding do
        // PRÓPRIO a.ts, não o de dentro de import_bindings[0] usado no
        // fallback — mesma forma que `hit.binding` chegaria de
        // `ScopeTree::lookup` na chamada real).
        let binding = Binding {
            target: BindingTarget::ImportedFrom {
                file: "b.ts".to_string(),
                name: "X".to_string(),
            },
            origin: BindingOrigin::Import,
        };
        let hit = resolve_binding_recursive(
            binding,
            0,
            &facts,
            &offsets,
            &rpi,
            &import_bindings,
            &mut interner,
        );
        // Termina (não trava o test runner) e corretamente reporta "não
        // resolvido" — nenhum Def real existe em lugar nenhum da cadeia.
        assert!(hit.is_none());
    }
}
