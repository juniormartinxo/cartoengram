//! Resolução de imports (SP3 Tasks 5-6): duas fases ortogonais.
//!
//! - `paths` (Task 5): path-resolution — dado o texto cru de um `ImportFact`
//!   (`ImportFact::source`) e o conjunto de arquivos do repositório, decide
//!   para qual arquivo (se algum) ele aponta. Puramente algorítmico, cadeia
//!   de estratégias por linguagem.
//! - Materialização de bindings (Task 6, futura, `imports::finalize`) monta
//!   os bindings de módulo e as arestas IMPORTS a partir das resoluções
//!   desta fase — fora do escopo deste módulo.
pub mod paths;
