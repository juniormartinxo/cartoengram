//! Resolução de heranças/escopos que precisam de um `ScopeTree` já
//! materializado com bindings (locais + de import) — segunda "família" de
//! resolução do SP3, paralela a `imports/` (que resolve só os imports em
//! si). Primeiro membro: `heritage` (Task 7), que resolve `DefFact.heritage`
//! (nomes crus de superclasses/interfaces/traits) em arestas EXTENDS/
//! IMPLEMENTS.
pub mod heritage;
