use hashbrown::HashTable;
use std::hash::{BuildHasher, RandomState};
use std::mem::size_of;

/// Id de string interned — índice denso u32.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct StrId(pub(crate) u32);

/// Interner: um único buffer `String` + spans; cada string única custa
/// seus bytes UTF-8 + 8 bytes de span + ~5 bytes de hash table.
pub struct Interner {
    buf: String,
    spans: Vec<(u32, u32)>,
    table: HashTable<StrId>,
    hasher: RandomState,
}

impl Interner {
    pub fn new() -> Self {
        Interner {
            buf: String::new(),
            spans: Vec::new(),
            table: HashTable::new(),
            hasher: RandomState::new(),
        }
    }

    pub fn intern(&mut self, s: &str) -> StrId {
        let Self {
            buf,
            spans,
            table,
            hasher,
        } = self;
        let hash = hasher.hash_one(s);
        if let Some(&id) = table.find(hash, |&id| {
            let (a, b) = spans[id.0 as usize];
            &buf[a as usize..b as usize] == s
        }) {
            return id;
        }
        let start = buf.len() as u32;
        buf.push_str(s);
        let id = StrId(u32::try_from(spans.len()).expect("mais de 4 bilhões de strings"));
        spans.push((start, buf.len() as u32));
        table.insert_unique(hash, id, |&id| {
            let (a, b) = spans[id.0 as usize];
            hasher.hash_one(&buf[a as usize..b as usize])
        });
        id
    }

    pub fn get(&self, id: StrId) -> &str {
        let (a, b) = self.spans[id.0 as usize];
        &self.buf[a as usize..b as usize]
    }

    pub fn len(&self) -> usize {
        self.spans.len()
    }

    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    /// Estimativa de bytes residentes (buffer + spans + hash table).
    pub fn mem_bytes(&self) -> usize {
        self.buf.capacity()
            + self.spans.capacity() * size_of::<(u32, u32)>()
            + self.table.capacity() * (size_of::<StrId>() + 1)
    }
}

impl Default for Interner {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intern_dedupes() {
        let mut i = Interner::new();
        let a = i.intern("hello");
        let b = i.intern("hello");
        let c = i.intern("world");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(i.len(), 2);
    }

    #[test]
    fn get_roundtrips() {
        let mut i = Interner::new();
        let a = i.intern("çãó-unicode");
        let b = i.intern("");
        assert_eq!(i.get(a), "çãó-unicode");
        assert_eq!(i.get(b), "");
    }

    #[test]
    fn ids_are_dense_and_ordered() {
        let mut i = Interner::new();
        let a = i.intern("a");
        let b = i.intern("b");
        assert!(a < b);
        assert_eq!(i.len(), 2);
    }

    #[test]
    fn mem_bytes_grows() {
        let mut i = Interner::new();
        let before = i.mem_bytes();
        for n in 0..1000 {
            i.intern(&format!("symbol_number_{n}"));
        }
        assert!(i.mem_bytes() > before);
    }
}
