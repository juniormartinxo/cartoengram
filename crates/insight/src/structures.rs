//! Estruturas-base do porte do Leiden (SP6 Task 1) — fiéis bit a bit às
//! fontes JS: mulberry32 (community-processor.ts `createSeededRng`),
//! `createRandomIndex` (pandemonium) e SparseMap/SparseQueueSet (mnemonist).
//! Valores de referência dos testes extraídos do JS REAL via `node -e`
//! (nunca inventados) — qualquer divergência de porte falha aqui.

// `SparseMap::{is_empty, has, iter}` e `SparseQueueSet::{clear, len,
// is_empty, has}` não são chamados pelo nosso uso do Leiden, mas fazem parte
// da API do SparseMap/SparseQueueSet do mnemonist. Removê-los quebraria a
// correspondência 1:1 com a fonte JS que o teste de equivalência valida —
// este porte carrega o caso geral de propósito.
#![allow(dead_code)]

/// PRNG mulberry32 — porte exato do `createSeededRng` do oráculo.
/// `Math.imul` = multiplicação i32 em complemento de 2 (bits idênticos a
/// `wrapping_mul` em u32); somas passam por ToInt32 (= wrapping em 32 bits).
#[derive(Clone)]
pub struct Mulberry32 {
    state: u32,
}

pub const LEIDEN_SEED: u32 = 0xc0de;

impl Mulberry32 {
    pub fn new(seed: u32) -> Self {
        Mulberry32 { state: seed }
    }

    /// Próximo f64 em [0, 1) — sequência idêntica ao JS.
    pub fn next_f64(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x6d2b_79f5);
        let s = self.state;
        let mut t = (s ^ (s >> 15)).wrapping_mul(1 | s);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }

    /// `createRandomIndex` do pandemonium: `Math.floor(rng() * length)`.
    pub fn random_index(&mut self, length: usize) -> usize {
        (self.next_f64() * length as f64).floor() as usize
    }
}

/// SparseMap do mnemonist: mapa denso/esparso de u32 → V sem hashing.
/// `sparse` pode conter lixo — a validade vem de `dense[sparse[k]] == k`
/// com `sparse[k] < size` (mesma técnica do original).
pub struct SparseMap<V> {
    size: usize,
    dense: Vec<u32>,
    sparse: Vec<u32>,
    vals: Vec<V>,
}

impl<V: Copy + Default> SparseMap<V> {
    pub fn new(capacity: usize) -> Self {
        SparseMap {
            size: 0,
            dense: vec![0; capacity],
            sparse: vec![0; capacity],
            vals: vec![V::default(); capacity],
        }
    }

    pub fn clear(&mut self) {
        self.size = 0;
    }

    pub fn len(&self) -> usize {
        self.size
    }

    pub fn is_empty(&self) -> bool {
        self.size == 0
    }

    fn index_of(&self, member: u32) -> Option<usize> {
        let idx = self.sparse[member as usize] as usize;
        if idx < self.size && self.dense[idx] == member {
            Some(idx)
        } else {
            None
        }
    }

    pub fn has(&self, member: u32) -> bool {
        self.index_of(member).is_some()
    }

    pub fn get(&self, member: u32) -> Option<V> {
        self.index_of(member).map(|i| self.vals[i])
    }

    pub fn set(&mut self, member: u32, value: V) {
        match self.index_of(member) {
            Some(i) => self.vals[i] = value,
            None => {
                let i = self.size;
                self.dense[i] = member;
                self.sparse[member as usize] = i as u32;
                self.vals[i] = value;
                self.size += 1;
            }
        }
    }

    /// Iteração na ordem DENSA (ordem de inserção) — a mesma que o JS usa
    /// ao varrer `map.dense`/`map.vals` até `map.size`.
    pub fn iter(&self) -> impl Iterator<Item = (u32, V)> + '_ {
        (0..self.size).map(|i| (self.dense[i], self.vals[i]))
    }

    /// `(dense[i], vals[i])` — acesso posicional denso (varredura do JS).
    pub fn at(&self, i: usize) -> (u32, V) {
        (self.dense[i], self.vals[i])
    }

    /// `dense[i]` cru — inclusive além de `size` (o binary search da escolha
    /// estocástica do Leiden pode ler a posição `size`, que carrega o valor
    /// anterior/lixo exatamente como a typed array do JS).
    pub fn dense_at(&self, i: usize) -> u32 {
        self.dense[i]
    }
}

/// SparseQueueSet do mnemonist: fila circular com membership O(1).
/// A expressão de `in_bounds` porta LITERALMENTE a precedência JS
/// (`a && b || c` = `(a && b) || c`).
pub struct SparseQueueSet {
    start: usize,
    size: usize,
    capacity: usize,
    dense: Vec<u32>,
    sparse: Vec<u32>,
}

impl SparseQueueSet {
    pub fn new(capacity: usize) -> Self {
        SparseQueueSet {
            start: 0,
            size: 0,
            capacity,
            dense: vec![0; capacity],
            sparse: vec![0; capacity],
        }
    }

    pub fn clear(&mut self) {
        self.start = 0;
        self.size = 0;
    }

    pub fn len(&self) -> usize {
        self.size
    }

    pub fn is_empty(&self) -> bool {
        self.size == 0
    }

    fn in_bounds(&self, index: usize) -> bool {
        (index < self.capacity && (index >= self.start && index < self.start + self.size))
            || (index < (self.start + self.size) % self.capacity)
    }

    pub fn has(&self, member: u32) -> bool {
        if self.size == 0 {
            return false;
        }
        let index = self.sparse[member as usize] as usize;
        self.in_bounds(index) && self.dense[index] == member
    }

    pub fn enqueue(&mut self, member: u32) {
        if self.size != 0 {
            let index = self.sparse[member as usize] as usize;
            if self.in_bounds(index) && self.dense[index] == member {
                return;
            }
        }
        let index = (self.start + self.size) % self.capacity;
        self.dense[index] = member;
        self.sparse[member as usize] = index as u32;
        self.size += 1;
    }

    pub fn dequeue(&mut self) -> Option<u32> {
        if self.size == 0 {
            return None;
        }
        let index = self.start;
        self.size -= 1;
        self.start += 1;
        if self.start == self.capacity {
            self.start = 0;
        }
        let member = self.dense[index];
        // invalidação esparsa do original: capacity nunca é índice válido
        self.sparse[member as usize] = self.capacity as u32;
        Some(member)
    }
}

// As constantes são a saída literal do `node -e` sobre createSeededRng(0xc0de),
// com os 17 dígitos que o JS imprime; o assert compara com tolerância 1e-18.
// Truncar para o que o f64 "precisa" apagaria a rastreabilidade ao oráculo.
#[cfg(test)]
#[allow(clippy::excessive_precision)]
mod tests {
    use super::*;

    #[test]
    fn mulberry32_matches_js_reference() {
        // referência extraída do JS real (createSeededRng(0xc0de)) via node -e
        let expected = [
            0.27511731814593077,
            0.20468583609908819,
            0.71167251607403159,
            0.65774637018330395,
            0.051911543356254697,
        ];
        let mut rng = Mulberry32::new(LEIDEN_SEED);
        for (i, &e) in expected.iter().enumerate() {
            let got = rng.next_f64();
            assert!(
                (got - e).abs() < 1e-18,
                "valor {i}: got {got:.17}, expected {e:.17}"
            );
        }
    }

    #[test]
    fn sparse_map_semantics() {
        let mut m: SparseMap<f64> = SparseMap::new(8);
        assert!(!m.has(3));
        m.set(3, 1.5);
        m.set(5, 2.5);
        m.set(3, 9.0); // update in place
        assert_eq!(m.get(3), Some(9.0));
        assert_eq!(m.get(5), Some(2.5));
        assert_eq!(m.len(), 2);
        // ordem densa = ordem de inserção
        let items: Vec<_> = m.iter().collect();
        assert_eq!(items, vec![(3, 9.0), (5, 2.5)]);
        m.clear();
        assert!(!m.has(3) && m.is_empty());
    }

    #[test]
    fn sparse_queue_set_semantics() {
        let mut q = SparseQueueSet::new(4);
        q.enqueue(2);
        q.enqueue(0);
        q.enqueue(2); // dedup
        assert_eq!(q.len(), 2);
        assert!(q.has(2) && q.has(0) && !q.has(1));
        assert_eq!(q.dequeue(), Some(2));
        assert!(!q.has(2));
        q.enqueue(3);
        q.enqueue(1); // wrap-around da fila circular
        assert_eq!(q.dequeue(), Some(0));
        assert_eq!(q.dequeue(), Some(3));
        assert_eq!(q.dequeue(), Some(1));
        assert_eq!(q.dequeue(), None);
    }
}
