//! O corpus versionado (`corpus/`) é bem formado e cumpre os mínimos da
//! spec #1. Não executa o indexador: a execução e a catraca ficam em
//! `make corpus`.

use std::path::Path;

use cartoengram_bench::qualify::model::Corpus;

#[test]
fn versioned_corpus_is_valid() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let corpus = Corpus::load(&root).expect("carregando corpus/");
    corpus.validate().expect("corpus/ válido");
}
