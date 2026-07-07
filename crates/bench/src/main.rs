fn main() {
    cartoengram_bench::run().unwrap_or_else(|e| {
        eprintln!("erro: {e:#}");
        std::process::exit(1);
    });
}
