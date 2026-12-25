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
.PHONY: help install affected wasm synth fmt lint test integration viewer fetch parity repos boundaries duplicates acceptance cascade oracle convert project bench-project bench-data bench bench-test deny law check build run clean sdk bindings drivers-up drivers-down drivers-test sparql-up sparql-down sparql-test ontology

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
	@cargo clippy -p ontology -p cli -p python --all-targets --no-default-features --locked -- -D warnings
	@! cargo tree -p cli -p python --no-default-features -e normal --locked | grep -E 'rustdl|horned' || { echo 'a build without `reason` still pulls the reasoner'; exit 1; }

test: wasm ## every test: Rust workspace, then the oracle and the renderer (vitest)
	@cargo test --workspace --all-targets --all-features --locked --no-fail-fast $(ARGS)
	@cargo test -p ontology -p cli --all-targets --no-default-features --locked --no-fail-fast $(ARGS)
	@npx vitest run -c renderer/vitest.config.mjs

affected: ## the tests a change reaches: touched crates and their dependents, their integration modules, vitest if JS moved (BASE=origin/main, DRY=1)
	@python3 -I tests/affected.py

oracle: ## regenerate the oracle documents under tests/resources/domains/code/archify
	@node tests/acceptance/oracle/all.mjs

convert: ## regenerate graph.json and view.json of every Archify dataset
	@node tests/resources/domains/code/convert/archify.mjs

project: ## regenerate projection.json of every Archify dataset with the release CLI
	@cargo build -q --release --locked -p cli
	@for d in tests/resources/domains/code/archify/*/; do ./target/release/egraph project --graph $$d/graph.json --view $$d/view.json --out $$d/projection.json; done

bench-project: ## time `egraph project` in release on a synthetic 10k containers / 200k units graph: core apart from I/O
	@node tests/resources/synth/synth.mjs target/bench --seed=1 --containers=10000 --units=200000 --elements=200000 --edges=400000 --signals=100
	@cargo build -q --release --locked -p cli
	@echo "egraph project, 10k containers / 200k units: read + parse + core (target < 1 s) + write"
	@TIMEFORMAT='total, I/O included: %Rs'; time ./target/release/egraph project --graph target/bench/graph.json --view target/bench/view.json --out target/bench/projection.json --timing

BENCH_DATA ?= .ergon/scratch/query/datasets
BENCH_PY := tests/bench/.venv/bin/python
BENCH_REPOS ?= django:py

bench-data: ## download the Graphalytics datasets into BENCH_DATA (git-ignored, checksums verified); convert the scanned repositories of BENCH_REPOS (name:language, after make fetch) to the same layout; SET=retrieval fetches and converts the retrieval datasets instead (LDBC SNB and FinBench, Pokec, ogbg-code2, Graph4Code, Software Heritage), ARGS=<names> narrows it
ifeq ($(SET),retrieval)
	@cd tests/bench && uv sync -q
	@PYTHONPATH=tests/bench/src $(BENCH_PY) -m ebench.fetch $(BENCH_DATA) --kind retrieval $(ARGS) >/dev/null
	@PYTHONPATH=tests/bench/src $(BENCH_PY) -m ebench.retrieval $(BENCH_DATA)
else
	@cd tests/bench && uv sync -q
	@cargo build -q --release --locked -p cli
	@PYTHONPATH=tests/bench/src $(BENCH_PY) -m ebench.fetch $(BENCH_DATA) >/dev/null
	@for r in $(BENCH_REPOS); do n=$${r%%:*}; l=$${r##*:}; if [ -d tests/resources/domains/code/repos/$$n ]; then \
		./target/release/egraph scan tests/resources/domains/code/repos/$$n --language $$l --out $(BENCH_DATA)/_scans/$$n && \
		PYTHONPATH=tests/bench/src $(BENCH_PY) -m ebench.convert $(BENCH_DATA)/_scans/$$n/graph.json $(BENCH_DATA)/$$n-imports; \
		else echo "bench-data: tests/resources/domains/code/repos/$$n is absent, run make fetch first"; fi; done
endif

bench: ## arms interleaved over datasets and algorithms, outputs validated, report in .ergon/reports/bench: make bench ARMS=egraph,rustworkx DATASETS=wiki-Talk ALGORITHMS=scc,bfs [THREADS=4] [ROUNDS=n]
	@cd tests/bench && uv sync -q
	@cargo build -q --release --locked -p arms
	@PYTHONPATH=tests/bench/src $(BENCH_PY) -m ebench.harness --arms "$(ARMS)" --datasets "$(or $(DATASETS),example-directed)" --algorithms "$(ALGORITHMS)" --threads $(or $(THREADS),4) --data $(BENCH_DATA) $(if $(ROUNDS),--rounds $(ROUNDS))

bench-test: ## the bench harness: ruff, ty, then its unit and integration tests (builds the release arms)
	@cargo build -q --release --locked -p arms
	@cd tests/bench && uv run ruff check src tests && uv run ty check src tests && uv run pytest tests/unit tests/integration $(ARGS)

bindings: export UV_NO_CACHE := 1
bindings: ## the Python binding (`egraph`): built in debug by maturin, then ruff, ty and its conformance tests against the oracle
	@cd crates/bindings/python && uv sync -q --no-install-project && uv run maturin develop -q --uv && uv run ruff check tests && uv run ruff format --check tests && uv run ty check tests && uv run pytest tests/integration $(ARGS)

sdk: ## the Python SDK: ruff, ty, then its unit and integration tests (builds the release CLI)
	@cd sdk/python && uv run ruff check src tests && uv run ty check src tests && uv run pytest tests/unit tests/integration $(ARGS)

drivers-up: ## Neo4j (+GDS) and Memgraph (+MAGE) as containers on 45790-45792, started by id (needs docker; downloads the GDS jar once)
	@bash tests/integration/drivers/up.sh

drivers-down: ## stop and remove the containers `drivers-up` started, by the ids it kept
	@bash tests/integration/drivers/down.sh

drivers-test: ## every live test of the Cypher drivers and of their arms against the servers (make drivers-up first); one thread, the servers hold one graph
	@cargo test -q --locked -p integration -- --ignored --test-threads=1 $(or $(ARGS),drivers::cypher::)
	@cargo test -q --locked -p arms --test engines --test ingest --test typed -- --ignored --test-threads=1 $(ARGS)

sparql-up: ## pull the QLever and Jena Fuseki images the SPARQL driver starts by digest (the driver itself starts and removes its containers)
	@docker pull adfreiburg/qlever@sha256:0feb9ac22d7b8651e98ef3323fcae7db64a35fd13669124352d4374a8d944991
	@docker pull secoresearch/fuseki@sha256:bf22125520cd0141555413cbf8bfc9273967235ee78c74e811621b996058b8a1

sparql-down: ## remove, by the container id recorded at start, every container the SPARQL driver left behind
	@for f in target/sparql/records/*.cid target/tmp/sparql/records/*.cid; do [ -f "$$f" ] || continue; docker rm -f "$$(cat $$f)" >/dev/null 2>&1 || true; done

sparql-test: ## every live test of the SPARQL driver and of its arms against Fuseki and QLever in Docker (ignored by default; one at a time, then cleaned up)
	@status=0; cargo test -q --locked -p integration -- --ignored --test-threads=1 $(or $(ARGS),drivers::sparql::) || status=$$?; \
		cargo test -q --locked -p arms --test sparql -- --ignored --test-threads=1 $(ARGS) || status=$$?; \
		$(MAKE) sparql-down; exit $$status

ontology: ## a tree of ontologies (owl, rdf, ttl, jsonld…) as graph.json and view.json: make ontology IN=dir OUT=dir [READING=layers]
	@cargo run -q --release --locked -p cli -- scan $(IN) --domain ontology --reading $(or $(READING),containment) --out $(OUT)

deny: ## advisories, licenses, bans, sources
	@cargo deny check

law: ## e-law on the crates (rust/eager)
	@law check

check: lint test deny law ## the full gate, as CI runs it

synth: ## a deep synthetic code base for the demo and the integration tests (renderer/demo/data/synth, git-ignored)
	@node tests/resources/synth/synth.mjs renderer/demo/data/synth --containers=3000 --units=60000 --elements=120000 --edges=120000 --signals=200 --levels=7 --roots=5 --back=0.0005

fetch: ## download the pinned repositories of the registry into tests/resources/domains/code/repos (git-ignored)
	@node tests/resources/domains/code/fetch.mjs $(ARGS)

parity: ## each language adapter against its downloaded repository and Archify's graph of it (make fetch first)
	@cargo test -q --release --locked -p integration -- --ignored $(or $(ARGS),code::repos::)

repos: ## regression over the real repositories of tests/resources/domains/code/repos.json: reanalyse, compare, time (report in .ergon/reports/repos)
	@cargo build -q --release --locked -p cli
	@node tests/acceptance/repos/regress.mjs $(ARGS)

boundaries: ## the boundary rule against Archify's on every repository with a config in tests/acceptance/repos/boundaries (make fetch first)
	@cargo build -q --release --locked -p cli
	@node tests/acceptance/repos/boundaries.mjs $(ARGS)

duplicates: ## the duplicate rule against Archify's over jscpd 5.4.3 on every repository with a config in tests/acceptance/repos/duplicates (JSCPD names jscpd 5.4.3; make fetch first)
	@cargo build -q --release --locked -p cli
	@node tests/acceptance/repos/duplicates.mjs $(ARGS)

acceptance: fetch ## end to end on every registry repository: adapters at parity (signals included), Archify rerun beside our scan (≥10× faster), the viewer drawing our documents, the annotator door (probes, jobs, overhead), the lazy door (traits at once, layers on demand)
	@$(MAKE) --no-print-directory parity
	@$(MAKE) --no-print-directory repos
	@$(MAKE) --no-print-directory boundaries
	@$(MAKE) --no-print-directory duplicates
	@$(MAKE) --no-print-directory integration ARGS="engine.spec.mjs annotators.spec.mjs lazy.spec.mjs"
	@cargo test -q --release --locked -p integration code::annotators:: -- --ignored --nocapture --test-threads=1
	@$(MAKE) --no-print-directory cascade

cascade: ## the async work on django: inline = async bytes under every tuning, cancel leaves no process, over the limit is refused, cost per tuning (report in .ergon/reports/cascade)
	@node tests/resources/domains/code/fetch.mjs django
	@cargo test -q --release --locked -p integration cli::work::django::django_ -- --ignored --nocapture --test-threads=1 $(ARGS)

integration: ## the integration crate: every cross-crate, process and disk test (live ones stay ignored; ARGS filters by module)
	@cargo test --locked -p integration -- $(ARGS)

viewer: wasm synth fetch ## the renderer driven by Playwright: every case, judged by indicator (report in .ergon/reports/acceptance)
	@cargo build -q --release --locked -p cli
	@npx playwright test -c tests/acceptance/playwright.config.mjs $(ARGS)

wasm: ## the core as WebAssembly into renderer/src/core/pkg (wasm-bindgen-cli 0.2.130)
	@cargo build -q --profile wasm --locked -p wasm --target wasm32-unknown-unknown
	@wasm-bindgen --target web --remove-name-section --remove-producers-section --out-dir renderer/src/core/pkg --out-name wasm target/wasm32-unknown-unknown/wasm/wasm.wasm
	@if command -v wasm-opt >/dev/null; then wasm-opt -Oz -o renderer/src/core/pkg/wasm_bg.wasm renderer/src/core/pkg/wasm_bg.wasm; fi

build: ## release build
	@cargo build --release --locked

run: ## run the binary: make run -- <args>
	@cargo run --release -p cli -- $(ARGS)

clean: ## remove build artifacts
	@cargo clean

%:
	@:
