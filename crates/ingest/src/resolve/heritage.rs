//! Resolução de heranças (SP3 Task 7): para cada `DefFact` com `heritage`
//! não-vazio, resolve cada nome cru via `ScopeTree::lookup` (bindings locais
//! e de import, ambos materializados por esta task — ver
//! `build_tree_with_bindings` abaixo) e emite arestas EXTENDS/IMPLEMENTS.
//!
//! Nome não resolvido ⇒ supressão (sem aresta, sem entrada em `parents`),
//! mas o site ainda entra em `handled_sites` incondicionalmente (contrato
//! I2 do plano SP3: sites de herança são marcados mesmo quando não
//! resolvidos, para o resolvedor genérico de fallback — Task 11 — nunca
//! tentar re-resolver heranças).
//!
//! ## Índice global de def (`u32` em `ResolvedEdge`/`parents`)
//!
//! `parents`/`ResolvedEdge` precisam referenciar defs que podem estar em
//! arquivos DIFERENTES (herança via import) — um índice `usize` local a
//! `FileFacts::defs` não basta sozinho. Decisão: um índice GLOBAL, flat,
//! sobre TODOS os defs de TODOS os arquivos, na ordem natural (arquivo,
//! depois def dentro do arquivo) — `global_id(file, def) = offset[file] +
//! def`, onde `offset[file]` = soma de `defs.len()` dos arquivos
//! anteriores. `parents` tem uma entrada por def GLOBAL (não só por classe)
//! — defs que não são classe/interface/struct/enum/trait simplesmente nunca
//! aparecem como origem de uma aresta e ficam com `Vec::new()`; manter o
//! vetor no tamanho do total de defs (em vez de só das classes) evita uma
//! segunda tabela de tradução "índice de classe → índice de def" que
//! nenhum consumidor (Task 8, MRO) precisou até agora.
//!
//! ## `SiteId`
//!
//! Um site de herança é UM nome cru dentro de `DefFact.heritage` — a
//! granularidade mais fina possível, já que cada nome resolve
//! independentemente dos demais (`class C(A, B)` tem 2 sites, não 1).
//! `SiteId { file, def, heritage_idx }` identifica exatamente essa tripla:
//! arquivo, def dentro do arquivo (índice local, não global — mantém
//! `SiteId` utilizável mesmo antes de qualquer cálculo de offset) e posição
//! do nome dentro do `Vec<String>` de `heritage`.
//!
//! ## `ResolvedEdge`
//!
//! `reason` é sempre a constante `"scope-resolution: inherits"` (ver
//! correção do controlador ao brief: `<lang>-structural-implements` é um
//! mecanismo de detecção estrutural/duck-typing usado só por linguagens sem
//! palavra-chave explícita de herança — Go, no oráculo — fora de escopo do
//! cartoengram v1 inteiro, não só desta task). `ty` reaproveita
//! `cartoengram_graph::EdgeType` (só os variantes `Extends`/`Implements` são
//! produzidos aqui) em vez de um enum paralelo — o mesmo tipo que
//! `build.rs` já usa para toda aresta do grafo.
//!
//! ## Bindings locais — por que esta task os materializa
//!
//! `scopes.rs` (Task 4) documenta que só quem for USAR a árvore de verdade
//! decide o que vira binding (YAGNI da Task 4: nenhuma materialização
//! automática). Esta é a primeira task a precisar de bindings `Local` reais
//! — `build_tree_with_bindings` registra TODO `DefFact` do arquivo (não só
//! classes) no escopo ENVOLVENTE (não no escopo que a própria def forma,
//! quando ela forma um — uma classe não é visível DENTRO do próprio corpo
//! pelo nome). Registrar todos os defs (não só os "elegíveis" a alvo de
//! herança) é deliberado: mantém a lógica simples e uniforme, e é
//! inofensivo — `lookup` já não filtra por kind (hard shadow "de propósito",
//! ver docstring de `ScopeTree::lookup`); a discriminação do tipo certo de
//! alvo (Class/Interface/Struct/Enum/Trait) acontece DEPOIS da resolução,
//! olhando o `NodeLabel` do def resolvido.
//!
//! Bindings de import (`module_bindings` de `imports::finalize`) são
//! inseridos no escopo RAIZ (`ScopeTree::root`) do arquivo importador —
//! imports são sempre bindings de módulo nesta pipeline (nenhuma
//! granularidade de escopo aninhado é capturada por `ImportFact`).

use crate::parse::{DefFact, FileFacts, scope_kind_for_label};
use crate::scopes::{Binding, BindingTarget, LookupHit, ScopeId, ScopeTree};
use cartoengram_graph::{EdgeType, Interner, NodeLabel, StrId};
use hashbrown::{HashMap, HashSet};

/// Reason fixo de toda aresta emitida por este módulo — ver docstring do
/// módulo para a justificativa de não haver um segundo reason
/// (`-structural-implements`) aqui.
pub const REASON_INHERITS: &str = "scope-resolution: inherits";

/// Confidence fixo de toda aresta emitida por este módulo.
pub const HERITAGE_CONFIDENCE: u8 = 85;

/// Site de herança bruto — um nome dentro de `DefFact.heritage` de uma def
/// de um arquivo específico. Ver docstring do módulo para a granularidade
/// escolhida.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SiteId {
    /// Índice do arquivo em `facts` (mesma convenção usada por
    /// `imports::finalize`/`imports::paths`).
    pub file: usize,
    /// Índice da def (a que herda) em `facts[file].defs`.
    pub def: usize,
    /// Índice do nome cru dentro de `facts[file].defs[def].heritage`.
    pub heritage_idx: usize,
}

/// Uma aresta de herança resolvida — `source`/`target` são índices GLOBAIS
/// de def (ver docstring do módulo), nunca índices locais a um arquivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedEdge {
    /// Def que herda (classe/struct/etc. com a cláusula de heritage).
    pub source: u32,
    /// Def resolvida do pai (superclasse/interface/trait).
    pub target: u32,
    /// `Extends` ou `Implements` — nunca outro variante (ver
    /// `edge_type_for_target_label`).
    pub ty: EdgeType,
    pub confidence: u8,
    pub reason: &'static str,
}

/// Saída de `resolve_heritage`.
pub struct HeritageOutput {
    /// EXTENDS (classe→classe) e IMPLEMENTS (classe→interface/trait),
    /// confidence 85 — uma entrada por nome de heritage RESOLVIDO (nomes
    /// não resolvidos não geram entrada aqui — supressão).
    pub edges: Vec<ResolvedEdge>,
    /// Por def GLOBAL: índices (também globais) dos pais resolvidos, NA
    /// ORDEM de declaração do heritage cru (`class C(A, B)` ⇒ `[A, B]`,
    /// nessa ordem — importa pro BFS de MRO da Task 8). Defs sem heritage
    /// (ou cujo heritage não resolveu nada) ficam com `Vec::new()`.
    pub parents: Vec<Vec<u32>>,
    /// Todo `SiteId` de heritage processado, resolvido ou não (contrato I2
    /// — pre-emit marking incondicional).
    pub handled_sites: HashSet<SiteId>,
}

/// Offset do primeiro def de cada arquivo no índice global flat (ver
/// docstring do módulo) — `offsets[i] + local_idx` é o índice global de
/// `facts[i].defs[local_idx]`. `pub(crate)` (não só `fn`): a Task 8
/// (`resolve::dispatch`) precisa da MESMA inversão índice-global →
/// `(file, local_idx)` para achar "membros próprios por nome" de uma
/// classe (que vivem em `FileFacts.defs`, endereçáveis só por `(file,
/// local_idx)`, nunca pelo índice global sozinho) — reaproveitada em vez
/// de duplicada, por recomendação da revisão da Task 7.
pub(crate) fn file_def_offsets(facts: &[FileFacts]) -> Vec<u32> {
    let mut offsets = Vec::with_capacity(facts.len());
    let mut running: u32 = 0;
    for f in facts {
        offsets.push(running);
        running += f.defs.len() as u32;
    }
    offsets
}

/// Escopo em que o NOME de `def` fica visível: o escopo ENVOLVENTE, não o
/// escopo que a própria `def` forma (quando ela forma um — Class/Function).
/// `scope_at(def.start_byte)` sempre retorna o escopo da PRÓPRIA def nesse
/// caso (seu range no `ScopeTree` é idêntico ao range do `DefFact` — ver
/// `extract_facts`), então sobe 1 nível via `ScopeTree::parent`. Defs que
/// não formam escopo (`Property`/`Variable`/...) já ficam no escopo certo
/// direto de `scope_at`.
fn enclosing_scope_for(tree: &ScopeTree, def: &DefFact) -> ScopeId {
    let at = tree.scope_at(def.start_byte);
    if scope_kind_for_label(def.label).is_some() {
        tree.parent(at).unwrap_or(at)
    } else {
        at
    }
}

/// Constrói o `ScopeTree` de um arquivo e materializa nele os bindings que
/// a resolução de heritage precisa: `Local` para cada `DefFact` (no escopo
/// envolvente — ver `enclosing_scope_for`) e, por cima, os bindings de
/// import já resolvidos por `imports::finalize` (inseridos no escopo raiz —
/// imports são sempre bindings de módulo). Ordem (`Local` primeiro,
/// `Import` depois) segue a mesma convenção de merge de
/// `ScopeTree::insert_binding` (LEGB em Python; last-write-wins nas
/// demais) — mesmo padrão que qualquer outra fonte de binding já usa.
///
/// `pub(crate)` (não só `fn` privada): a Task 9 (`resolve::receiver_calls`)
/// precisa exatamente da MESMA árvore de escopos + bindings materializados
/// (locais + import) para resolver receivers — reaproveitada em vez de
/// duplicada, por recomendação da revisão da Task 7.
pub(crate) fn build_tree_with_bindings(
    file: &FileFacts,
    import_bindings: &[(StrId, Binding)],
    interner: &mut Interner,
) -> ScopeTree {
    let mut tree = ScopeTree::build(&file.scopes, file.lang);
    for (def_idx, d) in file.defs.iter().enumerate() {
        let scope = enclosing_scope_for(&tree, d);
        let name_id = interner.intern(&d.name);
        tree.insert_binding(
            scope,
            name_id,
            Binding {
                target: BindingTarget::Def(def_idx),
                origin: crate::scopes::BindingOrigin::Local,
            },
        );
    }
    let root = tree.root();
    for (name_id, binding) in import_bindings {
        tree.insert_binding(root, *name_id, binding.clone());
    }
    tree
}

/// Traduz um `LookupHit` para `(índice global do def, label do def)`, ou
/// `None` quando o hit não aponta para algo resolvível nesta task:
/// `LookupHit::NotFound`, ou um binding `NamespaceOf` (heritage qualificado
/// tipo `ns.Base` chega como UMA string crua `"ns.Base"` — nunca bate com
/// nenhum binding de identificador simples, então já cai em `NotFound`
/// antes disso; `NamespaceOf` só apareceria aqui se um dia um heritage cru
/// virasse múltiplos segmentos, o que não acontece hoje — tratado mesmo
/// assim, por defesa, como não resolvido: resolver o segundo segmento de um
/// namespace é YAGNI, fora dos vetores desta task).
fn resolve_hit(
    hit: LookupHit,
    origin_file: usize,
    facts: &[FileFacts],
    offsets: &[u32],
    rel_path_index: &HashMap<&str, usize>,
) -> Option<(u32, NodeLabel)> {
    let LookupHit::Found { binding, .. } = hit else {
        return None;
    };
    match binding.target {
        BindingTarget::Def(local_idx) => {
            let d = facts[origin_file].defs.get(local_idx)?;
            Some((offsets[origin_file] + local_idx as u32, d.label))
        }
        BindingTarget::ImportedFrom { file, name } => {
            let &target_file = rel_path_index.get(file.as_str())?;
            let (local_idx, d) = facts[target_file]
                .defs
                .iter()
                .enumerate()
                .find(|(_, d)| d.name == name)?;
            Some((offsets[target_file] + local_idx as u32, d.label))
        }
        BindingTarget::NamespaceOf(_) => None,
    }
}

/// `Implements` quando o alvo resolvido é `Interface`/`Trait`; `Extends`
/// para qualquer outro label (`Class`/`Struct`/`Enum`/...) — discriminação
/// pelo TIPO do símbolo resolvido, não pela linguagem (confirmado no
/// oráculo, `run.ts:180-186`).
fn edge_type_for_target_label(label: NodeLabel) -> EdgeType {
    if matches!(label, NodeLabel::Interface | NodeLabel::Trait) {
        EdgeType::Implements
    } else {
        EdgeType::Extends
    }
}

/// Resolve `DefFact.heritage` de TODOS os arquivos em `facts` para arestas
/// EXTENDS/IMPLEMENTS. `import_bindings[i]` deve ser
/// `imports::finalize::ImportGraphOutput::module_bindings[i]` (ou
/// equivalente) — os bindings de import já materializados para o arquivo
/// `i`; `interner` deve ser o MESMO interner usado para produzir esses
/// bindings (as chaves são `StrId`, comparadas por igualdade de índice, não
/// de conteúdo).
pub fn resolve_heritage(
    facts: &[FileFacts],
    import_bindings: &[Vec<(StrId, Binding)>],
    interner: &mut Interner,
) -> HeritageOutput {
    let offsets = file_def_offsets(facts);
    let total_defs: usize = facts.iter().map(|f| f.defs.len()).sum();
    let rel_path_index: HashMap<&str, usize> = facts
        .iter()
        .enumerate()
        .map(|(i, f)| (f.rel_path.as_str(), i))
        .collect();
    let empty: Vec<(StrId, Binding)> = Vec::new();

    let trees: Vec<ScopeTree> = facts
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let bindings = import_bindings.get(i).map(Vec::as_slice).unwrap_or(&empty);
            build_tree_with_bindings(f, bindings, interner)
        })
        .collect();

    let mut edges = Vec::new();
    let mut parents: Vec<Vec<u32>> = vec![Vec::new(); total_defs];
    let mut handled_sites = HashSet::new();

    for (file_idx, f) in facts.iter().enumerate() {
        let tree = &trees[file_idx];
        for (def_idx, d) in f.defs.iter().enumerate() {
            if d.heritage.is_empty() {
                continue;
            }
            let source_global = offsets[file_idx] + def_idx as u32;
            let class_scope = tree.scope_at(d.start_byte);
            for (heritage_idx, raw_name) in d.heritage.iter().enumerate() {
                handled_sites.insert(SiteId {
                    file: file_idx,
                    def: def_idx,
                    heritage_idx,
                });
                let name_id = interner.intern(raw_name);
                let hit = tree.lookup(class_scope, name_id);
                let Some((target_global, target_label)) =
                    resolve_hit(hit, file_idx, facts, &offsets, &rel_path_index)
                else {
                    continue;
                };
                edges.push(ResolvedEdge {
                    source: source_global,
                    target: target_global,
                    ty: edge_type_for_target_label(target_label),
                    confidence: HERITAGE_CONFIDENCE,
                    reason: REASON_INHERITS,
                });
                parents[source_global as usize].push(target_global);
            }
        }
    }

    HeritageOutput {
        edges,
        parents,
        handled_sites,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::Lang;
    use crate::parse::extract_facts;
    use crate::scopes::BindingOrigin;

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

    // --- construção/roundtrip dos tipos novos ---

    #[test]
    fn types_construct_and_compare() {
        let a = SiteId {
            file: 0,
            def: 1,
            heritage_idx: 0,
        };
        let b = a;
        assert_eq!(a, b);
        let c = SiteId {
            file: 0,
            def: 1,
            heritage_idx: 1,
        };
        assert_ne!(a, c);

        let e1 = ResolvedEdge {
            source: 1,
            target: 0,
            ty: EdgeType::Extends,
            confidence: HERITAGE_CONFIDENCE,
            reason: REASON_INHERITS,
        };
        let e2 = e1.clone();
        assert_eq!(e1, e2);
        assert_eq!(e1.confidence, 85);
        assert_eq!(e1.reason, "scope-resolution: inherits");
    }

    // --- herança same-file ---

    #[test]
    fn same_file_python_class_inheritance_resolves_extends_edge() {
        let f = facts(
            Lang::Python,
            "class Animal:\n    pass\n\nclass Dog(Animal):\n    pass\n",
        );
        let animal_idx = idx_of(&f, "Animal") as u32;
        let dog_idx = idx_of(&f, "Dog") as u32;
        let mut interner = Interner::new();
        let out = resolve_heritage(&[f], &[Vec::new()], &mut interner);

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.source, dog_idx);
        assert_eq!(e.target, animal_idx);
        assert_eq!(e.ty, EdgeType::Extends);
        assert_eq!(e.confidence, 85);
        assert_eq!(e.reason, "scope-resolution: inherits");
        assert_eq!(out.parents[dog_idx as usize], vec![animal_idx]);
        assert!(out.parents[animal_idx as usize].is_empty());
        assert!(out.handled_sites.contains(&SiteId {
            file: 0,
            def: dog_idx as usize,
            heritage_idx: 0,
        }));
    }

    // --- herança via import (cross-file) ---

    #[test]
    fn inheritance_via_import_resolves_across_files() {
        let animal_file = facts_named(Lang::Python, "animal.py", "class Animal:\n    pass\n");
        let dog_file = facts_named(Lang::Python, "dog.py", "class Dog(Animal):\n    pass\n");
        let animal_global = idx_of(&animal_file, "Animal") as u32; // offset[0] + 0 = 0
        let dog_local = idx_of(&dog_file, "Dog") as u32;
        let dog_global = animal_file.defs.len() as u32 + dog_local;

        let mut interner = Interner::new();
        let animal_key = interner.intern("Animal");
        let import_bindings = vec![
            Vec::new(), // animal.py: nenhum import
            vec![(
                animal_key,
                Binding {
                    target: BindingTarget::ImportedFrom {
                        file: "animal.py".to_string(),
                        name: "Animal".to_string(),
                    },
                    origin: BindingOrigin::Import,
                },
            )],
        ];
        let out = resolve_heritage(&[animal_file, dog_file], &import_bindings, &mut interner);

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.source, dog_global);
        assert_eq!(e.target, animal_global);
        assert_eq!(e.ty, EdgeType::Extends);
        assert_eq!(out.parents[dog_global as usize], vec![animal_global]);
    }

    // --- diamante C(A, B) — ordem de declaração ---

    #[test]
    fn diamond_inheritance_preserves_declaration_order_in_parents() {
        let f = facts(
            Lang::Python,
            "class A:\n    pass\n\nclass B:\n    pass\n\nclass C(A, B):\n    pass\n",
        );
        let a_idx = idx_of(&f, "A") as u32;
        let b_idx = idx_of(&f, "B") as u32;
        let c_idx = idx_of(&f, "C") as u32;
        let mut interner = Interner::new();
        let out = resolve_heritage(&[f], &[Vec::new()], &mut interner);

        assert_eq!(out.parents[c_idx as usize], vec![a_idx, b_idx]);
        assert_eq!(out.edges.len(), 2);
        assert_eq!(out.edges[0].target, a_idx);
        assert_eq!(out.edges[1].target, b_idx);
    }

    // --- interface TS — IMPLEMENTS ---

    #[test]
    fn typescript_interface_resolves_implements_edge() {
        let f = facts(
            Lang::TypeScript,
            "interface Greetable {\n  greet(): void;\n}\n\nclass Dog implements Greetable {\n}\n",
        );
        let greetable_idx = idx_of(&f, "Greetable") as u32;
        let dog_idx = idx_of(&f, "Dog") as u32;
        let mut interner = Interner::new();
        let out = resolve_heritage(&[f], &[Vec::new()], &mut interner);

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.source, dog_idx);
        assert_eq!(e.target, greetable_idx);
        assert_eq!(e.ty, EdgeType::Implements);
        assert_eq!(out.parents[dog_idx as usize], vec![greetable_idx]);
    }

    // --- Rust: impl Trait for S — IMPLEMENTS ---

    #[test]
    fn rust_impl_trait_for_struct_resolves_implements_edge() {
        let f = facts(
            Lang::Rust,
            "trait Greetable {\n    fn greet(&self);\n}\n\nstruct Dog;\n\nimpl Greetable for Dog {\n    fn greet(&self) {}\n}\n",
        );
        let greetable_idx = idx_of(&f, "Greetable") as u32;
        let dog_idx = idx_of(&f, "Dog") as u32;
        let mut interner = Interner::new();
        let out = resolve_heritage(&[f], &[Vec::new()], &mut interner);

        assert_eq!(out.edges.len(), 1);
        let e = &out.edges[0];
        assert_eq!(e.source, dog_idx);
        assert_eq!(e.target, greetable_idx);
        assert_eq!(e.ty, EdgeType::Implements);
        assert_eq!(out.parents[dog_idx as usize], vec![greetable_idx]);
    }

    // --- nome não resolvido — supressão + pre-emit marking ---

    #[test]
    fn unresolved_heritage_name_suppresses_edge_and_parent_but_marks_site_handled() {
        let f = facts(Lang::Python, "class Dog(Alien):\n    pass\n");
        let dog_idx = idx_of(&f, "Dog") as u32;
        let mut interner = Interner::new();
        let out = resolve_heritage(&[f], &[Vec::new()], &mut interner);

        assert!(out.edges.is_empty());
        assert!(out.parents[dog_idx as usize].is_empty());
        assert!(out.handled_sites.contains(&SiteId {
            file: 0,
            def: dog_idx as usize,
            heritage_idx: 0,
        }));
        assert_eq!(out.handled_sites.len(), 1);
    }
}
