//! BM25 in-process (spec §5.3, decisão de brainstorming: engine próprio) —
//! índice invertido em memória, k1=1.2, b=0.75, desempate total por uid
//! (determinismo). Construído sob demanda e cacheado pelo consumidor
//! (invalidação = reopen-on-swap do SP4).

use crate::tokenize::tokenize;
use std::collections::HashMap;

const K1: f64 = 1.2;
const B: f64 = 0.75;

pub struct Bm25Index {
    /// termo → postings (doc_idx, tf)
    postings: HashMap<String, Vec<(u32, u32)>>,
    doc_uids: Vec<String>,
    doc_len: Vec<u32>,
    avgdl: f64,
}

impl Bm25Index {
    pub fn build(docs: impl IntoIterator<Item = (String, String)>) -> Bm25Index {
        let mut postings: HashMap<String, Vec<(u32, u32)>> = HashMap::new();
        let mut doc_uids = Vec::new();
        let mut doc_len = Vec::new();

        for (uid, text) in docs {
            let doc_idx = doc_uids.len() as u32;
            let terms = tokenize(&text);
            doc_len.push(terms.len() as u32);
            doc_uids.push(uid);

            let mut tf: HashMap<String, u32> = HashMap::new();
            for t in terms {
                *tf.entry(t).or_default() += 1;
            }
            for (term, count) in tf {
                postings.entry(term).or_default().push((doc_idx, count));
            }
        }

        let avgdl = if doc_len.is_empty() {
            0.0
        } else {
            doc_len.iter().map(|&l| f64::from(l)).sum::<f64>() / doc_len.len() as f64
        };
        Bm25Index {
            postings,
            doc_uids,
            doc_len,
            avgdl,
        }
    }

    pub fn doc_count(&self) -> usize {
        self.doc_uids.len()
    }

    /// Top-`limit` por score BM25 (desc), empates por uid (asc).
    pub fn search(&self, query: &str, limit: usize) -> Vec<(String, f64)> {
        let n = self.doc_uids.len() as f64;
        if n == 0.0 {
            return vec![];
        }
        let mut scores: HashMap<u32, f64> = HashMap::new();
        for term in tokenize(query) {
            let Some(posts) = self.postings.get(&term) else {
                continue;
            };
            let df = posts.len() as f64;
            // IDF do BM25 (variante Robertson-Sparck Jones com +1, sempre >= 0)
            let idf = ((n - df + 0.5) / (df + 0.5) + 1.0).ln();
            for &(doc, tf) in posts {
                let tf = f64::from(tf);
                let dl = f64::from(self.doc_len[doc as usize]);
                let denom = tf + K1 * (1.0 - B + B * dl / self.avgdl);
                *scores.entry(doc).or_default() += idf * (tf * (K1 + 1.0)) / denom;
            }
        }
        let mut hits: Vec<(String, f64)> = scores
            .into_iter()
            .map(|(doc, score)| (self.doc_uids[doc as usize].clone(), score))
            .collect();
        hits.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });
        hits.truncate(limit);
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index() -> Bm25Index {
        Bm25Index::build([
            ("d1".into(), "parse git diff hunks".into()),
            ("d2".into(), "parse json config file".into()),
            (
                "d3".into(),
                "git commit git push git pull git fetch git branch".into(),
            ),
            ("d4".into(), "chocolate cake recipe".into()),
        ])
    }

    #[test]
    fn rare_term_beats_common_term() {
        let idx = index();
        // "diff" só existe em d1; "git" em d1 e d3
        let hits = idx.search("diff", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0, "d1");
    }

    #[test]
    fn shorter_doc_wins_for_same_tf() {
        let idx = index();
        // "parse" tem tf=1 em d1 (4 termos) e d2 (4 termos) — empate por uid
        let hits = idx.search("parse", 10);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].0, "d1", "empate resolvido por uid asc");
        // "git": tf=1 em d1 (doc curto) vs tf=6 em d3 (doc longo) — tf domina
        // mas a saturação k1 limita; conferência de ordem determinística:
        let hits = idx.search("git", 10);
        assert_eq!(hits.len(), 2);
        assert!(hits[0].1 > hits[1].1, "sem empate acidental: {hits:?}");
    }

    #[test]
    fn multi_term_query_accumulates_and_ranks() {
        let idx = index();
        let hits = idx.search("parse git diff", 10);
        assert_eq!(hits[0].0, "d1", "d1 casa os 3 termos: {hits:?}");
        assert!(hits.iter().all(|(_, s)| *s > 0.0));
    }

    #[test]
    fn camel_case_query_matches_split_terms() {
        let idx = Bm25Index::build([("f".into(), "fn parseGitDiff(x)".into())]);
        let hits = idx.search("GitDiff", 10);
        assert_eq!(hits.len(), 1, "camelCase dos dois lados: {hits:?}");
    }

    #[test]
    fn empty_index_and_unknown_terms() {
        let idx = Bm25Index::build(Vec::<(String, String)>::new());
        assert!(idx.search("anything", 5).is_empty());
        let idx = index();
        assert!(idx.search("inexistente_zzz", 5).is_empty());
        assert_eq!(idx.doc_count(), 4);
    }
}
