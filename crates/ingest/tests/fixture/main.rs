pub struct Engine {
    count: u32,
}

impl Engine {
    pub fn tick(&mut self) {
        self.count += 1;
        log(self.count);
    }
}

fn log(n: u32) {
    println!("tick {n}");
}

pub fn main() {
    let mut e = Engine { count: 0 };
    e.tick();
}
