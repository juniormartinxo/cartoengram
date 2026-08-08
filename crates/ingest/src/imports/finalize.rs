//! Materialização de bindings de import (SP3 Task 6) — última fase da
//! resolução de imports. `imports::paths` (Task 5) decide PARA QUAL
//! arquivo um `source` cru de import aponta; esta fase decide O QUE fica
//! visível a partir disso: `Binding`s (reaproveitando os tipos de
//! `scopes.rs`, Task 4 — nenhum tipo novo paralelo é definido aqui),
//! entradas de `namespace_targets` e arestas `IMPORTS` (`import_edges`)
//! entre arquivos.
//!
//! Duas famílias de import, tratadas de formas bem diferentes:
//!
//! - **Sem dependência entre arquivos** (Named/Alias/Namespace/Wildcard):
//!   a materialização de cada uma depende só do PRÓPRIO arquivo-alvo já
//!   resolvido (`PathResolution::Resolved`) e, no caso de Wildcard, dos
//!   `DefFact`s (estáticos, não mudam durante esta fase) desse alvo —
//!   nunca dependem do estado de bindings JÁ CALCULADO de outro arquivo.
//!   Resolvidas em uma única passada linear sobre `facts`, em qualquer
//!   ordem.
//! - **Reexport** — a ÚNICA que encadeia: "A reexporta X de B" só termina
//!   de verdade quando sabemos o que B faz com X (B define localmente? B
//!   também reexporta de C?). Isso cria uma dependência arquivo→arquivo que
//!   precisa ser processada na ordem certa (quem não depende de ninguém
//!   primeiro) — e pode ciclar (A reexporta de B, B reexporta de A).
//!   Resolvido via Tarjan SCC (iterativo, sem recursão — Global Constraints
//!   do plano SP3: arquivos podem ser milhares, recursão estouraria a
//!   pilha) + fixpoint bounded dentro de cada componente.
//!
//! ## Ordem de processamento (reverse-topológica) via Tarjan
//!
//! O grafo usado por Tarjan é o MESMO conjunto de arestas de `import_edges`
//! (todo import cujo `PathResolution` resolveu a um arquivo, exceto
//! `DynamicUnresolved` — ver `finalize_imports`) — decisão deliberada de
//! reuso: incluir arestas que não são de Reexport (Named/Namespace/
//! Wildcard/DynamicResolved/SideEffect) só torna alguns componentes um
//! pouco maiores do que o estritamente necessário para resolver cadeias de
//! reexport; como o fixpoint dentro de um componente sem NENHUM reexport
//! pendente simplesmente não faz nada (a lista de pendências daquele
//! componente fica vazia), isso é inofensivo — nunca reduz o bound abaixo
//! do necessário, só ocasionalmente o deixa maior do que o mínimo teórico.
//!
//! Tarjan (implementação clássica com pilha de trabalho explícita, sem
//! recursão) entrega SCCs na ordem em que elas terminam — propriedade
//! padrão do algoritmo: se há uma aresta `i → j` entre componentes
//! DIFERENTES, o componente de `j` termina (é emitido) ANTES do de `i`
//! (arestas cruzadas para um componente já fechado, com `on_stack[w] ==
//! false`, são ignoradas no cálculo de `lowlink`, então nunca "seguram" a
//! finalização do componente de `i`). Essa é EXATAMENTE a ordem que
//! precisamos: para resolver o reexport de `i` (que aponta pra `j`), `j`
//! precisa já estar com seus bindings prontos — e `j` sempre aparece antes
//! na lista `sccs`, contanto que `i` e `j` estejam em componentes
//! diferentes. Se estiverem no MESMO componente (ciclo de verdade), ver o
//! fixpoint abaixo.
//!
//! ## Fixpoint bounded dentro de um SCC
//!
//! Componente trivial (1 arquivo, sem self-loop): 1 única passada sempre
//! basta — todas as dependências (se houver) já estão em componentes
//! anteriores, logo já estão estáveis. Componente não-trivial (ciclo de
//! verdade: tamanho > 1, ou 1 arquivo que reexporta de si mesmo): repete a
//! tentativa de resolução de cada reexport PENDENTE do componente até no
//! máximo `N = número de arestas internas ao componente` (arestas de
//! `import_edges` com as duas pontas dentro do mesmo SCC) — pára mais cedo
//! se uma passada inteira não resolver nada de novo (convergência). O que
//! não resolver dentro do bound fica definitivamente não-resolvido (conta
//! em `unresolved_imports`, nunca aparece em `module_bindings`) — nunca é
//! erro, nunca trava.
//!
//! **Desvio documentado da fórmula literal do brief**: para um componente
//! trivial sem nenhuma aresta interna, `N` literal seria `0` (zero
//! passadas) — o que jamais processaria nada, nem os casos trivialíssimos
//! sem ciclo nenhum. Usamos `N.max(1)` para sempre garantir pelo menos 1
//! tentativa, mesmo em componentes sem ciclo algum (ver relatório da Task 6
//! para a discussão completa).
//!
//! Oráculo: `gitnexus-shared/src/scope-resolution/finalize-algorithm.ts`
//! (não presente neste repositório — port guiado só pelo brief/plano SP3;
//! ver relatório da Task 6 para as decisões de design tomadas sem acesso ao
//! TS original, em especial a granularidade de `unresolved_imports`).

use crate::parse::{FileFacts, ImportKind};
use crate::scopes::{Binding, BindingOrigin, BindingTarget};
use cartoengram_graph::{Interner, StrId};
use hashbrown::HashSet;

use super::paths::PathResolution;

/// Saída de `finalize_imports` — índices (`usize`) sempre se referem à
/// MESMA ordem de `facts`/`resolutions` passada pelo chamador (mesma
/// convenção de `PathResolution::Resolved`, Task 5).
pub struct ImportGraphOutput {
    /// Por arquivo: bindings vindos de imports (nunca `BindingOrigin::Local`
    /// — esses são responsabilidade de outra fase, fora do escopo desta
    /// task; ver docstring do módulo `scopes.rs`). Chave = nome LOCAL sob o
    /// qual o binding fica visível no arquivo (alias, quando houver).
    pub module_bindings: Vec<Vec<(StrId, Binding)>>,
    /// Por arquivo: nome-de-namespace (mesma chave usada em
    /// `module_bindings` para o binding `NamespaceOf` correspondente) →
    /// índice do arquivo-alvo. Redundante com `NamespaceOf(rel_path)` do
    /// `Binding` (mesma informação, formato mais direto de consumir por
    /// índice em vez de string) — só populado por `ImportKind::Namespace`.
    pub namespace_targets: Vec<Vec<(StrId, usize)>>,
    /// Pares `(from_file, to_file)` dedupados — uma aresta por par, mesmo
    /// que múltiplos imports do mesmo arquivo apontem pro mesmo alvo.
    /// Inclui todo import cujo `PathResolution` resolveu a um arquivo,
    /// EXCETO `ImportKind::DynamicUnresolved` (nunca gera aresta,
    /// incondicionalmente — ver `finalize_imports`).
    pub import_edges: Vec<(usize, usize)>,
    /// Contagem de tentativas de binding (uma por nome importado —
    /// `ImportedName` — para Named/Alias/Reexport; uma por `ImportFact`
    /// para Namespace/Wildcard, que não têm essa granularidade) que NUNCA
    /// viraram uma entrada em `module_bindings`: path não resolveu
    /// (`HandledUnresolved`/`Unhandled`) ou — só para Reexport — a cadeia
    /// não convergiu dentro do bound do fixpoint. Imports que nunca geram
    /// binding por design (`DynamicResolved`/`SideEffect`/
    /// `DynamicUnresolved`) nunca contam aqui, resolvidos ou não — ver
    /// relatório da Task 6 para a justificativa desta escolha.
    pub unresolved_imports: u32,
}

/// Um reexport ainda não resolvido, coletado na primeira passada de
/// `finalize_imports` — resolvido depois, na ordem certa, por
/// `resolve_pending_reexports`.
struct PendingReexport {
    /// Arquivo que faz o reexport (dono do binding final).
    file: usize,
    /// Chave local (alias vence) sob a qual o binding fica visível em
    /// `file`.
    local_key: StrId,
    /// Arquivo de onde o nome é reexportado.
    target: usize,
    /// Nome como conhecido no `target` — NUNCA o alias local (que só
    /// importa pra `local_key`); é o que precisa bater com um
    /// `DefFact::name` ou uma chave já resolvida em
    /// `module_bindings[target]`.
    source_name: String,
}

pub fn finalize_imports(
    facts: &[FileFacts],
    resolutions: &[Vec<PathResolution>],
    interner: &mut Interner,
) -> ImportGraphOutput {
    let n = facts.len();
    let mut module_bindings: Vec<Vec<(StrId, Binding)>> = vec![Vec::new(); n];
    let mut namespace_targets: Vec<Vec<(StrId, usize)>> = vec![Vec::new(); n];
    let mut edge_set: HashSet<(usize, usize)> = HashSet::new();
    let mut import_edges: Vec<(usize, usize)> = Vec::new();
    let mut unresolved_imports: u32 = 0;
    let mut pending: Vec<PendingReexport> = Vec::new();

    for (i, ff) in facts.iter().enumerate() {
        for (j, fact) in ff.imports.iter().enumerate() {
            // `DynamicUnresolved` nunca gera aresta nem binding, mesmo que
            // (por acidente ou entrada malformada) `resolutions[i][j]`
            // diga `Resolved` — checado ANTES de olhar a resolução, de
            // propósito (ver teste
            // `dynamic_unresolved_never_produces_edge_or_binding_even_if_path_would_resolve`).
            if fact.kind == ImportKind::DynamicUnresolved {
                continue;
            }
            let res = resolutions
                .get(i)
                .and_then(|v| v.get(j))
                .copied()
                .unwrap_or(PathResolution::Unhandled);
            let target = match res {
                PathResolution::Resolved(t) => Some(t),
                PathResolution::HandledUnresolved | PathResolution::Unhandled => None,
            };
            if let Some(t) = target {
                if edge_set.insert((i, t)) {
                    import_edges.push((i, t));
                }
            }
            match fact.kind {
                ImportKind::Named | ImportKind::Alias => {
                    for nm in &fact.names {
                        let local_key = interner.intern(nm.alias.as_deref().unwrap_or(&nm.name));
                        match target {
                            Some(t) => {
                                module_bindings[i].push((
                                    local_key,
                                    Binding {
                                        target: BindingTarget::ImportedFrom {
                                            file: facts[t].rel_path.clone(),
                                            name: nm.name.clone(),
                                        },
                                        origin: BindingOrigin::Import,
                                    },
                                ));
                            }
                            None => unresolved_imports += 1,
                        }
                    }
                }
                ImportKind::Namespace => {
                    if let Some(nm) = fact.names.first() {
                        let local_key = interner.intern(nm.alias.as_deref().unwrap_or(&nm.name));
                        match target {
                            Some(t) => {
                                module_bindings[i].push((
                                    local_key,
                                    Binding {
                                        target: BindingTarget::NamespaceOf(
                                            facts[t].rel_path.clone(),
                                        ),
                                        origin: BindingOrigin::Namespace,
                                    },
                                ));
                                namespace_targets[i].push((local_key, t));
                            }
                            None => unresolved_imports += 1,
                        }
                    }
                    // `fact.names` vazio: caso defensivo do parser (ver
                    // `parse.rs`) — nada a fazer, não conta como
                    // unresolved (nunca houve tentativa de binding, com ou
                    // sem path resolvido).
                }
                ImportKind::Wildcard => match target {
                    Some(t) => {
                        for def in facts[t].defs.iter().filter(|d| d.exported) {
                            let local_key = interner.intern(&def.name);
                            module_bindings[i].push((
                                local_key,
                                Binding {
                                    target: BindingTarget::ImportedFrom {
                                        file: facts[t].rel_path.clone(),
                                        name: def.name.clone(),
                                    },
                                    origin: BindingOrigin::Wildcard,
                                },
                            ));
                        }
                    }
                    None => unresolved_imports += 1,
                },
                ImportKind::Reexport => {
                    for nm in &fact.names {
                        let local_key = interner.intern(nm.alias.as_deref().unwrap_or(&nm.name));
                        match target {
                            Some(t) => pending.push(PendingReexport {
                                file: i,
                                local_key,
                                target: t,
                                source_name: nm.name.clone(),
                            }),
                            None => unresolved_imports += 1,
                        }
                    }
                }
                // Aresta já adicionada acima quando resolvido; nunca geram
                // binding, por design (ver doc de `import_edges`).
                ImportKind::DynamicResolved | ImportKind::SideEffect => {}
                ImportKind::DynamicUnresolved => unreachable!("filtrado no topo do loop"),
            }
        }
    }

    let adj = build_adjacency(n, &import_edges);
    let sccs = tarjan_scc(n, &adj);
    resolve_pending_reexports(
        &sccs,
        &import_edges,
        &pending,
        facts,
        &mut module_bindings,
        &mut unresolved_imports,
        interner,
    );

    ImportGraphOutput {
        module_bindings,
        namespace_targets,
        import_edges,
        unresolved_imports,
    }
}

fn build_adjacency(n: usize, edges: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let mut adj = vec![Vec::new(); n];
    for &(a, b) in edges {
        adj[a].push(b);
    }
    adj
}

/// Tarjan SCC iterativo (pilha de trabalho explícita — SEM recursão, ver
/// doc do módulo: arquivos podem ser milhares, recursão estouraria a
/// pilha). Retorna as SCCs na ordem em que o algoritmo as fecha — que é
/// exatamente a ordem "dependências primeiro" que
/// `resolve_pending_reexports` precisa (ver doc do módulo para a
/// justificativa completa).
fn tarjan_scc(n: usize, adj: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut index_counter = 0usize;
    let mut indices: Vec<Option<usize>> = vec![None; n];
    let mut lowlink: Vec<usize> = vec![0; n];
    let mut on_stack: Vec<bool> = vec![false; n];
    let mut tstack: Vec<usize> = Vec::new();
    let mut sccs: Vec<Vec<usize>> = Vec::new();

    for start in 0..n {
        if indices[start].is_some() {
            continue;
        }
        // Pilha de trabalho explícita: cada frame é (nó, índice do
        // próximo vizinho a visitar em `adj[nó]`) — substitui a pilha de
        // chamadas recursivas do Tarjan clássico.
        let mut work: Vec<(usize, usize)> = vec![(start, 0)];
        indices[start] = Some(index_counter);
        lowlink[start] = index_counter;
        index_counter += 1;
        tstack.push(start);
        on_stack[start] = true;

        loop {
            let Some(&(v, pi)) = work.last() else {
                break;
            };
            if pi < adj[v].len() {
                work.last_mut().unwrap().1 += 1;
                let w = adj[v][pi];
                match indices[w] {
                    None => {
                        indices[w] = Some(index_counter);
                        lowlink[w] = index_counter;
                        index_counter += 1;
                        tstack.push(w);
                        on_stack[w] = true;
                        work.push((w, 0));
                    }
                    Some(w_index) if on_stack[w] => {
                        lowlink[v] = lowlink[v].min(w_index);
                    }
                    Some(_) => {
                        // `w` já pertence a uma SCC fechada (não está mais
                        // em `tstack`) — aresta cruzada pra componente já
                        // emitida, ignorada no cálculo de lowlink (padrão
                        // do algoritmo).
                    }
                }
            } else {
                work.pop();
                let v_low = lowlink[v];
                if let Some(&(parent, _)) = work.last() {
                    lowlink[parent] = lowlink[parent].min(v_low);
                }
                if v_low == indices[v].unwrap() {
                    let mut comp = Vec::new();
                    loop {
                        let w = tstack
                            .pop()
                            .expect("pilha do Tarjan não deveria esvaziar antes da raiz da SCC");
                        on_stack[w] = false;
                        comp.push(w);
                        if w == v {
                            break;
                        }
                    }
                    sccs.push(comp);
                }
            }
        }
    }
    sccs
}

/// Resolve todos os reexports pendentes, componente por componente, na
/// ordem entregue por `sccs` (dependências primeiro — ver doc do módulo).
/// Componente trivial (1 arquivo, sem self-loop): 1 passada sempre basta.
/// Componente não-trivial: fixpoint bounded (`N.max(1)` passadas, `N` =
/// arestas internas ao componente) — pára mais cedo se uma passada inteira
/// não resolver nada. O que sobrar não resolvido ao final vira
/// `unresolved_imports`, nunca pânico, nunca loop sem limite.
fn resolve_pending_reexports(
    sccs: &[Vec<usize>],
    edges: &[(usize, usize)],
    pending: &[PendingReexport],
    facts: &[FileFacts],
    module_bindings: &mut [Vec<(StrId, Binding)>],
    unresolved_imports: &mut u32,
    interner: &mut Interner,
) {
    let n = module_bindings.len();
    let mut file_scc = vec![0usize; n];
    for (scc_idx, comp) in sccs.iter().enumerate() {
        for &f in comp {
            file_scc[f] = scc_idx;
        }
    }
    let mut pending_by_scc: Vec<Vec<&PendingReexport>> = vec![Vec::new(); sccs.len()];
    for p in pending {
        pending_by_scc[file_scc[p.file]].push(p);
    }
    let mut internal_edges = vec![0usize; sccs.len()];
    for &(a, b) in edges {
        if file_scc[a] == file_scc[b] {
            internal_edges[file_scc[a]] += 1;
        }
    }

    for (scc_idx, items) in pending_by_scc.iter().enumerate() {
        if items.is_empty() {
            continue;
        }
        let bound = internal_edges[scc_idx].max(1);
        let mut done = vec![false; items.len()];
        for _pass in 0..bound {
            let mut progressed = false;
            for (idx, p) in items.iter().enumerate() {
                if done[idx] {
                    continue;
                }
                if let Some(binding) = resolve_one_reexport(p, facts, module_bindings, interner) {
                    module_bindings[p.file].push((p.local_key, binding));
                    done[idx] = true;
                    progressed = true;
                }
            }
            if !progressed {
                break;
            }
        }
        *unresolved_imports += done.iter().filter(|&&d| !d).count() as u32;
    }
}

/// Tenta resolver UM reexport pendente usando o estado ATUAL (pode incluir
/// bindings já materializados nesta mesma passada do fixpoint, de outros
/// reexports do mesmo componente). Dois casos terminais: (1) o alvo define
/// `source_name` localmente E exportado — vira o destino final; (2) o alvo
/// já tem, ele mesmo, um binding materializado (de QUALQUER origem —
/// Import/Namespace/Reexport/Wildcard) sob a chave `source_name` —
/// reaproveita o `target` desse binding, com origin forçado para
/// `Reexport` (do ponto de vista de quem chama, este é, por construção, um
/// reexport). Nenhum dos dois casos: ainda não dá pra saber (ou nunca vai
/// dar — cadeia realmente quebrada) — `None`, tentado de novo na próxima
/// passada do fixpoint (ou definitivamente não-resolvido, se essa era a
/// última).
fn resolve_one_reexport(
    p: &PendingReexport,
    facts: &[FileFacts],
    module_bindings: &[Vec<(StrId, Binding)>],
    interner: &mut Interner,
) -> Option<Binding> {
    let target_facts = &facts[p.target];
    if let Some(def) = target_facts
        .defs
        .iter()
        .find(|d| d.exported && d.name == p.source_name)
    {
        return Some(Binding {
            target: BindingTarget::ImportedFrom {
                file: target_facts.rel_path.clone(),
                name: def.name.clone(),
            },
            origin: BindingOrigin::Reexport,
        });
    }
    let source_key = interner.intern(&p.source_name);
    module_bindings[p.target]
        .iter()
        .rev()
        .find(|(k, _)| *k == source_key)
        .map(|(_, b)| Binding {
            target: b.target.clone(),
            origin: BindingOrigin::Reexport,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::Lang;
    use crate::parse::{DefFact, ImportFact, ImportedName};
    use cartoengram_graph::NodeLabel;

    fn file(rel_path: &str, defs: Vec<DefFact>, imports: Vec<ImportFact>) -> FileFacts {
        FileFacts {
            rel_path: rel_path.to_string(),
            lang: Lang::TypeScript,
            loc: 1,
            defs,
            refs: Vec::new(),
            imports,
            scopes: Vec::new(),
            impl_blocks: Vec::new(),
            decorators: Vec::new(),
            fetch_calls: Vec::new(),
            syntax_errors: false,
            jsx_call_sites: 0,
        }
    }

    fn def(name: &str, exported: bool) -> DefFact {
        DefFact {
            label: NodeLabel::Function,
            name: name.to_string(),
            start_line: 1,
            end_line: 1,
            exported,
            arg_count: None,
            start_byte: 0,
            end_byte: 1,
            heritage: Vec::new(),
        }
    }

    fn named(name: &str, alias: Option<&str>) -> ImportedName {
        ImportedName {
            name: name.to_string(),
            alias: alias.map(str::to_string),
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

    fn resolved(idx: usize) -> PathResolution {
        PathResolution::Resolved(idx)
    }

    // --- Named/Alias — semântica 1 (caso simples, sem cadeia) ---

    #[test]
    fn named_and_alias_imports_point_to_imported_from_with_local_alias_key() {
        let b = file("b.ts", vec![def("foo", true)], vec![]);
        let a = file(
            "a.ts",
            vec![],
            vec![
                import(ImportKind::Named, "./b", vec![named("foo", None)]),
                import(ImportKind::Alias, "./b", vec![named("bar", Some("baz"))]),
            ],
        );
        let facts = vec![a, b];
        let resolutions = vec![vec![resolved(1), resolved(1)], vec![]];
        let mut interner = Interner::new();
        let out = finalize_imports(&facts, &resolutions, &mut interner);

        let foo_key = interner.intern("foo");
        let baz_key = interner.intern("baz");
        assert_eq!(out.module_bindings[0].len(), 2);
        assert!(out.module_bindings[0].contains(&(
            foo_key,
            Binding {
                target: BindingTarget::ImportedFrom {
                    file: "b.ts".to_string(),
                    name: "foo".to_string(),
                },
                origin: BindingOrigin::Import,
            }
        )));
        assert!(out.module_bindings[0].contains(&(
            baz_key,
            Binding {
                target: BindingTarget::ImportedFrom {
                    file: "b.ts".to_string(),
                    name: "bar".to_string(),
                },
                origin: BindingOrigin::Import,
            }
        )));
        assert_eq!(out.unresolved_imports, 0);
        // Os dois imports resolvem pro MESMO alvo — 1 aresta só (dedup).
        assert_eq!(out.import_edges, vec![(0usize, 1usize)]);
    }

    // --- Namespace — semântica 1 ---

    #[test]
    fn namespace_import_creates_namespace_of_binding_and_namespace_target_entry() {
        let b = file("b.ts", vec![], vec![]);
        let a = file(
            "a.ts",
            vec![],
            vec![import(
                ImportKind::Namespace,
                "./b",
                vec![named("./b", Some("ns"))],
            )],
        );
        let facts = vec![a, b];
        let resolutions = vec![vec![resolved(1)], vec![]];
        let mut interner = Interner::new();
        let out = finalize_imports(&facts, &resolutions, &mut interner);

        let ns_key = interner.intern("ns");
        assert_eq!(
            out.module_bindings[0],
            vec![(
                ns_key,
                Binding {
                    target: BindingTarget::NamespaceOf("b.ts".to_string()),
                    origin: BindingOrigin::Namespace,
                }
            )]
        );
        assert_eq!(out.namespace_targets[0], vec![(ns_key, 1usize)]);
        assert_eq!(out.unresolved_imports, 0);
    }

    // --- Reexport — semântica 1 (cadeia de 3 níveis, fixpoint em DAG) ---

    #[test]
    fn reexport_chain_three_levels_flattens_to_final_definer() {
        // A reexporta X de B; B reexporta X de C; C reexporta X de D; D
        // define X. Prova que o fixpoint/ordem reverse-topo FLATTENA a
        // cadeia inteira: A, B e C devem apontar DIRETO pra D no final,
        // não só pro próximo vizinho da cadeia.
        let d = file("d.ts", vec![def("X", true)], vec![]);
        let c = file(
            "c.ts",
            vec![],
            vec![import(ImportKind::Reexport, "./d", vec![named("X", None)])],
        );
        let b = file(
            "b.ts",
            vec![],
            vec![import(ImportKind::Reexport, "./c", vec![named("X", None)])],
        );
        let a = file(
            "a.ts",
            vec![],
            vec![import(ImportKind::Reexport, "./b", vec![named("X", None)])],
        );
        let facts = vec![a, b, c, d]; // índices: a=0, b=1, c=2, d=3
        let resolutions = vec![
            vec![resolved(1)], // a -> b
            vec![resolved(2)], // b -> c
            vec![resolved(3)], // c -> d
            vec![],            // d
        ];
        let mut interner = Interner::new();
        let out = finalize_imports(&facts, &resolutions, &mut interner);

        let x_key = interner.intern("X");
        let expected = Binding {
            target: BindingTarget::ImportedFrom {
                file: "d.ts".to_string(),
                name: "X".to_string(),
            },
            origin: BindingOrigin::Reexport,
        };
        assert_eq!(out.module_bindings[0], vec![(x_key, expected.clone())]); // A
        assert_eq!(out.module_bindings[1], vec![(x_key, expected.clone())]); // B
        assert_eq!(out.module_bindings[2], vec![(x_key, expected)]); // C
        assert_eq!(out.unresolved_imports, 0);
    }

    // --- Reexport — semântica 2 (ciclo A<->B não trava) ---

    #[test]
    fn reexport_cycle_resolves_reachable_names_and_leaves_true_cycle_unresolved() {
        // A define Z (exportado) e reexporta Y de B (Y não existe em
        // lugar nenhum); B reexporta X de A (X não existe em lugar
        // nenhum) e reexporta Z de A (existe — deve resolver mesmo dentro
        // do MESMO SCC cíclico A<->B). Prova as 2 pontas: o fixpoint
        // resolve o que É possível dentro do ciclo (Z) e termina (não
        // trava) deixando o que é genuinamente circular (X, Y) como
        // não-resolvido, sem pânico nem loop infinito.
        let a = file(
            "a.ts",
            vec![def("Z", true)],
            vec![import(ImportKind::Reexport, "./b", vec![named("Y", None)])],
        );
        let b = file(
            "b.ts",
            vec![],
            vec![
                import(ImportKind::Reexport, "./a", vec![named("X", None)]),
                import(ImportKind::Reexport, "./a", vec![named("Z", None)]),
            ],
        );
        let facts = vec![a, b]; // a=0, b=1
        let resolutions = vec![
            vec![resolved(1)],              // a -> b (reexport de Y)
            vec![resolved(0), resolved(0)], // b -> a (X), b -> a (Z)
        ];
        let mut interner = Interner::new();
        let out = finalize_imports(&facts, &resolutions, &mut interner);

        let z_key = interner.intern("Z");
        assert_eq!(
            out.module_bindings[1],
            vec![(
                z_key,
                Binding {
                    target: BindingTarget::ImportedFrom {
                        file: "a.ts".to_string(),
                        name: "Z".to_string(),
                    },
                    origin: BindingOrigin::Reexport,
                }
            )]
        );
        assert!(out.module_bindings[0].is_empty());
        assert_eq!(out.unresolved_imports, 2);
        assert_eq!(out.import_edges.len(), 2);
        assert!(out.import_edges.contains(&(0, 1)));
        assert!(out.import_edges.contains(&(1, 0)));
    }

    #[test]
    fn reexport_ring_cycle_with_no_definitions_terminates_fully_unresolved() {
        // Anel de 4 arquivos, cada um reexportando um nome DIFERENTE do
        // próximo, nenhum jamais definido em lugar nenhum — ciclo puro,
        // sem NENHUMA saída possível. Prova que o fixpoint bounded TERMINA
        // (o teste completa, não trava) mesmo no pior caso (nada resolve,
        // nunca).
        let make = |rel: &str, next_source: &str, name: &str| {
            file(
                rel,
                vec![],
                vec![import(
                    ImportKind::Reexport,
                    next_source,
                    vec![named(name, None)],
                )],
            )
        };
        let facts = vec![
            make("f0.ts", "./f1", "n0"), // 0 -> 1
            make("f1.ts", "./f2", "n1"), // 1 -> 2
            make("f2.ts", "./f3", "n2"), // 2 -> 3
            make("f3.ts", "./f0", "n3"), // 3 -> 0
        ];
        let resolutions = vec![
            vec![resolved(1)],
            vec![resolved(2)],
            vec![resolved(3)],
            vec![resolved(0)],
        ];
        let mut interner = Interner::new();
        let out = finalize_imports(&facts, &resolutions, &mut interner);

        assert_eq!(out.unresolved_imports, 4);
        for bindings in &out.module_bindings {
            assert!(bindings.is_empty());
        }
        assert_eq!(out.import_edges.len(), 4);
    }

    // --- Wildcard — semântica 1 ---

    #[test]
    fn wildcard_expands_only_exported_defs_from_target() {
        let target = file(
            "lib.ts",
            vec![def("foo", true), def("bar", true), def("secret", false)],
            vec![],
        );
        let importer = file(
            "app.ts",
            vec![],
            vec![import(ImportKind::Wildcard, "./lib", vec![])],
        );
        let facts = vec![importer, target];
        let resolutions = vec![vec![resolved(1)], vec![]];
        let mut interner = Interner::new();
        let out = finalize_imports(&facts, &resolutions, &mut interner);

        let foo_key = interner.intern("foo");
        let bar_key = interner.intern("bar");
        let mut got: Vec<StrId> = out.module_bindings[0].iter().map(|(k, _)| *k).collect();
        got.sort();
        let mut want = vec![foo_key, bar_key];
        want.sort();
        assert_eq!(got, want);
        assert!(
            out.module_bindings[0]
                .iter()
                .all(|(_, b)| b.origin == BindingOrigin::Wildcard)
        );
        assert_eq!(out.unresolved_imports, 0);
    }

    // --- Non-binding kinds — semântica 3 ---

    #[test]
    fn dynamic_unresolved_never_produces_edge_or_binding_even_if_path_would_resolve() {
        let target = file("t.ts", vec![], vec![]);
        let importer = file(
            "app.ts",
            vec![],
            vec![import(ImportKind::DynamicUnresolved, "someExpr", vec![])],
        );
        let facts = vec![importer, target];
        // Resolução propositalmente diz `Resolved` — prova que o kind
        // vence incondicionalmente, ignorando o que a resolução diz.
        let resolutions = vec![vec![resolved(1)], vec![]];
        let mut interner = Interner::new();
        let out = finalize_imports(&facts, &resolutions, &mut interner);

        assert!(out.import_edges.is_empty());
        assert!(out.module_bindings[0].is_empty());
        assert_eq!(out.unresolved_imports, 0);
    }

    #[test]
    fn dynamic_resolved_and_side_effect_produce_edge_without_binding() {
        let target1 = file("feature.ts", vec![], vec![]);
        let target2 = file("polyfill.ts", vec![], vec![]);
        let importer = file(
            "app.ts",
            vec![],
            vec![
                import(ImportKind::DynamicResolved, "./feature", vec![]),
                import(ImportKind::SideEffect, "./polyfill", vec![]),
            ],
        );
        let facts = vec![importer, target1, target2];
        let resolutions = vec![vec![resolved(1), resolved(2)], vec![], vec![]];
        let mut interner = Interner::new();
        let out = finalize_imports(&facts, &resolutions, &mut interner);

        assert!(out.module_bindings[0].is_empty());
        assert_eq!(out.import_edges.len(), 2);
        assert!(out.import_edges.contains(&(0, 1)));
        assert!(out.import_edges.contains(&(0, 2)));
        assert_eq!(out.unresolved_imports, 0);
    }

    #[test]
    fn unresolved_path_for_named_import_counts_and_produces_no_binding_or_edge() {
        let importer = file(
            "app.ts",
            vec![],
            vec![import(
                ImportKind::Named,
                "some-package",
                vec![named("foo", None)],
            )],
        );
        let facts = vec![importer];
        let resolutions = vec![vec![PathResolution::HandledUnresolved]];
        let mut interner = Interner::new();
        let out = finalize_imports(&facts, &resolutions, &mut interner);

        assert!(out.module_bindings[0].is_empty());
        assert!(out.import_edges.is_empty());
        assert_eq!(out.unresolved_imports, 1);
    }

    // --- import_edges — semântica 4 (dedup) ---

    #[test]
    fn import_edges_dedup_multiple_imports_to_same_target() {
        let target = file("b.ts", vec![def("a", true), def("c", true)], vec![]);
        let importer = file(
            "a.ts",
            vec![],
            vec![
                import(ImportKind::Named, "./b", vec![named("a", None)]),
                import(ImportKind::Named, "./b", vec![named("c", None)]),
            ],
        );
        let facts = vec![importer, target];
        let resolutions = vec![vec![resolved(1), resolved(1)], vec![]];
        let mut interner = Interner::new();
        let out = finalize_imports(&facts, &resolutions, &mut interner);

        assert_eq!(out.import_edges, vec![(0usize, 1usize)]);
        assert_eq!(out.module_bindings[0].len(), 2);
    }
}
