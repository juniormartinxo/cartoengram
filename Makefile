.PHONY: install fmt lint test equivalence equivalence-real corpus corpus-full gate

install:
	cargo install --path crates/cli --force

fmt:
	cargo fmt --all

# formatação + clippy sem nenhum warning
lint:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings

# suíte do workspace SEM exigir o oráculo: o juiz de equivalência (ver
# equivalence.rs) pula sozinho se faltar `node`/checkout do GitNexus — é
# decisão deliberada da spec, não lacuna. Para o contrato reforçado, use `gate`.
test:
	cargo test --workspace

# juiz do porte do Leiden: falha em vez de pular quando o oráculo falta
equivalence:
	CARTOENGRAM_REQUIRE_EQUIVALENCE=1 \
	  cargo test -p cartoengram-insight --test equivalence

# escala real (analyze do GitNexus inteiro) — custo alto, fora do `gate`
equivalence-real:
	CARTOENGRAM_REQUIRE_EQUIVALENCE=1 \
	  cargo test -p cartoengram-insight --release --test equivalence -- --ignored

# corpus de qualificação, só os casos sintéticos (autocontidos): falha se
# as divergências deles diferirem de corpus/baseline/known-failures.toml
# (ver corpus/README.md). O relatório vai para target/corpus.
corpus:
	cargo build --release -p cartoengram-cli -p cartoengram-bench
	target/release/cartoengram-bench corpus --scope synthetic \
	  --cartoengram-bin target/release/cartoengram \
	  --no-gitnexus --out-dir target/corpus --check

# corpus inteiro: também as amostras reais e a busca, que exigem os
# checkouts fixados (CARTOENGRAM_GITNEXUS_ROOT, default
# ~/apps/community/GitNexus) e indexam o GitNexus em escala real — fora
# do `gate`, como `equivalence-real`.
corpus-full:
	cargo build --release -p cartoengram-cli -p cartoengram-bench
	target/release/cartoengram-bench corpus --scope all \
	  --cartoengram-bin target/release/cartoengram \
	  --no-gitnexus --out-dir target/corpus --check

# comando de fim de ciclo
gate: lint test equivalence corpus
