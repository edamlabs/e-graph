# Decisions

## 2026-12-16 — Names, licence, language

- **Context.** The spec carried provisional values (`grafo`, licence open, Spanish docs, one file per decision).
- **Decision.** Project `egraph`. Crates live in `crates/core`, `crates/cli`, `crates/wasm`, with package names
  `egraph-core`, `egraph-cli` (binary `egraph`) and `egraph-wasm`. Renderer: `@edamlabs/egraph-renderer`. Licence MIT.
  Everything in English. Decisions live in this file.
- **Evidence.** A package cannot be named `core`, because it shadows Rust's built-in `core` crate. crates.io already
  has `egraph` 0.3.0 and `egraph-core` 6.0.0-rc.5 (egraph-rs), so every crate is `publish = false` until a public name
  is chosen.
- **Rejected.** `grafo-*`. Directories carrying the prefix (`crates/egraph-core`): the path already says it.

## 2026-12-16 — The oracle runs Archify's own code; particle buffers are not committed

- **Context.** Phases 2 and 3 measure parity against Archify. A port of its algorithm could not serve as the
  reference, because it might carry the same mistakes as the core under test.
- **Decision.** `tools/oracle` vendors `atlas3d.js` byte for byte, with a pinned hash. It slices the file between two
  of its own lines and runs the slice in `node:vm` against a three.js r128 shim, which was checked against the r128
  sources. Only the structure (`oracle.json`) and a particle digest (`digest.json`) are committed. The full buffers
  are regenerated on demand.
- **Evidence.** The datasets yield 6.5k to 31.8k particles, each with 12 numbers: tens of MB of JSON per commit. The
  vendored oracle is deterministic, and a test proves it: two runs give the same bytes, and a fresh run matches the
  committed files.
- **Rejected.** Rewriting the block (the spec forbids it). Committing the buffers (weight with no signal). A headless
  browser (more moving parts for the same numbers).

## 2026-12-16 — Archify converter: a container's name is the module path

- **Context.** Parity traps P2 and P3 (`docs/archify-reference.md`). Archify indexes modules by `path`, then `id`.
  The projection orders containers by `path` (ancestor names joined), then `id`.
- **Decision.** A converted module is a root container whose `name` is Archify's module path. Its short label goes
  to `props.label`, which the core ignores. Function ids are `function:<6-digit Atlas index>`, so their final `id`
  tie-break keeps Archify's order. A function belongs to exactly one signal, the one its `fn[6]` points to: Archify
  colours a function by that index alone.
- **Evidence.** The container order then equals Archify's module order on all five datasets, checked by the parity
  test in phase 2. P4 is void: Atlas `fanIn` and `fanOut` equal the distinct-neighbour counts on every dataset.
- **Rejected.** `name` = short label: `explainer/vendor` → `vendor` reorders the containers and breaks every
  index tie-break.

## 2026-12-16 — Branch-growth tie-break: the edge whose first unit link comes first

- **Context.** Parity trap P1. When two candidate branches tie on weight, target `reach`, name and container, the
  spec breaks the tie with the smaller target index. Archify keeps the target seen first in its Map insertion
  order: the order in which each module pair first appears in `edges`.
- **Decision.** Before the target index, a tie goes to the container edge whose first unit link `(from unit, to
  unit)` comes first in contract order. `buildAtlas` sorts file edges by `(from, to)` file index
  (`overlay/atlas.mjs:192-196`), and units follow file order, so this is exactly Archify's first-seen pair. It does
  not depend on input order.
- **Evidence.** `aivo`: `aivo_agents/api` ties at weight 66 and reach 11 between `logic` (index 5) and `models`
  (index 7). Archify picks `models`, the spec's rule picks `logic`. With the new tie-break, all five datasets match
  the oracle on every container. The shuffle property test (256 random graphs) still holds.
- **Rejected.** Raw input edge order: it breaks shuffle invariance. Keeping the spec's rule: it gives up parity on a
  real dataset.

## 2026-12-16 — The cut's open and closed lists act on a container's children

- **Context.** `03-CONTRACTS` rule 5 adds explicit lists to open or close containers over depth, without saying what
  "open" applies to, nor how the lists meet the budgets.
- **Decision.** `cut.expanded: [X]` shows X's children whatever the depth. `cut.collapsed: [X]` folds X's children
  into X even when depth would show them. `collapsed` wins over `expanded`. An expanded container under a closed
  ancestor stays hidden. `containerBudget` lowers depth but never overrides the lists. `maxDepth: 0` acts as 1.
  An aggregated unit is `<container id>#units`, named `<n> units`, labelled `aggregate`. An id that is not a
  container is `unknown-cut-node`.
- **Evidence.** `crates/core/tests/cut.rs` (16 tests; a proptest keeps every total under random cuts). With no
  limits and an empty cut, the committed projections are byte-identical. Toggling in the renderer is one id moved
  between the two lists (`renderer/src/collapse/`).
- **Rejected.** Lists acting on the container itself (opening X would mean showing X): a folded container is already
  visible, so "open" has to mean its contents. Budgets overriding the lists: a click would then be ignored.

## 2026-12-16 — Past Archify's range, sizes grow by the logarithm and particles have a budget

- **Context.** Archify's formulas grow with the square root of size: blob radius by container lines, unit spread
  by unit lines, branch thickness by weight. One particle per thing, haze one per 4 lines. They were tuned on real
  modules. A folded container carries a whole subtree. On a synthetic 2,000-container graph cut to depth 2: a blob of
  radius 12.3 against 0.8 between layers, and 3.2 M particles against the 500 k target (`09-OPEN-DECISIONS` row 8).
- **Decision.** Each law keeps its square root up to a knee above every real dataset, then grows by the logarithm:
  - blob radius: knee 200,000 lines. It was first 40,000, above the five datasets' largest container (20,101), but
    Django's `db` module has 55,244 lines and broke particle parity. Raised on that evidence (2026-12-16).
  - unit spread: knee 20,000 lines; the largest real unit is 7,323.
  - branch thickness: knee weight 400; the largest real weight is 186.

  Haze and branch particles each have a budget, 380,000 and 60,000. Past it, every unit or branch thins by the same
  factor, and each unit keeps at least one speck. All are config values.
- **Evidence.** The particle parity with the oracle at 1e-5 is unchanged on all five datasets. Synthetic graph:
  about 485 k particles, a readable tree, 40 FPS on an Intel integrated GPU, i9-14900K, headless Chromium.
  Screenshots are `egraph-synth-*.png` in `.ergon/scratch/grafo/shots/`.
- **Rejected.** A hard cap: every folded container would draw the same size and size would carry no information.
  Shrinking Archify's constants: it breaks parity.

## 2026-12-16 — Domains in Rust behind one generic engine; parsers native where they win

**Decision.** A domain is a crate under `crates/domains/` with one fixed taxonomy (`facts`, `adapters/`, `model`,
`rules/`, `view`, `bank`, `engine`). `crates/engine` holds the generic mechanism (walk, parallel parse, emit) behind the
trait `Domain`, statically dispatched; a domain's `engine.rs` is its implementation. Graph algorithms stay in the core:
an engine builds a model, the core computes on it. Parsers: `ruff_python_parser` (Python), `oxc` (JS/TS), `syn` (Rust);
tree-sitter for languages without a native Rust parser.

**Evidence.** Parser bench, 10 interleaved rounds: tree-sitter/native = 8.72 (Python, Django), 21.59 (JS, Archify),
1.34 (Rust, e-law), equal facts in both arms. First adapter: Django scanned in 56 ms against Archify's 15.5 s, with
modules, files, function measures and import edges all equal.

**Rejected.** The framework in Python with bindings (spec 08's presumption): the parsers are Rust, the speed bar and
wasm ask for it; bindings come later. One engine type per domain with its own mechanics: the walk and the parallel parse
would be written once per domain. tree-sitter everywhere for one adapter shape: 9× and 22× slower where a native parser
exists. `syn` is kept at 1.34× for parity — Archify uses it — not for speed.

## 2026-12-17 — Go, Java, C and C++ parse with tree-sitter; C and C++ have no Archify parity

**Decision.** tree-sitter (0.27.3 with each language's grammar) parses Go, Java, C and C++. C and C++ are measured by
integrity floors on redis and nlohmann/json, not against Archify.

**Evidence.** Bench, 10 interleaved rounds (`.ergon/reports/bench/parsers.md`), tree-sitter / rival: gosyn 3.62, Go's
own `go/parser` 5.70 (a second runtime: a helper binary, no wasm), javac 0.90 at 1.4 GB, libclang 0.37 (C) and 0.02
(C++). gosyn was built and reached exact parity on gin, about 17 ms against 40 ms, but `cargo deny` refuses it: its
`unic-*` dependencies are unmaintained (RUSTSEC-2025-0075, -0080, -0081, -0098). Archify's C/C++ extractor drives
libclang from a compilation database; a source-only scan has none, so no reference graph exists — without the build's
include paths libclang reported errors on 188/227 redis and 630/637 nlohmann/json files.

**Rejected.** gosyn with the advisories ignored: an unmaintained dependency in the parser of every Go scan. `go/parser`
and javac: a second runtime per language for 1.55× (Go) or nothing (Java). libclang: slower, and its facts depend on a
compilation database a scan does not have.

## 2026-12-17 — A view may name the prop that breaks branch-growth ties

**Decision.** `strategy.tiebreak` (optional) names a container prop whose text breaks branch-growth ties by alphabet;
without it the container's name is used, as before. The code view and the Archify converter set it to `label`.

**Evidence.** Archify compares module labels (`M[m].label`) where the core compared names (paths). hono is the first
dataset where they order differently: four containers took another parent. With the prop, structural parity with the
oracle holds on all nine datasets.

**Rejected.** Making the label the container's name: the name is the path the cut and the fold address. Hard-coding
`label` in the core: the core knows no domain's props.

## 2026-12-21 — The drivers reach Python as one PyO3 module, JSON text at the border

**Decision.** `crates/bindings/python` builds one abi3 wheel, `egraph` (PyO3 0.30, maturin, `pyo3-async-runtimes` on
tokio): both drivers, the retrieval oracle and `relabel`. Contract documents cross as JSON text, parsed off the GIL;
every store call is an awaitable, the synchronous stores on tokio's blocking pool. The SDK stays pure Python and reaches
the binding through a `drivers` extra and a `DriverPort` protocol.

**Evidence.** `.ergon/reports/bindings/bench.md`: JSON text (msgspec encode, serde_json parse) against a dict
(msgspec `to_builtins`, `pythonize`) at 1k / 10k / 100k nodes: 2.0 / 22.7 / 242 ms against 4.0 / 42.4 / 659 ms, the
dict 1.8–2.0× slower, paired. An asyncio ticker during a 200 ms blocking call: 2 ms worst gap through the blocking pool,
201 ms through a sync method. Conformance: Ladybug, Oxigraph, Neo4j and Memgraph answer as the oracle from Python.

**Rejected.** A dict at the border: twice the cost and a second encoding of the contract. Sync methods: they hold the
caller's event loop for the whole store call. One wheel per driver: two builds and two versions for what one feature
flag per driver already separates. uniffi: ctypes and an IDL layer, free-threading unverified — not benched, the gap
declared in the report. The SDK importing the binding: every SDK user would build Rust, C++ (Ladybug) and Oxigraph.

## 2026-12-22 — The ids the core mints are reserved; every strategy lists group-only containers

**Decision.** A graph whose node or signal id ends in `#units` or starts with `cycle:` is refused (`reserved-id`): those
are the shapes the core mints for an aggregated unit and a cycle signal (`kernel::synthetic`). A link between two units
of one aggregate is not emitted. In `dependency-layers`, a container that only groups others is listed in `containers`,
as `containment` already did.

**Evidence.** Before, a real `a#units` or `cycle:0` projected next to the minted one under the same id, and an edge
inside an aggregate became a self-link. A module with no own files dropped out of the deep view, its signals left to
`totals`. Archify's parity suite and the committed projections stay byte-exact after both changes (kernel 133 tests).

**Rejected.** A reserved character for every minted id: it would refuse legitimate ids (URIs, `file:x`). Minting ids
unique by construction (a counter or a hash): a real id could still take the same text. Keeping group-only containers
out of `dependency-layers`: the spec chose it in phase 2 for no reason beyond the first version of rule 4, and it hid
their signals.

## 2026-12-22 — The filesystem domain reads with measured libraries; tokens are estimated unless asked

**Decision.** A file is binary when a NUL sits in its first 8 KiB; a binary's format comes from `file-format`; a text's
lines from `memchr`, its language from `linguist`, its tokens from bytes/3 rounded up, or exactly by `o200k`
(`tiktoken-rs`) when the caller asks, the method declared on the root's props. The locator keeps SHA-256. The walk is
`ignore`'s parallel walker, 8 threads, ignore files only on request.

**Evidence.** `.ergon/reports/filesystem/bench/report.md` (linux tree, interleaved, paired): `ignore` parallel at
0.27–0.37× `walkdir`'s time; the NUL rule agrees with libmagic on 99.1% of files; `file-format` +5.8 pp over `infer`,
Magika 443× slower; `memchr` 13 GB/s against tokei's 51× slower count; the corpus averages 3.0 bytes a token, bytes/4
undercounts by a median 23%; `o200k` runs at 25 MB/s and +88 MiB. End to end on linux (97 048 files): 1.44 s estimated,
20.5 s exact. `linguist` over tokei: tokei 15 links `colored` (MPL-2.0) and `term_size` (unmaintained, RUSTSEC) even as
a library, `cargo deny` refused both; +9 crates against +67.

**Rejected.** xxh3 for the locator (0.22× the time): the content contract names SHA-256, and a second digest would
split it. An exact count by default: 14× the time for a number most maps only rank by. bytes/4, the usual rule:
measured low. tokei's language table: its licence and its advisory, above. Magika: accurate, but 443× the cost of a
signature table on the same files. `linguist`'s speed is not benched; it reads only the 8 KiB head, and the end-to-end
time above includes it.

## 2026-12-23 — The ontology domain: oxrdfio strict, rustdl opt-in, purrdf-shapes, a Term unit per class

**Decision.**
- Ontologies are a domain (`crates/domains/ontology`). The sparql driver's converter moved into it, with its tests.
- Syntax is sniffed from the bytes. RDF is read by `oxrdfio`, strictly.
- Every named class is a container holding one `Term` unit, and every relation runs between Terms. A class nests
  under its first asserted superclass.
- Deprecated classes are kept and marked.
- Imports resolve inside the tree only.
- Each class draws at most 500 individuals.
- Reasoning is opt-in (`--reason`) by `rustdl`, per file.
- The reasoner is the Cargo feature `reason` (`dep:rustdl`), on by default in `ontology`, the CLI and the wheel
  (2026-12-23; opt-in since 2026-12-25, below). Built without it, rustdl and horned-owl are neither fetched nor compiled, `with_reason` does not
  exist, and `--reason` / `reason=True` fail typed. `make lint` and `make test` hold that build.
- Published with `reason` (Damien, 2026-12-25). The CLI and the wheel link horned-owl's LGPL-3.0 crates statically,
  unmodified; the whole of e-graph is public under MIT, so a recipient can rebuild against a modified horned-owl.
  `THIRD_PARTY_NOTICES.md` names them and says how. A build with `--no-default-features` links no LGPL code.
- A property stated with several kinds keeps one, by a fixed order: object, then data, then annotation (Damien,
  2026-12-25; prov-o states two such).
- SHACL runs by `purrdf-shapes` whenever the tree holds shapes.
- `horned-owl`, `horned-catalog` and `horned-pretty-rdf` (LGPL-3.0, under rustdl), `purrdf-hash` (CC-BY-4.0) and
  `purrdf-lex` (ICU) are named `deny.toml` exceptions. Both libraries are banned outside the ontology domain.

**Evidence.**
- **Parsers** (`.ergon/reports/ontology/bench/parse.md`):
  - oxrdfio passes 547/549 W3C syntax tests and reads GO in 733 ms / 3 MB;
  - `lenient()` accepts 12 negative tests.
- **Reasoners** (`.ergon/reports/ontology/bench/reason.md`; oracle ROBOT 1.9.11, HermiT, ELK for RO and GO):
  - rustdl is exact on subclass and on unsatisfiable classes over 12 cases (pizza 2/2, koala 3/3), and classifies GO
    in 10 s;
  - the domain reproduces pizza and koala, and runs GO in 9.6 s / 856 MB.
- **SHACL:** purrdf-shapes passes 98/98 W3C Core, +50 ms [36, 66] faster than `shacl` 0.3.50, with 72 dependencies
  against 317.
- **A class as a bare container drew nothing:** the renderer draws units. A Term unit per class made GO draw
  consistent under both readings.
- **SPARQL cross-check** (rdflib over six ontologies): 47/48 set measures equal the graph.
- **Allianz catalogue (RL, `allianz.md`):** `reasonable` 0.4.4 reproduces its ABox closure in 20 s, where the
  previous run took more than 40 min.


**Open.**
- `rustdl` is unbounded in time, by choice, because a clock would make the result non-deterministic. Cardinalities
  above 1000 are refused before classification: a bound of 10^6 made it ask for 4 TB and abort.

**Rejected.**
- A lenient parse: it accepts invalid input.
- sophia: JSON-LD is 3.2× slower, and it mis-reads a Turtle escape.
- horned-owl as the parser: 3–6× slower, 545 MB on GO.
- `ontologos-el`: wrong or failing on 8 of 12 cases.
- `shacl_validation`: 64/98.
- `reasonable` for the domain: RL cannot prove a class empty.
- `whelk-el`: exact for EL, but the domain needs DL's unsatisfiable classes.
- Reasoning by default: GO's scan would go from 2 s to 10 s.
- A second package or wheel for the reasoner: one library, the feature off or on.
- Publishing without `reason` to keep LGPL code out: the reasoner is the point of the ontology domain.
- A clock-bounded classification: it would not be deterministic.
- Drawing restriction fillers that are not named classes: counted as `dropped` instead.

## 2026-12-25 — Ontology: horned-owl reads the OWL syntaxes, reasoning follows imports, a cache, features opt-in

**Decision.**
- OWL functional, Manchester, OWL/XML and OBO are read by `horned-owl` 7.1.0 (`default-features = false`, no network)
  into the same facts as RDF, under the feature `owl`.
- Reasoning moves from parse to emit: each file is classified with the closure of its `owl:imports` inside the tree,
  in parallel, whatever its syntax. The cardinality cap is checked on the axioms, not on RDF triples. An import that
  fails is named in the importer's `unreasoned` message.
- What the reasoner finds per closure is cached, keyed by the hash of the closure's file hashes and stamped by the
  domain's and the reasoner's versions: `<out>/reason.json` from the CLI, `cache=` from Python. The graph is the same
  with or without it; closures gone from the tree leave it.
- `owl` and `reason` are off by default in `ontology`, the CLI and the binding, chosen as an extra is (Damien:
  "solo si se elige, estilo uv add xxxx[yyy]"). The wheel is built with `reason` through `[tool.maturin] features`,
  since pip cannot choose a compiled feature at install.

**Evidence.**
- `.ergon/reports/ontology/bench/syntax.md`: GO obo equals GO owl on classes (51 986), superclass pairs (57 456),
  restrictions (14 040) and deprecations (13 894); ofn, omn and owx round trips of seven corpus files equal the RDF
  reading. GO obo reads in 0.5 s / 87 MB.
- Reasoning on GO: 6.8 s / 858 MB from `.owl` (9.6 s before), 3.4 s / 672 MB from `.obo`; it is ~80% of a reasoned
  scan (plain 1.4 s). The corpus: plain 4.0 s, reasoned 26 s.
- Tests: a class empty only by an imported axiom is signalled, and not without the import; a cached result is read
  back (a doctored entry shows), a changed file is classified again.

**Rejected.**
- fastobo 0.15.5 for OBO: 1.9× faster but 2.5× the memory, no restrictions without an OBO-to-OWL layer, 15 corpus
  failures against 7.
- Imports fetched over the network: imports resolve inside the tree only.
- An explicit `--cache` flag: the cache sits beside the documents it serves.
- The wheel without `reason`: Python could then never reason.
