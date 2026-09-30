mod fast;
mod slow;

use fast::compute;

pub fn run(x: u32) -> u32 {
    compute(x)
}
