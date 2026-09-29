mod app;
mod inner;

pub use inner::encode;

pub fn encode_all(items: &[u8]) -> Vec<u8> {
    items.iter().map(|b| encode(*b)).collect()
}
