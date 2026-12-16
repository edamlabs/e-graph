##### CONFIG #####
ARGS = $(wordlist 2,$(words $(MAKECMDGOALS)),$(MAKECMDGOALS))

RESET := \033[0m
BOLD  := \033[1m
GREEN := \033[0;32m
CYAN  := \033[0;36m
GRAY  := \033[0;90m

SHELL := bash
.DEFAULT_GOAL := help
MAKEFLAGS += --no-print-directory

##### TARGETS #####
.PHONY: help install wasm fmt lint test oracle convert project bench deny law check build run clean

help:
	@printf "$(BOLD)$(CYAN)e-graph$(RESET) $(GRAY)· cargo · clippy · cargo-deny · e-law · node · vitest · prek$(RESET)\n\n"
	@awk 'BEGIN{FS=":.*##"} /^[a-z][a-zA-Z0-9_-]*:.*##/{printf "  $(GREEN)%-10s$(RESET) $(GRAY)%s$(RESET)\n",$$1,$$2}' $(MAKEFILE_LIST)

install: ## toolchain, cargo-deny, wasm-bindgen-cli, node packages and the git hooks
	@rustup show active-toolchain >/dev/null
	@command -v cargo-deny >/dev/null || cargo install --locked cargo-deny
	@command -v wasm-bindgen >/dev/null || cargo install --locked wasm-bindgen-cli --version 0.2.130
	@npm ci
	@prek install

fmt: ## format every Rust file
	@cargo fmt --all

lint: ## rustfmt check and clippy with the house lints
	@cargo fmt --all -- --check
	@cargo clippy --workspace --all-targets --all-features --locked -- -D warnings

test: wasm ## every test: Rust workspace, then the oracle and the renderer (vitest)
	@cargo test --workspace --all-targets --all-features --locked --no-fail-fast $(ARGS)
	@npx vitest run

oracle: ## regenerate the oracle documents under tests/resources/archify
	@node tools/oracle/all.mjs

convert: ## regenerate graph.json and view.json of every Archify dataset
	@node tools/convert/archify.mjs

project: ## regenerate projection.json of every Archify dataset with the release CLI
	@cargo build -q --release --locked -p egraph-cli
	@for d in tests/resources/archify/*/; do ./target/release/egraph project --graph $$d/graph.json --view $$d/view.json --out $$d/projection.json; done

bench: ## time `egraph project` in release on a synthetic 10k containers / 200k units graph (measure only)
	@node tools/synth/synth.mjs target/bench --seed=1 --containers=10000 --units=200000 --elements=200000 --edges=400000 --signals=100
	@cargo build -q --release --locked -p egraph-cli
	@TIMEFORMAT='egraph project, 10k containers / 200k units: %Rs'; time ./target/release/egraph project --graph target/bench/graph.json --view target/bench/view.json --out target/bench/projection.json

deny: ## advisories, licenses, bans, sources
	@cargo deny check

law: ## e-law on the crates (rust/eager)
	@law check

check: lint test deny law ## the full gate, as CI runs it

wasm: ## the core as WebAssembly into renderer/src/core/pkg (wasm-bindgen-cli 0.2.130)
	@cargo build -q --release --locked -p egraph-wasm --target wasm32-unknown-unknown
	@wasm-bindgen --target web --out-dir renderer/src/core/pkg --out-name egraph_wasm target/wasm32-unknown-unknown/release/egraph_wasm.wasm
	@if command -v wasm-opt >/dev/null; then wasm-opt -Oz -o renderer/src/core/pkg/egraph_wasm_bg.wasm renderer/src/core/pkg/egraph_wasm_bg.wasm; fi

build: ## release build
	@cargo build --release --locked

run: ## run the binary: make run -- <args>
	@cargo run --release -p egraph-cli -- $(ARGS)

clean: ## remove build artifacts
	@cargo clean

%:
	@:
