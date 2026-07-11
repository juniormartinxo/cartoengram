//! Busca semântica: matriz de vetores em memória + cosine brute-force
//! (spec §5.3 — o próprio oráculo serve por exact-search; ≤50k nós × 384D por
//! construção). Dedup por node_uid (melhor chunk vence) antes do RRF.

#[derive(Debug, Clone)]
pub struct SemanticRow {
    pub node_uid: String,
    pub chunk_index: u32,
    pub start_line: u64,
    pub end_line: u64,
    pub vector: Vec<f32>,
}

pub struct SemanticMatrix {
    rows: Vec<SemanticRow>,
}

fn cosine_distance(a: &[f32], b: &[f32]) -> f64 {
    let len = a.len().min(b.len());
    let mut dot = 0.0f64;
    let mut na = 0.0f64;
    let mut nb = 0.0f64;
    for i in 0..len {
        let (x, y) = (f64::from(a[i]), f64::from(b[i]));
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        return 1.0;
    }
    1.0 - dot / (na.sqrt() * nb.sqrt())
}

impl SemanticMatrix {
    pub fn new(rows: Vec<SemanticRow>) -> Self {
        SemanticMatrix { rows }
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Top-`limit` node_uids por cosine distance (asc), filtrados por
    /// `max_distance`, dedup por node_uid (menor distância vence), empates
    /// por uid (asc).
    pub fn search(&self, query: &[f32], limit: usize, max_distance: f64) -> Vec<(String, f64)> {
        let mut best: std::collections::HashMap<&str, f64> = std::collections::HashMap::new();
        for row in &self.rows {
            let d = cosine_distance(&row.vector, query);
            if d >= max_distance {
                continue;
            }
            best.entry(row.node_uid.as_str())
                .and_modify(|cur| {
                    if d < *cur {
                        *cur = d;
                    }
                })
                .or_insert(d);
        }
        let mut hits: Vec<(String, f64)> = best
            .into_iter()
            .map(|(uid, d)| (uid.to_string(), d))
            .collect();
        hits.sort_by(|a, b| {
            a.1.partial_cmp(&b.1)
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

    fn row(uid: &str, idx: u32, v: Vec<f32>) -> SemanticRow {
        SemanticRow {
            node_uid: uid.into(),
            chunk_index: idx,
            start_line: 1,
            end_line: 1,
            vector: v,
        }
    }

    #[test]
    fn ranks_by_distance_filters_and_dedups() {
        let m = SemanticMatrix::new(vec![
            row("a", 0, vec![1.0, 0.0, 0.0]),  // d=0 da query
            row("a", 1, vec![0.0, 1.0, 0.0]),  // chunk pior de "a" (dedup)
            row("b", 0, vec![0.9, 0.1, 0.0]),  // perto
            row("c", 0, vec![-1.0, 0.0, 0.0]), // d=2, filtrado por max_distance
        ]);
        let hits = m.search(&[1.0, 0.0, 0.0], 10, 0.6);
        assert_eq!(hits.len(), 2, "{hits:?}");
        assert_eq!(hits[0].0, "a");
        assert!(hits[0].1 < 1e-9, "chunk 0 de a é exato");
        assert_eq!(hits[1].0, "b");
        assert!(hits[1].1 > 0.0 && hits[1].1 < 0.6);
    }

    #[test]
    fn zero_vector_is_max_distance_and_limit_applies() {
        let m = SemanticMatrix::new(vec![
            row("z", 0, vec![0.0, 0.0]),
            row("x", 0, vec![1.0, 0.0]),
            row("y", 0, vec![0.8, 0.2]),
        ]);
        let hits = m.search(&[1.0, 0.0], 1, 0.99);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0, "x");
        assert!(
            m.search(&[0.0, 0.0], 10, 0.99).is_empty(),
            "query zero → d=1"
        );
    }
}
