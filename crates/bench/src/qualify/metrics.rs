//! Contagens e taxas por linguagem e construção.
//!
//! Duas taxas convivem: a **estrita** conta só relações exatas; a **com
//! granularidade** conta também a mesma relação noutra identidade como
//! encontrada. As duas são publicadas para que uma diferença de
//! identidade não se confunda com relação ausente nem seja escondida.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::model::{CaseKind, Corpus, Support};
use super::report::{CaseReport, SampleReport, SampleStatus};

#[derive(Debug, Default, Clone, Serialize)]
pub struct Tally {
    pub expected: usize,
    pub exact: usize,
    pub granularity: usize,
    /// Falsos negativos.
    pub missing: usize,
    /// Falsos positivos (só mundo fechado: casos sintéticos).
    pub unexpected: usize,
    /// Amostras cujo repositório não pôde ser analisado: fora do
    /// denominador, e nunca contadas como aprovadas.
    pub not_run: usize,
    pub precision: Option<f64>,
    pub precision_with_granularity: Option<f64>,
    pub recall: Option<f64>,
    pub recall_with_granularity: Option<f64>,
}

impl Tally {
    fn add_case(&mut self, c: &CaseReport) {
        self.expected += c.expected;
        self.exact += c.outcome.exact.len();
        self.granularity += c.outcome.granularity.len();
        self.missing += c.outcome.missing.len();
        self.unexpected += c.outcome.unexpected.len();
    }

    fn finish(&mut self, closed_world: bool) {
        let ratio = |num: usize, den: usize| (den > 0).then(|| num as f64 / den as f64);
        let found = self.exact + self.granularity;
        self.recall = ratio(self.exact, self.expected);
        self.recall_with_granularity = ratio(found, self.expected);
        if closed_world {
            let observed = found + self.unexpected;
            self.precision = ratio(self.exact, observed);
            self.precision_with_granularity = ratio(found, observed);
        }
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Metrics {
    /// Todos os casos sintéticos por linguagem (FP/FN por linguagem).
    pub cases_all_by_language: BTreeMap<String, Tally>,
    /// Casos sintéticos positivos por linguagem.
    pub cases_by_language: BTreeMap<String, Tally>,
    /// Casos sintéticos positivos por (linguagem, construção).
    pub cases_by_construct: BTreeMap<String, Tally>,
    /// Casos negativos e inconclusivos por linguagem.
    pub negatives_by_language: BTreeMap<String, Tally>,
    /// Amostras reais por linguagem (só recall: mundo aberto).
    pub samples_by_language: BTreeMap<String, Tally>,
    /// (linguagem, construção) declaradas sem nenhum caso nem amostra.
    pub without_sample: Vec<String>,
}

pub fn metrics(corpus: &Corpus, cases: &[CaseReport], samples: &[SampleReport]) -> Metrics {
    let mut m = Metrics::default();
    for (spec, c) in corpus.cases.iter().zip(cases) {
        m.cases_all_by_language
            .entry(c.language.clone())
            .or_default()
            .add_case(c);
        match c.kind {
            CaseKind::Positive => {
                m.cases_by_language
                    .entry(c.language.clone())
                    .or_default()
                    .add_case(c);

                // por construção: cada expectativa conta na sua; as
                // indevidas, sem expectativa de origem, na do caso.
                let o = &c.outcome;
                for e in &spec.expect {
                    let construct = e.construct.as_deref().unwrap_or(&spec.construct);
                    let t = m
                        .cases_by_construct
                        .entry(format!("{} / {construct}", c.language))
                        .or_default();
                    let r = e.relation();
                    t.expected += 1;
                    if o.exact.contains(&r) {
                        t.exact += 1;
                    } else if o.granularity.iter().any(|(x, _)| *x == r) {
                        t.granularity += 1;
                    } else {
                        t.missing += 1;
                    }
                }
                m.cases_by_construct
                    .entry(format!("{} / {}", c.language, c.construct))
                    .or_default()
                    .unexpected += o.unexpected.len();
            }
            CaseKind::Negative | CaseKind::Inconclusive => {
                m.negatives_by_language
                    .entry(c.language.clone())
                    .or_default()
                    .add_case(c);
            }
        }
    }
    for t in m
        .cases_all_by_language
        .values_mut()
        .chain(m.cases_by_language.values_mut())
        .chain(m.cases_by_construct.values_mut())
        .chain(m.negatives_by_language.values_mut())
    {
        t.finish(true);
    }

    for s in samples {
        let t = m.samples_by_language.entry(s.language.clone()).or_default();
        match s.status {
            SampleStatus::NotRun => {
                t.not_run += 1;
                continue;
            }
            SampleStatus::Exact => t.exact += 1,
            SampleStatus::Granularity => t.granularity += 1,
            SampleStatus::Missing => t.missing += 1,
        }
        t.expected += 1;
    }
    for t in m.samples_by_language.values_mut() {
        t.finish(false);
    }

    let covered: BTreeSet<(String, String)> = corpus
        .cases
        .iter()
        .flat_map(|c| {
            std::iter::once((c.language.clone(), c.construct.clone())).chain(
                c.expect
                    .iter()
                    .chain(&c.forbid)
                    .filter_map(|e| e.construct.clone().map(|k| (c.language.clone(), k))),
            )
        })
        .chain(
            corpus
                .samples
                .iter()
                .map(|s| (s.language.clone(), s.construct.clone())),
        )
        .collect();
    for c in &corpus.constructs {
        for (lang, support) in &c.support {
            if *support != Support::Unsupported && !covered.contains(&(lang.clone(), c.id.clone()))
            {
                m.without_sample.push(format!("{lang} / {}", c.id));
            }
        }
    }
    m.without_sample.sort();
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn granularity_is_found_in_the_lenient_rates_only() {
        let mut t = Tally {
            expected: 2,
            exact: 1,
            granularity: 1,
            ..Tally::default()
        };
        t.finish(true);
        assert_eq!(t.recall, Some(0.5));
        assert_eq!(t.recall_with_granularity, Some(1.0));
        assert_eq!(t.precision, Some(0.5));
        assert_eq!(t.precision_with_granularity, Some(1.0));

        let mut open = Tally {
            expected: 2,
            exact: 1,
            granularity: 1,
            ..Tally::default()
        };
        open.finish(false);
        assert_eq!(open.precision, None, "mundo aberto não tem precisão");
        assert_eq!(open.recall_with_granularity, Some(1.0));
    }
}
