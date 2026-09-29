pub struct Counter {
    value: u32,
}

impl Counter {
    pub fn new() -> Self {
        Counter { value: 0 }
    }

    pub fn bump(&mut self) -> u32 {
        self.value = step(self.value);
        self.current()
    }

    fn current(&self) -> u32 {
        self.value
    }
}

fn step(v: u32) -> u32 {
    v + 1
}

pub fn count_twice() -> u32 {
    let mut c = Counter::new();
    c.bump();
    c.bump()
}
