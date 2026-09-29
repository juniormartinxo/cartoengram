//! Comparação pura entre relações esperadas e relações observadas.
//!
//! Três desfechos para cada relação esperada:
//!
//! - **exata** — a mesma aresta (tipo, origem e destino idênticos);
//! - **granularidade** — a mesma relação noutra identidade: os mesmos
//!   símbolos (arquivo, nome e linha) com outro label, a instanciação
//!   apontando para o construtor explícito do tipo, ou a origem atribuída
//!   ao `File` que contém o símbolo esperado. É diferença de identidade, não
//!   ausência (spec #1: "separar diferenças de identidade/granularidade de
//!   ausência de uma relação");
//! - **ausente** — nenhuma das anteriores.
//!
//! Homônimos no mesmo arquivo (mesmo nome, linhas diferentes) são
//! símbolos distintos: uma aresta para o homônimo errado é indevida, não
//! granularidade.
//!
//! Em mundo fechado (casos sintéticos), toda aresta observada que não
//! pareou com uma expectativa é **indevida**.

use std::collections::BTreeSet;

use serde::Serialize;

use super::model::{NodeId, Relation};

/// Mesmo símbolo, admitindo label diferente.
fn same_symbol(a: &str, b: &str) -> bool {
    match (NodeId::parse(a), NodeId::parse(b)) {
        (Ok(x), Ok(y)) => x.same_symbol(&y),
        _ => a == b,
    }
}

/// A instanciação é esperada como relação com o tipo (`Class`/`Struct`);
/// apontar para o construtor explícito do tipo, no mesmo arquivo, é a
/// mesma relação noutra granularidade.
fn constructor_of(expected_to: &str, actual_to: &str) -> bool {
    match (NodeId::parse(expected_to), NodeId::parse(actual_to)) {
        (Ok(e), Ok(a)) => {
            matches!(e.label, "Class" | "Struct") && a.label == "Constructor" && e.file == a.file
        }
        _ => false,
    }
}

/// Origem atribuída ao arquivo que contém o símbolo esperado (ou o
/// inverso).
fn file_attribution(expected_from: &str, actual_from: &str) -> bool {
    match (NodeId::parse(expected_from), NodeId::parse(actual_from)) {
        (Ok(e), Ok(a)) => e.file == a.file && (e.is_file() || a.is_file()),
        _ => false,
    }
}

/// A aresta observada `actual` representa a mesma relação que `expected`
/// numa granularidade diferente?
pub fn granular_match(expected: &Relation, actual: &Relation) -> bool {
    expected.rel == actual.rel
        && (same_symbol(&expected.to, &actual.to) || constructor_of(&expected.to, &actual.to))
        && (same_symbol(&expected.from, &actual.from)
            || file_attribution(&expected.from, &actual.from))
}

/// A aresta observada atinge a armadilha? Só os mesmos símbolos — sem
/// atribuição ao arquivo nem troca pelo construtor, que fariam uma aresta
/// legítima vizinha acusar a armadilha.
fn hits_forbidden(forbidden: &Relation, actual: &Relation) -> bool {
    forbidden.rel == actual.rel
        && same_symbol(&forbidden.from, &actual.from)
        && same_symbol(&forbidden.to, &actual.to)
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct Outcome {
    pub exact: Vec<Relation>,
    /// (esperada, observada)
    pub granularity: Vec<(Relation, Relation)>,
    pub missing: Vec<Relation>,
    /// Só em mundo fechado.
    pub unexpected: Vec<Relation>,
    /// Armadilhas encontradas.
    pub forbidden_hits: Vec<Relation>,
}

/// Compara `expected` com `actual`. `actual` já deve estar restrito aos
/// tipos de relação julgados. Com `closed_world`, sobras de `actual` viram
/// `unexpected`.
pub fn compare(
    expected: &[Relation],
    forbidden: &[Relation],
    actual: &[Relation],
    closed_world: bool,
) -> Outcome {
    let actual: BTreeSet<&Relation> = actual.iter().collect();
    let mut used: BTreeSet<&Relation> = BTreeSet::new();
    let mut out = Outcome::default();

    let mut pending = Vec::new();
    for e in expected {
        if let Some(a) = actual.get(e) {
            used.insert(a);
            out.exact.push(e.clone());
        } else {
            pending.push(e);
        }
    }
    for e in pending {
        let hit = actual
            .iter()
            .find(|a| !used.contains(**a) && granular_match(e, a))
            .copied();
        match hit {
            Some(a) => {
                used.insert(a);
                out.granularity.push((e.clone(), a.clone()));
            }
            None => out.missing.push(e.clone()),
        }
    }

    for f in forbidden {
        if actual.iter().any(|a| hits_forbidden(f, a)) {
            out.forbidden_hits.push(f.clone());
        }
    }

    if closed_world {
        out.unexpected = actual
            .iter()
            .filter(|a| !used.contains(**a))
            .map(|a| (*a).clone())
            .collect();
    }

    out.exact.sort();
    out.granularity.sort();
    out.missing.sort();
    out.forbidden_hits.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(rel: &str, from: &str, to: &str) -> Relation {
        Relation {
            rel: rel.into(),
            from: from.into(),
            to: to.into(),
        }
    }

    #[test]
    fn exact_granular_missing_and_unexpected() {
        let expected = vec![
            r("CALLS", "Function:a.py:run@1", "Function:b.py:go@1"),
            r("CALLS", "Function:a.py:top@9", "Function:b.py:go@1"),
            r("CALLS", "Method:a.py:tick@3", "Function:b.py:go@1"),
            r("IMPORTS", "File:a.py", "File:c.py"),
        ];
        let actual = vec![
            r("CALLS", "Function:a.py:run@1", "Function:b.py:go@1"),
            // chamada atribuída ao arquivo
            r("CALLS", "File:a.py", "Function:b.py:go@1"),
            // mesmo símbolo com outro label
            r("CALLS", "Function:a.py:tick@3", "Function:b.py:go@1"),
            r("CALLS", "Function:a.py:run@1", "Function:c.py:other@2"),
        ];
        let o = compare(&expected, &[], &actual, true);
        assert_eq!(o.exact.len(), 1);
        assert_eq!(o.granularity.len(), 2);
        assert_eq!(o.missing, vec![r("IMPORTS", "File:a.py", "File:c.py")]);
        assert_eq!(
            o.unexpected,
            vec![r("CALLS", "Function:a.py:run@1", "Function:c.py:other@2")]
        );
    }

    #[test]
    fn homonym_in_same_file_is_not_granularity() {
        // py-receptor-atribuicao: total@2 (Invoice) × total@7 (Receipt)
        let expected = vec![r(
            "CALLS",
            "Function:billing.py:invoice_total@4",
            "Method:models.py:total@2",
        )];
        let wrong_target = vec![r(
            "CALLS",
            "Function:billing.py:invoice_total@4",
            "Method:models.py:total@7",
        )];
        let o = compare(&expected, &[], &wrong_target, true);
        assert!(o.granularity.is_empty());
        assert_eq!(o.missing.len(), 1);
        assert_eq!(o.unexpected.len(), 1);

        // a aresta certa não acusa a armadilha do homônimo
        let o = compare(&expected, &wrong_target, &expected, true);
        assert!(o.forbidden_hits.is_empty());
        assert_eq!(o.exact.len(), 1);
    }

    #[test]
    fn open_world_ignores_leftovers_but_flags_forbidden() {
        let forbid = vec![r("CALLS", "Function:a.ts:f@1", "Function:b.ts:g@1")];
        let actual = vec![
            r("CALLS", "Function:a.ts:f@1", "Function:b.ts:g@1"),
            r("CALLS", "Function:a.ts:f@1", "Function:z.ts:h@1"),
        ];
        let o = compare(&[], &forbid, &actual, false);
        assert!(o.unexpected.is_empty());
        assert_eq!(o.forbidden_hits, forbid);
    }

    #[test]
    fn forbidden_ignores_file_attribution() {
        let forbid = vec![r(
            "CALLS",
            "Function:c.py:describe@8",
            "Function:a.py:load@1",
        )];
        let actual = vec![r("CALLS", "File:c.py", "Function:a.py:load@1")];
        assert!(
            compare(&[], &forbid, &actual, false)
                .forbidden_hits
                .is_empty()
        );
    }

    #[test]
    fn an_actual_edge_pairs_with_one_expectation_only() {
        let expected = vec![
            r("CALLS", "Function:a.py:f@1", "Function:b.py:g@1"),
            r("CALLS", "Function:a.py:f@1", "Function:b.py:g@7"),
        ];
        let actual = vec![r("CALLS", "Function:a.py:f@1", "Function:b.py:g@1")];
        let o = compare(&expected, &[], &actual, true);
        assert_eq!(o.exact.len(), 1);
        assert_eq!(o.missing.len(), 1);
        assert!(o.granularity.is_empty());
    }

    #[test]
    fn explicit_constructor_is_granularity_of_the_class() {
        let expected = vec![r("CALLS", "Function:q.js:fill@20", "Class:q.js:Queue@5")];
        let actual = vec![r(
            "CALLS",
            "Function:q.js:fill@20",
            "Constructor:q.js:constructor@6",
        )];
        let o = compare(&expected, &[], &actual, true);
        assert_eq!(o.granularity.len(), 1);
        assert!(o.unexpected.is_empty());
    }
}
