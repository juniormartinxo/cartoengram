pub struct Point {
    x: i32,
    y: i32,
}

impl Point {
    pub fn new(x: i32, y: i32) -> Point {
        Point { x, y }
    }

    pub fn sum(&self) -> i32 {
        self.x + self.y
    }

    pub fn describe(&self) -> i32 {
        self.sum()
    }
}

pub fn make() -> i32 {
    let p = Point::new(1, 2);
    p.sum()
}
