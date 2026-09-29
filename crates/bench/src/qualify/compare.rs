//! Comparação pura entre relações esperadas e relações observadas.
//!
//! Três desfechos para cada relação esperada:
//!
//! - **exata** — a mesma aresta (tipo, origem e destino idênticos);
//! - **granularidade** — existe uma aresta do mesmo tipo que liga os
//!   mesmos símbolos por nome e arquivo, mas com outro label/linha, ou com
//!   a origem atribuída ao `File` que contém o símbolo esperado. É uma
//!   diferença de identidade, não a ausência da relação (spec #1: "separar
//!   diferenças de identidade/granularidade de ausência de uma relação");
//! - **ausente** — nenhuma das anteriores.
//!
//! Em mundo fechado (casos sintéticos), toda aresta observada dos tipos
//! julgados que não pareou com uma expectativa é **indevida**.

use std::collections::BTreeSet;

use serde::Serialize;

use super::model::{Relation, node_file};

/// Identidade frouxa de um nó: arquivo + nome, sem label nem linha.
fn loose(id: &str) -> Option<(&str, &str)> {
    let (label, rest) = id.split_once(':')?;
    if label == "File" {
        return Some((rest, ""));
    }
    let (path_name, _) = rest.rsplit_once('@').unwrap_or((rest, ""));
    let (path, name) = path_name.rsplit_once(':')?;
    Some((path, name))
}

fn same_loose(a: &str, b: &str) -> bool {
    match (loose(a), loose(b)) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

/// A instanciação é esperada como relação com o tipo (`Class`/`Struct`);
/// apontar para o construtor explícito do tipo, no mesmo arquivo, é a
/// mesma relação noutra granularidade.
fn constructor_of(expected_to: &str, actual_to: &str) -> bool {
    let is_type = expected_to.starts_with("Class:") || expected_to.starts_with("Struct:");
    is_type
        && actual_to.starts_with("Constructor:")
        && node_file(expected_to) == node_file(actual_to)
}

fn is_file(id: &str) -> bool {
    id.starts_with("File:")
}

/// A aresta observada `actual` representa a mesma relação que `expected`
/// numa granularidade diferente?
pub fn granular_match(expected: &Relation, actual: &Relation) -> bool {
    if expected.rel != actual.rel
        || !(same_loose(&expected.to, &actual.to) || constructor_of(&expected.to, &actual.to))
    {
        return false;
    }
    if same_loose(&expected.from, &actual.from) {
        return true;
    }
    // origem atribuída ao arquivo que contém o símbolo esperado (ou o
    // inverso): a relação existe, só que noutro nível de identidade.
    let same_file =
        node_file(&expected.from).is_some() && node_file(&expected.from) == node_file(&actual.from);
    same_file && (is_file(&actual.from) || is_file(&expected.from))
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct Outcome {
    pub exact: Vec<Relation>,
    /// (esperada, observada)
    pub granularity: Vec<(Relation, Relation)>,
    pub missing: Vec<Relation>,
    /// Só em mundo fechado.
    pub unexpected: Vec<Relation>,
    /// Armadilhas encontradas (exatas ou por granularidade).
    pub forbidden_hits: Vec<Relation>,
}

/// Compara `expected` com `actual`. `actual` já deve estar restrito ao
/// escopo julgado (tipos de relação; nós da fixture). Com `closed_world`,
/// sobras de `actual` viram `unexpected`.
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
        if actual.iter().any(|a| *a == f || granular_match(f, a)) {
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
            r("CALLS", "Function:a.py:run@1", "Class:b.py:Box@5"),
            r("CALLS", "Function:a.py:top@9", "Function:b.py:go@1"),
            r("IMPORTS", "File:a.py", "File:c.py"),
        ];
        let actual = vec![
            r("CALLS", "Function:a.py:run@1", "Function:b.py:go@1"),
            // construtor apontado para o método em vez da classe
            r("CALLS", "Function:a.py:run@1", "Constructor:b.py:Box@6"),
            // chamada atribuída ao arquivo
            r("CALLS", "File:a.py", "Function:b.py:go@1"),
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
