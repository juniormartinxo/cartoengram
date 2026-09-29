fn fast(x: u32) -> u32 {
    x
}

fn slow(x: u32) -> u32 {
    x * 2
}

pub fn pick(flag: bool, x: u32) -> u32 {
    let f: fn(u32) -> u32 = if flag { fast } else { slow };
    f(x)
}
