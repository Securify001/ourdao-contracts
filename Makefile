WASM_TARGET := wasm32v1-none
WASM := target/$(WASM_TARGET)/release/ourdao_dao.wasm

.PHONY: all build test fmt clippy check coverage audit ci clean optimize size costs abi bindings

all: fmt clippy test build

build:
	cargo build --locked --target $(WASM_TARGET) --release

# Small, deterministic release wasm ready for deployment.
optimize: build
	stellar contract build --optimize

test:
	cargo test --locked

# The optimized wasm that gets deployed; `stellar contract build` optimizes by default.
OPTIMIZED := target/optimized/ourdao_dao.wasm

$(OPTIMIZED): build
	stellar contract build --locked --package ourdao-dao --out-dir target/optimized

# Release wasm size, raw and optimized (#357).
size: build $(OPTIMIZED)
	@wc -c $(WASM) $(OPTIMIZED)

# Per-entrypoint resource costs of the optimized wasm (#358).
costs: $(OPTIMIZED)
	OURDAO_WASM=$(CURDIR)/$(OPTIMIZED) cargo test --locked --lib costs -- --ignored --nocapture --test-threads=1

# Regenerates the committed ABI (contract/) and TS bindings (bindings/ts/).
abi:
	./scripts/generate-abi.sh

bindings:
	./scripts/generate-bindings.sh

fmt:
	cargo fmt --all -- --check

clippy:
	cargo clippy --all-targets --locked -- -D warnings

check:
	cargo check --locked --all-targets

coverage:
	cargo llvm-cov --locked --all-targets --html --fail-under-lines 95

# Reproduces the local build-and-test CI gates (the reproducible build uses Docker).
# Use this before pushing to confirm CI will pass.
ci: check fmt clippy test coverage build

# Requires `cargo install cargo-audit cargo-deny --locked` once.
# Mirrors CI's `supply-chain` job.
audit:
	cargo audit
	cargo deny check advisories licenses bans sources

clean:
	cargo clean
