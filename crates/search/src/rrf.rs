//! Fusão RRF — Reciprocal Rank Fusion, K=60 (spec §5.3, paridade com o
//! oráculo `hybrid-search.ts`): `score(d) = Σ 1/(K + rank_i)`, rank 1-based.
//! Merge por uid (divergência consciente do oráculo, que funde por filePath).

pub const RRF_K: f64 = 60.0;

#[derive(Debug, Clone)]
pub struct RrfHit {
    pub uid: String,
    pub score: f64,
    pub sources: Vec<&'static str>,
    pub bm25_rank: Option<usize>,
    pub semantic_distance: Option<f64>,
}

/// `bm25`: (uid, score) já ranqueado; `semantic`: (uid, cosine distance) já
/// ranqueado. Retorna top-`limit` por score RRF (desc), empate por uid (asc).
pub fn rrf_merge(
    bm25: &[(String, f64)],
    semantic: &[(String, f64)],
    limit: usize,
) -> Vec<RrfHit> {
    let mut merged: std::collections::HashMap<&str, RrfHit> = std::collections::HashMap::new();

    for (i, (uid, _score)) in bm25.iter().enumerate() {
        let rank = i + 1;
        merged.insert(
            uid.as_str(),
            RrfHit {
                uid: uid.clone(),
                score: 1.0 / (RRF_K + rank as f64),
                sources: vec!["bm25"],
                bm25_rank: Some(rank),
                semantic_distance: None,
            },
        );
    }

    for (i, (uid, distance)) in semantic.iter().enumerate() {
        let rank = i + 1;
        let rrf = 1.0 / (RRF_K + rank as f64);
        match merged.get_mut(uid.as_str()) {
            Some(hit) => {
                hit.score += rrf;
                hit.sources.push("semantic");
                hit.semantic_distance = Some(*distance);
            }
            None => {
                merged.insert(
                    uid.as_str(),
                    RrfHit {
                        uid: uid.clone(),
                        score: rrf,
                        sources: vec!["semantic"],
                        bm25_rank: None,
                        semantic_distance: Some(*distance),
                    },
                );
            }
        }
    }

    let mut hits: Vec<RrfHit> = merged.into_values().collect();
    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.uid.cmp(&b.uid))
    });
    hits.truncate(limit);
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[(&str, f64)]) -> Vec<(String, f64)> {
        v.iter().map(|(u, x)| (u.to_string(), *x)).collect()
    }

    #[test]
    fn k60_scores_are_exact() {
        let hits = rrf_merge(&s(&[("a", 9.0), ("b", 5.0)]), &[], 10);
        assert_eq!(hits[0].uid, "a");
        assert!((hits[0].score - 1.0 / 61.0).abs() < 1e-12);
        assert!((hits[1].score - 1.0 / 62.0).abs() < 1e-12);
        assert_eq!(hits[0].sources, vec!["bm25"]);
        assert_eq!(hits[0].bm25_rank, Some(1));
    }

    #[test]
    fn intersection_sums_and_wins() {
        // "b" é rank 2 no bm25 e rank 1 no semantic → soma vence o rank 1 solitário
        let hits = rrf_merge(
            &s(&[("a", 9.0), ("b", 5.0)]),
            &s(&[("b", 0.2), ("c", 0.4)]),
            10,
        );
        assert_eq!(hits[0].uid, "b");
        assert!((hits[0].score - (1.0 / 62.0 + 1.0 / 61.0)).abs() < 1e-12);
        assert_eq!(hits[0].sources, vec!["bm25", "semantic"]);
        assert_eq!(hits[0].semantic_distance, Some(0.2));
        // "a" (1/61) > "c" (1/62)
        assert_eq!(hits[1].uid, "a");
        assert_eq!(hits[2].uid, "c");
        assert_eq!(hits[2].sources, vec!["semantic"]);
    }

    #[test]
    fn semantic_only_and_limit() {
        let hits = rrf_merge(&[], &s(&[("x", 0.1), ("y", 0.3), ("z", 0.5)]), 2);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].uid, "x");
        assert!(hits[0].bm25_rank.is_none());
    }

    #[test]
    fn tie_breaks_by_uid() {
        // mesmos ranks em listas disjuntas → scores idênticos → uid asc
        let hits = rrf_merge(&s(&[("bbb", 1.0)]), &s(&[("aaa", 0.2)]), 10);
        assert_eq!(hits[0].uid, "aaa");
        assert_eq!(hits[1].uid, "bbb");
    }
}
