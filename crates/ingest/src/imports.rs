//! Resolução de imports (SP3 Tasks 5-6): duas fases ortogonais.
//!
//! - `paths` (Task 5): path-resolution — dado o texto cru de um import e o
//!   conjunto de arquivos do repositório, decide para qual arquivo (se
//!   algum) ele aponta. Puramente algorítmico, cadeia de estratégias por
//!   linguagem. **Contrato de entrada do `source` — não é uniforme entre
//!   linguagens:** para Python e TS/JS, `source` é `ImportFact::source`
//!   passado direto (já é o caminho completo do módulo). Para Rust,
//!   `ImportFact::source` **exclui o último segmento** do path (`use
//!   a::b::C;` produz `source: "a::b"`, `names: [{name: "C"}]` — ver
//!   `rust_import_vectors` em `parse.rs`) — quem chama `resolve_import_path`
//!   para Rust precisa **reconstruir o path completo** primeiro
//!   (`format!("{}::{}", import_fact.source, imported_name.name)`, ou só
//!   `import_fact.source` quando não há `names` — `Wildcard`/`use a::*;`)
//!   antes de passar como `source`. Chamar com `import_fact.source` puro
//!   para Rust resolve sistematicamente um segmento curto demais (Task 6,
//!   que materializa os bindings a partir daqui, precisa fazer essa
//!   reconstrução).
//! - Materialização de bindings (Task 6, `imports::finalize`): monta os
//!   bindings de módulo, `namespace_targets` e as arestas IMPORTS a partir
//!   das resoluções desta fase, via Tarjan SCC (iterativo) + fixpoint
//!   bounded (cadeias de reexport, inclusive ciclos de import).
pub mod finalize;
pub mod paths;
pub mod tsconfig;
