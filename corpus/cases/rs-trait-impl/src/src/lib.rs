pub trait Render {
    fn render(&self) -> String;
}

pub struct Page {
    title: String,
}

impl Render for Page {
    fn render(&self) -> String {
        self.title.clone()
    }
}

pub fn show(p: &Page) -> String {
    p.render()
}
