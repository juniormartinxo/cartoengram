//! Workaround: o crate `lbug` (versão pinada 0.18.0) linka estaticamente `liblbug.a`
//! (pré-compilada ou buildada from-source), que embute `cpp-httplib` com suporte TLS via
//! OpenSSL (usado por `extension_installer.cpp` para baixar extensões). O `build.rs` do
//! próprio `lbug` nunca emite `cargo:rustc-link-lib` para `ssl`/`crypto` (o parâmetro
//! `link_bundled_deps` está hardcoded como `false` em `link_libraries()`), então o link
//! falha com `undefined symbol: SSL_CTX_new` etc. a menos que o crate consumidor linke o
//! OpenSSL do sistema explicitamente.
//!
//! NOTA: emitir esses `cargo:rustc-link-lib` aqui NÃO é suficiente sozinho — nos testes
//! feitos neste spike, o Cargo aplicou os flags ao compile da própria lib
//! `cartoengram-store`, mas não propagou de forma confiável ao link final do binário de
//! teste (`crates/store/tests/spike.rs`) que depende dela. O fix que efetivamente
//! funciona está em `/.cargo/config.toml` (rustflags `-l ssl -l crypto` no nível do
//! workspace). Este build.rs é mantido como documentação/defesa extra (útil se
//! `cartoengram-store` for consumida como rlib fora deste workspace, onde o
//! `.cargo/config.toml` local não se aplica). Ver task-1-report.md para o transcript.
fn main() {
    println!("cargo:rustc-link-lib=dylib=ssl");
    println!("cargo:rustc-link-lib=dylib=crypto");
}
