mod text;
mod util;

use crate::text::shout;
use crate::util::trim_all;

pub fn clean(input: &str) -> String {
    let t = trim_all(input);
    shout(&t)
}
