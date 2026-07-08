//! Árvore de escopos léxicos transiente (SP3 Task 4). Vive só durante o
//! `analyze`, nunca é serializada nem entra no `KnowledgeGraph` (spec
//! §5.6) — layout/tamanho de `Node`/`Edge` não são afetados.
//!
//! Constrói, a partir dos `ScopeFact`s brutos de um arquivo (Module/Class/
//! Function — ver `parse.rs`), a estrutura de aninhamento por contenção de
//! range (`ScopeTree::build`) e responde duas perguntas: "que nomes estão
//! visíveis aqui, hard-shadow LEGB incluído" (`lookup`) e "qual definição
//! ancora este call site" (`caller_anchor`). Bindings de import
//! (`BindingOrigin::Import`/`Reexport`/`Namespace`/`Wildcard`) ficam vazios
//! até Task 5/6 (path resolution) — aqui só `Local` é populável, e mesmo
//! isso fica a cargo de quem constrói a árvore (`insert_binding`), não
//! desta task materializar a partir de `DefFact`s automaticamente (YAGNI:
//! quem for usar a árvore de verdade, Task 7/9/10/11, decide o que vira
//! binding).

use crate::languages::Lang;
use crate::parse::DefFact;
use cartoengram_graph::{NodeLabel, StrId};
use hashbrown::HashMap;
use hashbrown::hash_map::Entry;

/// Categoria de escopo léxico. `Block` (if/for/while) não é capturado
/// ainda — ver decisão de design no relatório da Task 4: a semântica
/// central exigida pelos testes (hard shadow/LEGB/`caller_anchor`) só
/// depende de Module/Class/Function; um call dentro de um `if` já está,
/// em termos de bytes, dentro do Function/Module scope que o `if`
/// pertence, então nada se perde por ora. Fica pronta para uma task futura
/// que precise de shadow por bloco (ex.: variável de `for`-loop em
/// Python/Rust).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeKind {
    Module,
    Class,
    Function,
    Block,
}

/// Índice opaco de um escopo dentro de um `ScopeTree` — só é obtido via
/// `ScopeTree::scope_at`, nunca construído fora deste módulo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ScopeId(u32);

/// De onde um `Binding` "veio" — usado só pelo merge LEGB (Python); as
/// demais linguagens ignoram e usam last-write-wins simples (ver
/// `ScopeTree::insert_binding`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingOrigin {
    Local,
    Import,
    Reexport,
    Namespace,
    Wildcard,
}

/// Alvo de um `Binding`. `Def` é o único populável nesta task (índice em
/// `FileFacts.defs` do MESMO arquivo); `ImportedFrom`/`NamespaceOf`
/// existem na forma final (Task 5/6 os materializa a partir de path
/// resolution) mas não são construídos por nenhum código desta task —
/// resolução de import real é YAGNI aqui.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BindingTarget {
    Def(usize),
    ImportedFrom { file: String, name: String },
    NamespaceOf(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub target: BindingTarget,
    pub origin: BindingOrigin,
}

/// Resultado de `ScopeTree::lookup`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LookupHit {
    Found {
        binding: Binding,
        scope: ScopeId,
        depth: u32,
    },
    NotFound,
}

/// Resultado de `ScopeTree::caller_anchor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallerAnchor {
    Def(usize),
    FileFallback,
}

struct ScopeNode {
    kind: ScopeKind,
    parent: Option<ScopeId>,
    start_byte: u32,
    end_byte: u32,
    bindings: HashMap<StrId, Binding>,
}

/// Arena de escopos léxicos de UM arquivo. Nunca serializada — ver
/// docstring do módulo.
pub struct ScopeTree {
    scopes: Vec<ScopeNode>,
    lang: Lang,
}

/// Tier de prioridade LEGB (menor = mais prioritário). Só usado quando
/// `lang == Lang::Python`; demais linguagens ignoram (last-write-wins).
fn origin_tier(origin: BindingOrigin) -> u8 {
    match origin {
        BindingOrigin::Local => 0,
        BindingOrigin::Import | BindingOrigin::Namespace | BindingOrigin::Reexport => 1,
        BindingOrigin::Wildcard => 2,
    }
}

/// Labels elegíveis como `caller_anchor` para cada `ScopeKind` — Function/
/// Method/Constructor no tier de função; Class/Interface/Struct/Enum no
/// tier de classe (fallback). `Variable`/`Property` NUNCA aparecem em
/// nenhum tier — de propósito (bug histórico do oráculo: self-loop
/// `Function:create→Function:create` quando uma variável top-level
/// colide por nome com uma função irmã).
fn anchor_tier(kind: ScopeKind) -> &'static [NodeLabel] {
    match kind {
        ScopeKind::Function => &[
            NodeLabel::Function,
            NodeLabel::Method,
            NodeLabel::Constructor,
        ],
        ScopeKind::Class => &[
            NodeLabel::Class,
            NodeLabel::Interface,
            NodeLabel::Struct,
            NodeLabel::Enum,
        ],
        ScopeKind::Module | ScopeKind::Block => &[],
    }
}

impl ScopeTree {
    /// Constrói a árvore a partir de `ScopeFact`s crus de um arquivo
    /// (ordem qualquer — a estrutura pai/filho é inferida por contenção de
    /// range, não pela ordem de entrada). `lang` decide a política de
    /// merge de `insert_binding` (LEGB só para Python).
    ///
    /// Algoritmo: ordena por `(start_byte asc, end_byte desc)` — em empate
    /// de início, o escopo MAIOR (mais externo) vem primeiro, garantindo
    /// que ele já esteja na arena quando um filho com o mesmo start_byte
    /// aparecer (ex.: uma função cujo primeiro byte do arquivo já é o
    /// próprio `def`, sem nada de módulo antes dela). Depois, uma pilha de
    /// escopos "abertos": para cada escopo na ordem, desempilha os que já
    /// terminaram antes dele começar (`end_byte <= start_byte` do novo) e
    /// o topo restante (se houver) vira seu pai — válido porque ranges de
    /// nodes tree-sitter são sempre propriamente aninhados, nunca
    /// parcialmente sobrepostos.
    pub fn build(scopes: &[crate::parse::ScopeFact], lang: Lang) -> Self {
        let mut order: Vec<usize> = (0..scopes.len()).collect();
        order.sort_by(|&a, &b| {
            let sa = scopes[a];
            let sb = scopes[b];
            sa.start_byte
                .cmp(&sb.start_byte)
                .then_with(|| sb.end_byte.cmp(&sa.end_byte))
        });
        let mut nodes: Vec<ScopeNode> = Vec::with_capacity(scopes.len());
        let mut stack: Vec<u32> = Vec::new();
        for idx in order {
            let sf = scopes[idx];
            while let Some(&top) = stack.last() {
                if nodes[top as usize].end_byte <= sf.start_byte {
                    stack.pop();
                } else {
                    break;
                }
            }
            let parent = stack.last().copied().map(ScopeId);
            nodes.push(ScopeNode {
                kind: sf.kind,
                parent,
                start_byte: sf.start_byte,
                end_byte: sf.end_byte,
                bindings: HashMap::new(),
            });
            stack.push((nodes.len() - 1) as u32);
        }
        if nodes.is_empty() {
            // Defensivo: um `ScopeTree` sem NENHUM escopo (entrada vazia)
            // não deveria acontecer na prática — `extract_facts` sempre
            // sintetiza um Module cobrindo o arquivo inteiro — mas sem
            // isso `scope_at` não teria pra onde apontar. Sintetiza uma
            // raiz Module cobrindo qualquer byte, só para nunca haver
            // índice inválido.
            nodes.push(ScopeNode {
                kind: ScopeKind::Module,
                parent: None,
                start_byte: 0,
                end_byte: u32::MAX,
                bindings: HashMap::new(),
            });
        }
        ScopeTree {
            scopes: nodes,
            lang,
        }
    }

    /// Kind do escopo `id` — accessor mínimo p/ testes/consumidores futuros.
    pub fn kind(&self, id: ScopeId) -> ScopeKind {
        self.scopes[id.0 as usize].kind
    }

    /// Escopo-pai de `id`, se houver (`None` só na raiz). Usado por
    /// consumidores (Task 7: materialização de bindings locais) que
    /// precisam registrar o nome de uma def no escopo ENVOLVENTE, não no
    /// escopo que a própria def forma (uma classe/função não é visível
    /// dentro do próprio corpo pelo nome — é visível de fora).
    pub fn parent(&self, id: ScopeId) -> Option<ScopeId> {
        self.scopes[id.0 as usize].parent
    }

    /// Escopo raiz (Module) do arquivo — sempre `ScopeId` de índice 0: por
    /// construção (`build`, ordenação `start_byte asc, end_byte desc`), o
    /// Module (sempre `start_byte == 0` e o maior span possível, o arquivo
    /// inteiro) é sempre o primeiro nó inserido na arena, mesmo quando outra
    /// def começa no mesmo byte 0 (ela terá span menor, logo ordena depois).
    /// O fallback defensivo de `build` para `scopes` vazio também sintetiza
    /// o Module como o único nó (índice 0). Accessor direto evita que
    /// consumidores precisem adivinhar isso via `scope_at(0)`, que escolhe o
    /// escopo de MENOR span contendo o byte — daria errado (retornaria uma
    /// Class/Function) sempre que uma def começar exatamente no início do
    /// arquivo.
    pub fn root(&self) -> ScopeId {
        ScopeId(0)
    }

    /// Escopo mais interno (menor range) que contém `byte` — busca linear
    /// por contenção (`start_byte <= byte < end_byte`) + menor span; sem
    /// depender da forma da árvore (não usa `parent`), então funciona
    /// mesmo com múltiplas raízes independentes.
    pub fn scope_at(&self, byte: u32) -> ScopeId {
        self.scopes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.start_byte <= byte && byte < n.end_byte)
            .min_by_key(|(_, n)| n.end_byte - n.start_byte)
            .map(|(i, _)| ScopeId(i as u32))
            .unwrap_or(ScopeId(0))
    }

    /// Insere/mescla um binding para `name` no escopo `scope`. Política de
    /// merge quando já existe um binding para o mesmo nome no MESMO
    /// escopo: Python usa LEGB (tier de `origin_tier` — Local > Import/
    /// Namespace/Reexport > Wildcard —, last-write-wins dentro do tier);
    /// demais linguagens sempre sobrescrevem (last-write-wins simples, sem
    /// tiers).
    pub fn insert_binding(&mut self, scope: ScopeId, name: StrId, binding: Binding) {
        let lang = self.lang;
        let node = &mut self.scopes[scope.0 as usize];
        match node.bindings.entry(name) {
            Entry::Vacant(v) => {
                v.insert(binding);
            }
            Entry::Occupied(mut o) => {
                let overwrite = if lang == Lang::Python {
                    origin_tier(binding.origin) <= origin_tier(o.get().origin)
                } else {
                    true
                };
                if overwrite {
                    o.insert(binding);
                }
            }
        }
    }

    /// Resolve `name` a partir do escopo `from`, subindo a árvore. Hard
    /// shadow: o primeiro escopo (subindo) que tem QUALQUER binding para
    /// `name` decide — mesmo que não seja "do tipo certo" para quem
    /// chamou (não há filtro de kind aqui, de propósito).
    pub fn lookup(&self, from: ScopeId, name: StrId) -> LookupHit {
        let mut cur = Some(from);
        let mut depth = 0u32;
        while let Some(id) = cur {
            let node = &self.scopes[id.0 as usize];
            if let Some(binding) = node.bindings.get(&name) {
                return LookupHit::Found {
                    binding: binding.clone(),
                    scope: id,
                    depth,
                };
            }
            cur = node.parent;
            depth += 1;
        }
        LookupHit::NotFound
    }

    /// Encontra o "caller" de um call site em `at` (range de bytes),
    /// subindo a partir do escopo `from`: em cada escopo, o tier de
    /// `anchor_tier(kind)` decide quais labels são candidatos (Function
    /// scope só aceita Function/Method/Constructor; Class scope só aceita
    /// Class/Interface/Struct/Enum; Module/Block não têm candidatos).
    /// `Variable`/`Property` nunca aparecem em nenhum tier — nunca são
    /// candidatos, ponto. Candidato: def cujo range contém `at` E está
    /// contido no range do escopo atual; múltiplos candidatos no mesmo
    /// escopo — o de menor range (mais específico) vence. Sem nenhum
    /// candidato em toda a subida: `CallerAnchor::FileFallback`.
    pub fn caller_anchor(&self, from: ScopeId, defs: &[DefFact], at: (u32, u32)) -> CallerAnchor {
        let mut cur = Some(from);
        while let Some(id) = cur {
            let node = &self.scopes[id.0 as usize];
            let tier = anchor_tier(node.kind);
            if !tier.is_empty() {
                let best = defs
                    .iter()
                    .enumerate()
                    .filter(|(_, d)| tier.contains(&d.label))
                    .filter(|(_, d)| d.start_byte <= at.0 && at.1 <= d.end_byte)
                    .filter(|(_, d)| d.start_byte >= node.start_byte && d.end_byte <= node.end_byte)
                    .min_by_key(|(_, d)| d.end_byte - d.start_byte);
                if let Some((idx, _)) = best {
                    return CallerAnchor::Def(idx);
                }
            }
            cur = node.parent;
        }
        CallerAnchor::FileFallback
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::ScopeFact;
    use cartoengram_graph::Interner;

    fn sf(kind: ScopeKind, start: u32, end: u32) -> ScopeFact {
        ScopeFact {
            kind,
            start_byte: start,
            end_byte: end,
        }
    }

    fn def(label: NodeLabel, name: &str, start: u32, end: u32) -> DefFact {
        DefFact {
            label,
            name: name.to_string(),
            start_line: 1,
            end_line: 1,
            exported: false,
            arg_count: None,
            start_byte: start,
            end_byte: end,
            heritage: Vec::new(),
        }
    }

    // --- construção/roundtrip dos tipos novos ---

    #[test]
    fn binding_target_variants_construct_and_compare() {
        let a = Binding {
            target: BindingTarget::Def(3),
            origin: BindingOrigin::Local,
        };
        let b = Binding {
            target: BindingTarget::ImportedFrom {
                file: "a.py".to_string(),
                name: "helper".to_string(),
            },
            origin: BindingOrigin::Import,
        };
        let c = Binding {
            target: BindingTarget::NamespaceOf("pkg".to_string()),
            origin: BindingOrigin::Namespace,
        };
        assert_ne!(a, b);
        assert_ne!(b, c);
        assert_eq!(a.clone(), a);
    }

    // --- scope_at em escopos aninhados ---

    #[test]
    fn scope_at_picks_innermost_containing_scope() {
        let scopes = vec![
            sf(ScopeKind::Module, 0, 100),
            sf(ScopeKind::Class, 10, 90),
            sf(ScopeKind::Function, 20, 50),
        ];
        let tree = ScopeTree::build(&scopes, Lang::Python);
        assert_eq!(tree.kind(tree.scope_at(25)), ScopeKind::Function);
        // Dentro da Class mas fora da Function.
        assert_eq!(tree.kind(tree.scope_at(70)), ScopeKind::Class);
        // Só dentro do Module.
        assert_eq!(tree.kind(tree.scope_at(95)), ScopeKind::Module);
        assert_eq!(tree.kind(tree.scope_at(5)), ScopeKind::Module);
    }

    #[test]
    fn scope_at_siblings_dont_leak_into_each_other() {
        let scopes = vec![
            sf(ScopeKind::Module, 0, 100),
            sf(ScopeKind::Function, 10, 30),
            sf(ScopeKind::Function, 40, 60),
        ];
        let tree = ScopeTree::build(&scopes, Lang::Python);
        assert_eq!(tree.kind(tree.scope_at(20)), ScopeKind::Function);
        assert_eq!(tree.kind(tree.scope_at(50)), ScopeKind::Function);
        // Entre os dois siblings — só Module.
        assert_eq!(tree.kind(tree.scope_at(35)), ScopeKind::Module);
    }

    // --- hard shadow ---

    #[test]
    fn hard_shadow_nearest_scope_wins_even_with_worse_binding() {
        let scopes = vec![
            sf(ScopeKind::Module, 0, 100),
            sf(ScopeKind::Function, 10, 90),
        ];
        let mut tree = ScopeTree::build(&scopes, Lang::TypeScript);
        let mut interner = Interner::new();
        let name = interner.intern("helper");
        let module_id = tree.scope_at(5);
        let fn_id = tree.scope_at(50);
        // Module tem um binding "de qualidade" (Local, aponta pra um Def).
        tree.insert_binding(
            module_id,
            name,
            Binding {
                target: BindingTarget::Def(0),
                origin: BindingOrigin::Local,
            },
        );
        // Function shadowa com um binding "pior" (Wildcard, namespace).
        tree.insert_binding(
            fn_id,
            name,
            Binding {
                target: BindingTarget::NamespaceOf("shadow_pkg".to_string()),
                origin: BindingOrigin::Wildcard,
            },
        );
        // Lookup a partir de dentro da função deve achar o binding da
        // FUNÇÃO (mais perto), mesmo sendo "pior" — hard shadow não julga
        // qualidade, só proximidade.
        match tree.lookup(fn_id, name) {
            LookupHit::Found {
                binding,
                scope,
                depth,
            } => {
                assert_eq!(binding.origin, BindingOrigin::Wildcard);
                assert_eq!(scope, fn_id);
                assert_eq!(depth, 0);
            }
            LookupHit::NotFound => panic!("esperava achar binding shadowed"),
        }
    }

    #[test]
    fn hard_shadow_climbs_to_first_scope_with_any_binding() {
        let scopes = vec![
            sf(ScopeKind::Module, 0, 100),
            sf(ScopeKind::Class, 10, 90),
            sf(ScopeKind::Function, 20, 50),
        ];
        let mut tree = ScopeTree::build(&scopes, Lang::TypeScript);
        let mut interner = Interner::new();
        let name = interner.intern("x");
        let class_id = tree.scope_at(15);
        let fn_id = tree.scope_at(30);
        // Só a Class tem binding — Function não tem nada para "x".
        tree.insert_binding(
            class_id,
            name,
            Binding {
                target: BindingTarget::Def(7),
                origin: BindingOrigin::Local,
            },
        );
        match tree.lookup(fn_id, name) {
            LookupHit::Found {
                binding,
                scope,
                depth,
            } => {
                assert_eq!(binding.target, BindingTarget::Def(7));
                assert_eq!(scope, class_id);
                assert_eq!(depth, 1);
            }
            LookupHit::NotFound => panic!("esperava achar binding na Class"),
        }
    }

    #[test]
    fn hard_shadow_climbs_through_multiple_empty_scopes() {
        // Achado de revisão real (Task 4): o teste acima
        // (`hard_shadow_climbs_to_first_scope_with_any_binding`) só cobre 1
        // hop de subida (Function sem binding → Class com binding).
        // Este teste usa 4 níveis (Module → Class → Function → Function
        // aninhada, ex.: closure dentro de método) com o binding SÓ no
        // Module — prova que `lookup` atravessa 3 escopos vazios em
        // sequência (Class, Function externa, Function aninhada) até
        // achar o primeiro com QUALQUER binding, não só 1 nível.
        let scopes = vec![
            sf(ScopeKind::Module, 0, 300),
            sf(ScopeKind::Class, 10, 290),
            sf(ScopeKind::Function, 20, 200),
            sf(ScopeKind::Function, 30, 100),
        ];
        let mut tree = ScopeTree::build(&scopes, Lang::TypeScript);
        let mut interner = Interner::new();
        let name = interner.intern("deep");
        let module_id = tree.scope_at(5);
        let nested_fn_id = tree.scope_at(50);
        // Confirma que `nested_fn_id` é de fato a Function mais interna
        // (aninhada dentro da Function externa), não a externa por engano.
        assert_eq!(tree.kind(nested_fn_id), ScopeKind::Function);
        assert_ne!(nested_fn_id, tree.scope_at(150)); // Function externa
        // Só o Module tem binding — Class, Function externa e Function
        // aninhada não têm NADA para "deep".
        tree.insert_binding(
            module_id,
            name,
            Binding {
                target: BindingTarget::Def(42),
                origin: BindingOrigin::Local,
            },
        );
        match tree.lookup(nested_fn_id, name) {
            LookupHit::Found {
                binding,
                scope,
                depth,
            } => {
                assert_eq!(binding.target, BindingTarget::Def(42));
                assert_eq!(scope, module_id);
                // 3 hops: Function aninhada (0) → Function externa (1) →
                // Class (2) → Module (3, onde acha).
                assert_eq!(depth, 3);
            }
            LookupHit::NotFound => panic!("esperava achar binding no Module"),
        }
    }

    #[test]
    fn lookup_not_found_when_no_scope_has_the_name() {
        let scopes = vec![sf(ScopeKind::Module, 0, 100)];
        let tree = ScopeTree::build(&scopes, Lang::TypeScript);
        let mut interner = Interner::new();
        let name = interner.intern("nunca_declarado");
        let module_id = tree.scope_at(5);
        assert_eq!(tree.lookup(module_id, name), LookupHit::NotFound);
    }

    // --- LEGB (Python) vs merge padrão (demais linguagens) ---

    #[test]
    fn python_legb_local_beats_import_beats_wildcard_regardless_of_order() {
        let scopes = vec![sf(ScopeKind::Module, 0, 100)];
        let mut tree = ScopeTree::build(&scopes, Lang::Python);
        let mut interner = Interner::new();
        let name = interner.intern("thing");
        let module_id = tree.scope_at(5);
        // Insere Wildcard primeiro, depois Import (tier melhor) — Import
        // deve vencer mesmo entrando DEPOIS.
        tree.insert_binding(
            module_id,
            name,
            Binding {
                target: BindingTarget::NamespaceOf("pkg".to_string()),
                origin: BindingOrigin::Wildcard,
            },
        );
        tree.insert_binding(
            module_id,
            name,
            Binding {
                target: BindingTarget::ImportedFrom {
                    file: "m.py".to_string(),
                    name: "thing".to_string(),
                },
                origin: BindingOrigin::Import,
            },
        );
        let hit = tree.lookup(module_id, name);
        assert_eq!(
            hit,
            LookupHit::Found {
                binding: Binding {
                    target: BindingTarget::ImportedFrom {
                        file: "m.py".to_string(),
                        name: "thing".to_string(),
                    },
                    origin: BindingOrigin::Import,
                },
                scope: module_id,
                depth: 0,
            }
        );
        // Agora insere Local — Local sempre vence, mesmo entrando por
        // último sobre um tier melhor que Wildcard.
        tree.insert_binding(
            module_id,
            name,
            Binding {
                target: BindingTarget::Def(1),
                origin: BindingOrigin::Local,
            },
        );
        assert_eq!(
            tree.lookup(module_id, name),
            LookupHit::Found {
                binding: Binding {
                    target: BindingTarget::Def(1),
                    origin: BindingOrigin::Local,
                },
                scope: module_id,
                depth: 0,
            }
        );
        // Wildcard entrando por ÚLTIMO não sobrescreve Local (tier pior).
        tree.insert_binding(
            module_id,
            name,
            Binding {
                target: BindingTarget::NamespaceOf("late_pkg".to_string()),
                origin: BindingOrigin::Wildcard,
            },
        );
        assert_eq!(
            tree.lookup(module_id, name),
            LookupHit::Found {
                binding: Binding {
                    target: BindingTarget::Def(1),
                    origin: BindingOrigin::Local,
                },
                scope: module_id,
                depth: 0,
            }
        );
    }

    #[test]
    fn python_legb_last_write_wins_within_same_tier() {
        let scopes = vec![sf(ScopeKind::Module, 0, 100)];
        let mut tree = ScopeTree::build(&scopes, Lang::Python);
        let mut interner = Interner::new();
        let name = interner.intern("thing");
        let module_id = tree.scope_at(5);
        tree.insert_binding(
            module_id,
            name,
            Binding {
                target: BindingTarget::Def(1),
                origin: BindingOrigin::Local,
            },
        );
        tree.insert_binding(
            module_id,
            name,
            Binding {
                target: BindingTarget::Def(2),
                origin: BindingOrigin::Local,
            },
        );
        assert_eq!(
            tree.lookup(module_id, name),
            LookupHit::Found {
                binding: Binding {
                    target: BindingTarget::Def(2),
                    origin: BindingOrigin::Local,
                },
                scope: module_id,
                depth: 0,
            }
        );
    }

    #[test]
    fn non_python_has_no_tiers_last_write_always_wins() {
        // Mesma sequência de inserção do teste de LEGB (Local depois
        // Wildcard) mas SEM tiers: TypeScript deve deixar o Wildcard
        // sobrescrever o Local, ao contrário do Python.
        let scopes = vec![sf(ScopeKind::Module, 0, 100)];
        let mut tree = ScopeTree::build(&scopes, Lang::TypeScript);
        let mut interner = Interner::new();
        let name = interner.intern("thing");
        let module_id = tree.scope_at(5);
        tree.insert_binding(
            module_id,
            name,
            Binding {
                target: BindingTarget::Def(1),
                origin: BindingOrigin::Local,
            },
        );
        tree.insert_binding(
            module_id,
            name,
            Binding {
                target: BindingTarget::NamespaceOf("late_pkg".to_string()),
                origin: BindingOrigin::Wildcard,
            },
        );
        match tree.lookup(module_id, name) {
            LookupHit::Found { binding, .. } => {
                assert_eq!(binding.origin, BindingOrigin::Wildcard);
            }
            LookupHit::NotFound => panic!("esperava achar binding"),
        }
    }

    // --- caller_anchor ---

    #[test]
    fn caller_anchor_top_level_module_call_falls_back_to_file() {
        // Chamada em nível de módulo, sem NENHUM Function/Class ancestral
        // — mesmo havendo uma função irmã em outro lugar do arquivo.
        let scopes = vec![sf(ScopeKind::Module, 0, 100)];
        let tree = ScopeTree::build(&scopes, Lang::Python);
        let defs = vec![def(NodeLabel::Function, "create", 0, 20)];
        let module_id = tree.scope_at(50);
        assert_eq!(
            tree.caller_anchor(module_id, &defs, (60, 68)),
            CallerAnchor::FileFallback
        );
    }

    #[test]
    fn caller_anchor_resolves_to_enclosing_function() {
        let scopes = vec![
            sf(ScopeKind::Module, 0, 100),
            sf(ScopeKind::Function, 10, 90),
        ];
        let tree = ScopeTree::build(&scopes, Lang::Python);
        let defs = vec![def(NodeLabel::Function, "outer", 10, 90)];
        let fn_id = tree.scope_at(50);
        assert_eq!(
            tree.caller_anchor(fn_id, &defs, (60, 68)),
            CallerAnchor::Def(0)
        );
    }

    #[test]
    fn caller_anchor_variable_never_wins_even_with_same_name_and_overlapping_range() {
        // Achado histórico do oráculo (documentado no design SP3): um
        // `const create = wrap(create)` no top-level colidindo por nome
        // com uma Function irmã `create` gerava self-loop espúrio
        // `Function:create→Function:create`. Fixture adversarial: uma
        // Variable e uma Function com o MESMO nome E o MESMO range
        // (pathológico, de propósito) — o anchor tem que ser
        // inequivocamente a Function, nunca a Variable, mesmo que uma
        // checagem ingênua por nome/range (sem filtrar label) pegasse
        // qualquer uma das duas.
        let scopes = vec![
            sf(ScopeKind::Module, 0, 100),
            sf(ScopeKind::Function, 0, 50),
        ];
        let tree = ScopeTree::build(&scopes, Lang::JavaScript);
        let defs = vec![
            def(NodeLabel::Function, "create", 0, 50),
            def(NodeLabel::Variable, "create", 0, 50),
        ];
        let fn_id = tree.scope_at(20);
        assert_eq!(
            tree.caller_anchor(fn_id, &defs, (20, 30)),
            CallerAnchor::Def(0)
        );
    }

    #[test]
    fn caller_anchor_falls_back_to_class_when_no_function_ancestor() {
        // Call site direto no corpo da classe (fora de qualquer método) —
        // sobe, não acha Function, cai pro fallback Class.
        let scopes = vec![sf(ScopeKind::Module, 0, 100), sf(ScopeKind::Class, 10, 90)];
        let tree = ScopeTree::build(&scopes, Lang::Python);
        let defs = vec![def(NodeLabel::Class, "Greeter", 10, 90)];
        let class_id = tree.scope_at(50);
        assert_eq!(
            tree.caller_anchor(class_id, &defs, (60, 68)),
            CallerAnchor::Def(0)
        );
    }

    #[test]
    fn caller_anchor_picks_narrowest_range_among_multiple_candidates() {
        let scopes = vec![sf(ScopeKind::Function, 0, 100)];
        let tree = ScopeTree::build(&scopes, Lang::JavaScript);
        let defs = vec![
            def(NodeLabel::Function, "wide", 0, 100),
            def(NodeLabel::Function, "narrow", 10, 50),
        ];
        let fn_id = tree.scope_at(20);
        assert_eq!(
            tree.caller_anchor(fn_id, &defs, (20, 30)),
            CallerAnchor::Def(1)
        );
    }
}
