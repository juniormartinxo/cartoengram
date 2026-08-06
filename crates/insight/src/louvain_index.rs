//! Porte fiel do `UndirectedLouvainIndex` (graphology-indices/louvain.js) —
//! SP6 Task 1. Estrutura CSR (starts/neighborhood/weights preenchidos de trás
//! para frente, exatamente como o original), comunidades com pilha de ids
//! `unused`, e o MESMO detalhe de fidelidade no `zoom_out`: o JS itera
//! `for (cj in adj)` sobre chaves integer-like em ORDEM NUMÉRICA — aqui,
//! `BTreeMap<u32, f64>`. Pesos são sempre 1.0 no nosso uso (o oráculo
//! constrói o grafo de clustering sem pesos), mas o índice porta o caso
//! geral. Valores de referência dos testes extraídos do JS real.

// `delta`/`delta_with_own_community` existem no UndirectedLouvainIndex
// original (graphology-indices) e são mantidos porque o cabeçalho deste
// módulo promete portar o caso geral, não só o caminho que usamos.
#![allow(dead_code)]

use std::collections::BTreeMap;

pub struct UndirectedLouvainIndex {
    /// Nº de nós do nível atual (comunidades após zoom_out).
    pub c: usize,
    /// Peso total das arestas (M).
    pub m: f64,
    /// Nº de células de aresta do nível atual (E = 2×arestas sem self-loop).
    pub e: usize,
    /// Topo da pilha de ids de comunidade não usados.
    pub u: usize,
    pub resolution: f64,
    pub level: usize,
    /// Nº de nós ORIGINAIS (len do mapping).
    n: usize,
    pub neighborhood: Vec<u32>,
    pub weights: Vec<f64>,
    pub loops: Vec<f64>,
    pub starts: Vec<u32>,
    pub belongings: Vec<u32>,
    /// nó original → comunidade corrente (atualizado a cada zoom_out).
    pub mapping: Vec<u32>,
    pub counts: Vec<u32>,
    pub unused: Vec<u32>,
    pub total_weights: Vec<f64>,
}

impl UndirectedLouvainIndex {
    /// `nodes` são os índices `0..node_count` (a ordem de inserção do grafo
    /// de clustering é responsabilidade do chamador — ela é parte do contrato
    /// de fidelidade). `edges` na ordem de inserção, sem duplicatas por par;
    /// self-loops suportados como no original.
    pub fn new(node_count: usize, edges: &[(u32, u32)], resolution: f64) -> Self {
        let self_loops = edges.iter().filter(|(a, b)| a == b).count();
        let size = (edges.len() - self_loops) * 2;

        let mut idx = UndirectedLouvainIndex {
            c: node_count,
            m: 0.0,
            e: size,
            u: 0,
            resolution,
            level: 0,
            n: node_count,
            neighborhood: vec![0; size],
            weights: vec![0.0; size],
            loops: vec![0.0; node_count],
            starts: vec![0; node_count + 1],
            belongings: (0..node_count as u32).collect(),
            mapping: Vec::new(),
            counts: vec![1; node_count],
            unused: vec![0; node_count],
            total_weights: vec![0.0; node_count],
        };

        // starts como acumulado do grau (sem self-loops), depois preenchido
        // de trás para frente — mesma mecânica do original
        let mut degree_no_loops = vec![0u32; node_count];
        for &(a, b) in edges {
            if a != b {
                degree_no_loops[a as usize] += 1;
                degree_no_loops[b as usize] += 1;
            }
        }
        let mut n_acc = 0u32;
        // Laço sobre vetores PARALELOS: lê `degree_no_loops[i]` e escreve
        // `idx.starts[i]` no mesmo índice — espelha o `for (i = 0; i < n; i++)`
        // do JS. Iterar por elemento num deles obrigaria a reescrever a forma
        // do porte.
        #[allow(clippy::needless_range_loop)]
        for i in 0..node_count {
            n_acc += degree_no_loops[i];
            idx.starts[i] = n_acc;
        }

        for &(source, target) in edges {
            let weight = 1.0f64;
            idx.m += weight;
            if source == target {
                idx.total_weights[source as usize] += weight * 2.0;
                idx.loops[source as usize] = weight * 2.0;
            } else {
                idx.total_weights[source as usize] += weight;
                idx.total_weights[target as usize] += weight;
                idx.starts[source as usize] -= 1;
                let start_source = idx.starts[source as usize] as usize;
                idx.starts[target as usize] -= 1;
                let start_target = idx.starts[target as usize] as usize;
                idx.neighborhood[start_source] = target;
                idx.neighborhood[start_target] = source;
                idx.weights[start_source] = weight;
                idx.weights[start_target] = weight;
            }
        }
        idx.starts[node_count] = idx.e as u32;
        idx.mapping = idx.belongings.clone();
        idx
    }

    pub fn isolate(&mut self, i: usize, degree: f64) -> u32 {
        let current = self.belongings[i];
        if self.counts[current as usize] == 1 {
            return current;
        }
        self.u -= 1;
        let new_community = self.unused[self.u];
        let loops = self.loops[i];
        self.total_weights[current as usize] -= degree + loops;
        self.total_weights[new_community as usize] += degree + loops;
        self.belongings[i] = new_community;
        self.counts[current as usize] -= 1;
        self.counts[new_community as usize] += 1;
        new_community
    }

    pub fn move_node(&mut self, i: usize, degree: f64, target_community: u32) {
        let current = self.belongings[i];
        let loops = self.loops[i];
        self.total_weights[current as usize] -= degree + loops;
        self.total_weights[target_community as usize] += degree + loops;
        self.belongings[i] = target_community;
        let now_empty = self.counts[current as usize] == 1;
        self.counts[current as usize] -= 1;
        self.counts[target_community as usize] += 1;
        if now_empty {
            self.unused[self.u] = current;
            self.u += 1;
        }
    }

    pub fn compute_node_degree(&self, i: usize) -> f64 {
        let (o, l) = self.bounds(i);
        self.weights[o..l].iter().sum()
    }

    pub fn bounds(&self, i: usize) -> (usize, usize) {
        (self.starts[i] as usize, self.starts[i + 1] as usize)
    }

    pub fn expensive_move(&mut self, i: usize, ci: u32) {
        let degree = self.compute_node_degree(i);
        self.move_node(i, degree, ci);
    }

    /// Agrega o nível atual num grafo induzido de comunidades — porte do
    /// zoomOut (renumbering por primeira aparição; adjacência agregada
    /// iterada em ORDEM NUMÉRICA de comunidade, como `for-in` de chaves
    /// inteiras no JS). Retorna `newLabels` (comunidade antiga → nova),
    /// consumido pelo Addenda do Leiden no re-merge das macro-comunidades.
    pub fn zoom_out(&mut self) -> std::collections::HashMap<u32, u32> {
        struct Induced {
            adj: BTreeMap<u32, f64>,
            total_weights: f64,
            internal_weights: f64,
        }
        let mut new_labels: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        let mut induced: Vec<Induced> = Vec::with_capacity(self.c - self.u);

        let mut c_next: u32 = 0;
        for i in 0..self.c {
            let ci = self.belongings[i];
            let label = *new_labels.entry(ci).or_insert_with(|| {
                let l = c_next;
                induced.push(Induced {
                    adj: BTreeMap::new(),
                    total_weights: self.total_weights[ci as usize],
                    internal_weights: 0.0,
                });
                c_next += 1;
                l
            });
            self.belongings[i] = label;
        }

        for i in 0..self.n {
            self.mapping[i] = self.belongings[self.mapping[i] as usize];
        }

        for i in 0..self.c {
            let ci = self.belongings[i];
            let (s, l) = (self.starts[i] as usize, self.starts[i + 1] as usize);
            let data = &mut induced[ci as usize];
            data.internal_weights += self.loops[i];
            for j in s..l {
                let n = self.neighborhood[j] as usize;
                let cj = self.belongings[n];
                if ci == cj {
                    data.internal_weights += self.weights[j];
                } else {
                    *data.adj.entry(cj).or_insert(0.0) += self.weights[j];
                }
            }
        }

        let c = c_next as usize;
        self.c = c;
        let mut n_cell = 0usize;
        let mut e = 0usize;
        // Laço sobre vetores PARALELOS: lê `induced[ci]` e escreve
        // `total_weights`/`loops`/`counts`/`starts`/`belongings[ci]` — cinco
        // vetores no mesmo índice. Espelha o `for (ci = 0; ci < c; ci++)` do JS.
        #[allow(clippy::needless_range_loop)]
        for ci in 0..c {
            let data = &induced[ci];
            self.total_weights[ci] = data.total_weights;
            self.loops[ci] = data.internal_weights;
            self.counts[ci] = 1;
            self.starts[ci] = n_cell as u32;
            self.belongings[ci] = ci as u32;
            for (&cj, &w) in &data.adj {
                self.neighborhood[n_cell] = cj;
                self.weights[n_cell] = w;
                e += 1;
                n_cell += 1;
            }
        }
        self.starts[c] = e as u32;
        self.e = e;
        self.u = 0;
        self.level += 1;
        new_labels
    }

    pub fn modularity(&self) -> f64 {
        let m2 = self.m * 2.0;
        let mut internal = vec![0.0f64; self.c];
        for i in 0..self.c {
            let ci = self.belongings[i] as usize;
            internal[ci] += self.loops[i];
            let (s, l) = self.bounds(i);
            for j in s..l {
                let cj = self.belongings[self.neighborhood[j] as usize] as usize;
                if ci == cj {
                    internal[ci] += self.weights[j];
                }
            }
        }
        let mut q = 0.0;
        // Laço sobre vetores PARALELOS: lê `internal[i]` e
        // `self.total_weights[i]` no mesmo índice para acumular a modularity.
        // Espelha o `for (i = 0; i < c; i++)` do JS.
        #[allow(clippy::needless_range_loop)]
        for i in 0..self.c {
            q += internal[i] / m2 - (self.total_weights[i] / m2).powi(2) * self.resolution;
        }
        q
    }

    pub fn delta(&self, i: usize, degree: f64, target_community_degree: f64, target: u32) -> f64 {
        let m = self.m;
        let total = self.total_weights[target as usize];
        let degree = degree + self.loops[i];
        target_community_degree / m - (total * degree * self.resolution) / (2.0 * m * m)
    }

    pub fn delta_with_own_community(
        &self,
        i: usize,
        degree: f64,
        target_community_degree: f64,
        target: u32,
    ) -> f64 {
        let m = self.m;
        let total = self.total_weights[target as usize];
        let degree = degree + self.loops[i];
        target_community_degree / m - ((total - degree) * degree * self.resolution) / (2.0 * m * m)
    }

    pub fn fast_delta(
        &self,
        i: usize,
        degree: f64,
        target_community_degree: f64,
        target: u32,
    ) -> f64 {
        let m = self.m;
        let total = self.total_weights[target as usize];
        let degree = degree + self.loops[i];
        target_community_degree - (degree * total * self.resolution) / (2.0 * m)
    }

    pub fn fast_delta_with_own_community(
        &self,
        i: usize,
        degree: f64,
        target_community_degree: f64,
        target: u32,
    ) -> f64 {
        let m = self.m;
        let total = self.total_weights[target as usize];
        let degree = degree + self.loops[i];
        target_community_degree - (degree * (total - degree) * self.resolution) / (2.0 * m)
    }

    /// Partição final: nó original → comunidade do nível corrente.
    pub fn collect(&self) -> Vec<u32> {
        self.mapping.clone()
    }
}

// Valores de modularity extraídos do graphology-indices REAL via `node -e`,
// com 17 dígitos; os asserts comparam com tolerância 1e-15.
#[cfg(test)]
#[allow(clippy::excessive_precision)]
mod tests {
    use super::*;

    /// Grafo de referência: 2 triângulos (a,b,c) e (d,e,f) ligados por c—d.
    /// Valores extraídos do graphology-indices REAL via `node -e`.
    fn reference_index() -> UndirectedLouvainIndex {
        let edges = [(0, 1), (1, 2), (0, 2), (3, 4), (4, 5), (3, 5), (2, 3)];
        UndirectedLouvainIndex::new(6, &edges, 1.0)
    }

    #[test]
    fn construction_matches_js_reference() {
        let idx = reference_index();
        assert_eq!(idx.m, 7.0, "M");
        assert_eq!(idx.e, 14, "E");
        assert_eq!(idx.starts, vec![0, 2, 4, 7, 10, 12, 14], "CSR starts");
        // modularity com todos singletons (referência JS com 17 dígitos)
        let q = idx.modularity();
        let expected = -0.17346938775510201;
        assert!(
            (q - expected).abs() < 1e-15,
            "got {q:.17}, want {expected:.17}"
        );
    }

    #[test]
    fn isolate_move_and_modularity_match_js() {
        let mut idx = reference_index();
        // sequência de referência: isolate(1, deg=2) então move(1, 2, belongings[0])
        let deg = idx.compute_node_degree(1);
        assert_eq!(deg, 2.0);
        idx.isolate(1, deg);
        let target = idx.belongings[0];
        idx.move_node(1, deg, target);
        let q = idx.modularity();
        let expected = -0.071428571428571411;
        assert!(
            (q - expected).abs() < 1e-15,
            "got {q:.17}, want {expected:.17}"
        );
    }

    #[test]
    fn zoom_out_aggregates_and_remaps() {
        let mut idx = reference_index();
        // dois triângulos como duas comunidades (via moves explícitos)
        for i in [1usize, 2] {
            let d = idx.compute_node_degree(i);
            idx.isolate(i, d);
            let d0 = idx.belongings[0];
            idx.move_node(i, d, d0);
        }
        for i in [4usize, 5] {
            let d = idx.compute_node_degree(i);
            idx.isolate(i, d);
            let d3 = idx.belongings[3];
            idx.move_node(i, d, d3);
        }
        idx.zoom_out();
        assert_eq!(idx.c, 2, "2 comunidades pós-agregação");
        assert_eq!(idx.collect(), vec![0, 0, 0, 1, 1, 1], "mapping original");
        // grafo induzido: 1 aresta entre as 2 comunidades (a ponte c—d)
        assert_eq!(idx.e, 2, "2 células (1 aresta × 2 direções)");
        // loops internos = 2×3 arestas internas... (6.0 por comunidade no
        // formato loops/2-per-loop do índice: 3 arestas internas × peso 1 × 2)
        assert_eq!(idx.loops[0], 6.0);
        assert_eq!(idx.loops[1], 6.0);
        // modularity da partição 2-comunidades: valor clássico p/ este grafo
        let q = idx.modularity();
        assert!(q > 0.3 && q < 0.4, "modularity da partição boa: {q}");
    }
}
