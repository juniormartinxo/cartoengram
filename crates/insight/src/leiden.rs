//! Porte fiel do algoritmo Leiden vendorizado do oráculo (index.cjs +
//! UndirectedLeidenAddenda de utils.cjs) — SP6 Task 2.
//!
//! Fidelidade é contrato (validada pelo harness de equivalência contra o
//! vendored REAL via node, mesmo seed): mesma ordem de percurso (fila
//! esparsa com início aleatório), mesmo tieBreaker (EPSILON 1e-10), mesmo
//! refinement (mergeNodesSubset com escolha estocástica por incremento
//! exponencial + binary search), mesmos deltas. `maxIterations` do chamador
//! do oráculo é NO-OP no vendored (não existe no DEFAULTS nem no loop) —
//! replicamos o no-op deliberadamente (registrado no plano).

use crate::louvain_index::UndirectedLouvainIndex;
use crate::structures::{Mulberry32, SparseMap, SparseQueueSet};

const EPSILON: f64 = 1e-10;
const DEFAULT_RANDOMNESS: f64 = 0.01;

pub struct LeidenOpts {
    pub resolution: f64,
    pub seed: u32,
}

pub struct LeidenResult {
    /// nó original → comunidade (labels finais do último nível).
    pub communities: Vec<u32>,
    pub count: usize,
    pub modularity: f64,
}

fn tie_breaker(
    best_community: u32,
    current_community: u32,
    target_community: u32,
    delta: f64,
    best_delta: f64,
) -> bool {
    if (delta - best_delta).abs() < EPSILON {
        if best_community == current_community {
            false
        } else {
            target_community > best_community
        }
    } else {
        delta > best_delta
    }
}

/// Addenda do Leiden: refinement + split + re-merge (porte de utils.cjs).
struct Addenda {
    randomness: f64,
    resolution: f64,
    /// nº de comunidades não-vazias do nível (B) e cursor de contagem (C).
    b: usize,
    c: usize,
    communities_offsets: Vec<u32>,
    nodes_sorted_by_communities: Vec<u32>,
    communities_bounds: Vec<u32>,
    community_weights: Vec<f64>,
    degrees: Vec<f64>,
    non_singleton: Vec<u8>,
    external_edge_weight: Vec<f64>,
    belongings: Vec<u32>,
    neighboring_communities: SparseMap<f64>,
    cumulative_increment: Vec<f64>,
    macro_communities: Vec<Vec<u32>>,
}

impl Addenda {
    fn new(order: usize, resolution: f64) -> Self {
        Addenda {
            randomness: DEFAULT_RANDOMNESS,
            resolution,
            b: order,
            c: 0,
            communities_offsets: vec![0; order],
            nodes_sorted_by_communities: vec![0; order],
            communities_bounds: vec![0; order + 1],
            community_weights: vec![0.0; order],
            degrees: vec![0.0; order],
            non_singleton: vec![0; order],
            external_edge_weight: vec![0.0; order],
            belongings: vec![0; order],
            neighboring_communities: SparseMap::new(order),
            cumulative_increment: vec![0.0; order],
            macro_communities: Vec::new(),
        }
    }

    fn group_by_communities(&mut self, index: &UndirectedLouvainIndex) {
        let mut n: u32 = 0;
        let mut o: usize = 0;
        for i in 0..index.c {
            let c = index.counts[i];
            if c != 0 {
                self.communities_bounds[o] = n;
                o += 1;
                n += c;
                self.communities_offsets[i] = n;
            }
        }
        self.communities_bounds[o] = n;

        for i in 0..index.c {
            let b = index.belongings[i] as usize;
            self.communities_offsets[b] -= 1;
            let o = self.communities_offsets[b] as usize;
            self.nodes_sorted_by_communities[o] = i as u32;
        }

        self.b = index.c - index.u;
        self.c = index.c;
    }

    /// pandemonium `createRandom`: `a + floor(rng() * (b - a + 1))`.
    fn random_range(rng: &mut Mulberry32, a: usize, b: usize) -> usize {
        a + (rng.next_f64() * ((b - a + 1) as f64)).floor() as usize
    }

    #[allow(clippy::too_many_lines)]
    fn merge_nodes_subset(
        &mut self,
        index: &UndirectedLouvainIndex,
        rng: &mut Mulberry32,
        start: usize,
        stop: usize,
    ) -> Vec<u32> {
        let current_macro =
            index.belongings[self.nodes_sorted_by_communities[start] as usize];
        let mut total_node_weight = 0.0f64;

        for j in start..stop {
            let i = self.nodes_sorted_by_communities[j] as usize;
            self.belongings[i] = i as u32;
            self.non_singleton[i] = 0;
            self.degrees[i] = 0.0;
            total_node_weight += index.loops[i] / 2.0;
            self.community_weights[i] = index.loops[i];
            self.external_edge_weight[i] = 0.0;

            let (ei, el) = index.bounds(i);
            for e in ei..el {
                let et = index.neighborhood[e] as usize;
                let w = index.weights[e];
                self.degrees[i] += w;
                if index.belongings[et] != current_macro {
                    continue;
                }
                total_node_weight += w;
                self.external_edge_weight[i] += w;
                self.community_weights[i] += w;
            }
        }

        let micro_degrees = self.external_edge_weight.clone();
        let order = stop - start;
        let mut ri = Self::random_range(rng, start, stop - 1);

        for _s in start..stop {
            let j = start + (ri % order);
            ri += 1;
            let i = self.nodes_sorted_by_communities[j] as usize;

            if self.non_singleton[i] == 1 {
                continue;
            }
            if self.external_edge_weight[i]
                < self.community_weights[i]
                    * (total_node_weight / 2.0 - self.community_weights[i])
                    * self.resolution
            {
                continue;
            }

            self.community_weights[i] = 0.0;
            self.external_edge_weight[i] = 0.0;

            self.neighboring_communities.clear();
            self.neighboring_communities.set(i as u32, 0.0);

            let mut degree = 0.0f64;
            let (ei, el) = index.bounds(i);
            for e in ei..el {
                let et = index.neighborhood[e] as usize;
                if index.belongings[et] != current_macro {
                    continue;
                }
                let w = index.weights[e];
                degree += w;
                let target = self.belongings[et];
                let cur = self.neighboring_communities.get(target).unwrap_or(0.0);
                self.neighboring_communities.set(target, cur + w);
            }

            let mut best_community = i as u32;
            let mut max_quality_increment = 0.0f64;
            let mut total_transformed = 0.0f64;

            for ci in 0..self.neighboring_communities.len() {
                let (target_community, target_degree) =
                    self.neighboring_communities.at(ci);
                let target_weight = self.community_weights[target_community as usize];

                if self.external_edge_weight[target_community as usize]
                    >= target_weight
                        * (total_node_weight / 2.0 - target_weight)
                        * self.resolution
                {
                    let quality_increment = target_degree
                        - ((degree + index.loops[i]) * target_weight * self.resolution)
                            / total_node_weight;

                    if quality_increment > max_quality_increment {
                        best_community = target_community;
                        max_quality_increment = quality_increment;
                    }
                    if quality_increment >= 0.0 {
                        total_transformed +=
                            (quality_increment / self.randomness).exp();
                    }
                }
                self.cumulative_increment[ci] = total_transformed;
            }

            let chosen_community = if total_transformed < f64::MAX
                && total_transformed.is_finite()
            {
                let r = total_transformed * rng.next_f64();
                let mut lo: i64 = -1;
                let mut hi: i64 = self.neighboring_communities.len() as i64 + 1;
                while lo < hi - 1 {
                    let mid = (lo + hi) >> 1; // não-negativo aqui: >>> ≡ >>
                    if self.cumulative_increment[mid as usize] >= r {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                self.neighboring_communities.dense_at(hi as usize)
            } else {
                best_community
            };

            self.community_weights[chosen_community as usize] += degree + index.loops[i];

            let (ei, el) = index.bounds(i);
            for e in ei..el {
                let et = index.neighborhood[e] as usize;
                if index.belongings[et] != current_macro {
                    continue;
                }
                let target = self.belongings[et];
                if target == chosen_community {
                    self.external_edge_weight[chosen_community as usize] -=
                        micro_degrees[et];
                } else {
                    self.external_edge_weight[chosen_community as usize] +=
                        micro_degrees[et];
                }
            }

            if chosen_community != i as u32 {
                self.belongings[i] = chosen_community;
                self.non_singleton[chosen_community as usize] = 1;
                self.c -= 1;
            }
        }

        // micro-comunidades resultantes deste subset (ordem densa)
        self.neighboring_communities.clear();
        for j in start..stop {
            let i = self.nodes_sorted_by_communities[j] as usize;
            self.neighboring_communities.set(self.belongings[i], 1.0);
        }
        (0..self.neighboring_communities.len())
            .map(|k| self.neighboring_communities.dense_at(k))
            .collect()
    }

    fn refine_partition(&mut self, index: &UndirectedLouvainIndex, rng: &mut Mulberry32) {
        self.group_by_communities(index);
        let b = self.b;
        let mut macros = Vec::with_capacity(b);
        for i in 0..b {
            let start = self.communities_bounds[i] as usize;
            let stop = self.communities_bounds[i + 1] as usize;
            macros.push(self.merge_nodes_subset(index, rng, start, stop));
        }
        self.macro_communities = macros;
    }

    fn split(&mut self, index: &mut UndirectedLouvainIndex) {
        let isolates = &mut self.neighboring_communities;
        isolates.clear();

        for i in 0..index.c {
            let community = self.belongings[i];
            if i as u32 != community {
                continue;
            }
            let isolated = index.isolate(i, self.degrees[i]);
            isolates.set(community, f64::from(isolated));
        }
        for i in 0..index.c {
            let community = self.belongings[i];
            if i as u32 == community {
                continue;
            }
            let isolated = isolates.get(community).expect("líder isolado") as u32;
            index.move_node(i, self.degrees[i], isolated);
        }
        for macro_c in &mut self.macro_communities {
            for m in macro_c.iter_mut() {
                *m = isolates.get(*m).expect("membro do macro") as u32;
            }
        }
    }

    fn zoom_out(&mut self, index: &mut UndirectedLouvainIndex, rng: &mut Mulberry32) {
        self.refine_partition(index, rng);
        self.split(index);
        let new_labels = index.zoom_out();
        for macro_c in &self.macro_communities {
            let leader = new_labels[&macro_c[0]];
            for &m in &macro_c[1..] {
                let follower = new_labels[&m];
                index.expensive_move(follower as usize, leader);
            }
        }
    }

    fn only_singletons(&self, index: &UndirectedLouvainIndex) -> bool {
        (0..index.c).all(|i| index.counts[i] <= 1)
    }
}

/// Leiden completo (equivalente ao `leiden.detailed` do vendored com o
/// grafo de clustering do oráculo: undirected, sem pesos, sem self-loops).
pub fn leiden(node_count: usize, edges: &[(u32, u32)], opts: &LeidenOpts) -> LeidenResult {
    if node_count == 0 || edges.is_empty() {
        return LeidenResult {
            communities: (0..node_count as u32).collect(),
            count: node_count,
            modularity: f64::NAN,
        };
    }

    let mut rng = Mulberry32::new(opts.seed);
    let mut index = UndirectedLouvainIndex::new(node_count, edges, opts.resolution);
    let mut addenda = Addenda::new(index.c, opts.resolution);

    let mut communities: SparseMap<f64> = SparseMap::new(index.c);
    let mut queue = SparseQueueSet::new(index.c);

    loop {
        let l = index.c;
        let mut current_moves = 0usize;

        // percurso com início aleatório (randomWalk: true do oráculo)
        let mut ri = rng.random_index(l);
        for _s in 0..l {
            queue.enqueue((ri % l) as u32);
            ri += 1;
        }

        while let Some(i_u32) = queue.dequeue() {
            let i = i_u32 as usize;
            let mut degree = 0.0f64;
            communities.clear();

            let current_community = index.belongings[i];
            let (start, end) = index.bounds(i);
            for e in start..end {
                let j = index.neighborhood[e];
                let weight = index.weights[e];
                let target = index.belongings[j as usize];
                degree += weight;
                let cur = communities.get(target).unwrap_or(0.0);
                communities.set(target, cur + weight);
            }

            let mut best_delta = index.fast_delta_with_own_community(
                i,
                degree,
                communities.get(current_community).unwrap_or(0.0),
                current_community,
            );
            let mut best_community = current_community;

            for ci in 0..communities.len() {
                let (target_community, target_degree) = communities.at(ci);
                if target_community == current_community {
                    continue;
                }
                let delta = index.fast_delta(i, degree, target_degree, target_community);
                if tie_breaker(
                    best_community,
                    current_community,
                    target_community,
                    delta,
                    best_delta,
                ) {
                    best_delta = delta;
                    best_community = target_community;
                }
            }

            if best_delta < 0.0 {
                best_community = index.isolate(i, degree);
                if best_community == current_community {
                    continue;
                }
            } else if best_community == current_community {
                continue;
            } else {
                index.move_node(i, degree, best_community);
            }

            current_moves += 1;

            let (start, end) = index.bounds(i);
            for e in start..end {
                let j = index.neighborhood[e];
                if index.belongings[j as usize] != best_community {
                    queue.enqueue(j);
                }
            }
        }

        if current_moves == 0 {
            index.zoom_out();
            break;
        }
        if !addenda.only_singletons(&index) {
            addenda.zoom_out(&mut index, &mut rng);
            continue;
        }
        break;
    }

    LeidenResult {
        communities: index.collect(),
        count: index.c,
        modularity: index.modularity(),
    }
}
