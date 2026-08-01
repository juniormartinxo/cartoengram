.PHONY: install fmt lint test

install:
	cargo install --path crates/cli --force

fmt:
	cargo fmt --all

# gate de fim de ciclo: formatação + clippy sem nenhum warning
lint:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings

test:
	cargo test --workspace
