//! Resolução de heranças/escopos que precisam de um `ScopeTree` já
//! materializado com bindings (locais + de import) — segunda "família" de
//! resolução do SP3, paralela a `imports/` (que resolve só os imports em
//! si). Primeiro membro: `heritage` (Task 7), que resolve `DefFact.heritage`
//! (nomes crus de superclasses/interfaces/traits) em arestas EXTENDS/
//! IMPLEMENTS. Segundo membro: `dispatch` (Task 8), que consome
//! `heritage::HeritageOutput::parents` para construir o índice de MRO
//! (BFS first-seen) e lookup de membros por nome/aridade.
pub mod common;
pub mod dispatch;
pub mod free_calls;
pub mod heritage;
pub mod lookup;
pub mod mro_meta;
pub mod receiver_calls;
