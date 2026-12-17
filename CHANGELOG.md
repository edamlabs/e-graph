# Changelog

## [Unreleased]

- Core rejects edge weights outside (0, 2^53] (`invalid-weight`) and view-named size metrics outside [0, 2^53]
  (`invalid-metric`). Before, negative sizes reached the renderer as NaN particles and two 1e308 weights summed to
  infinity, written as `null` into a projection that broke its own schema. Spec 03/04 say so.
- Tests validate the core's projections against `projection.schema.json`, every fixture and a folded, aggregated cut.
- Small cuts: unused exports (THEMES, DEFAULTS) made private; short-name test reuses the oracle loader over every dataset (Django included) instead of its own payload slicing.
- Independent audit (auditor + adversary, second pass) folded in: the 2^53 bound is stated as per value — sums stay finite but may pass it (adversary showed two 2^53 sizes total 1.8e16); JS comments brought to the house forms; converter reuses the oracle's `bytes`; fidelity case uses `SYNTH`; spec 02's tree matches the repo (no filesystem yet; acceptance, repos, integration listed). Left open, recorded in TODO_engines: typed door codes shared by CLI and wasm, one owner for the dataset registry, `<id>#units` id collision.
- Real-repository registry `tests/integration/repos.json` (django, e-law, langchain-core, archify, aivo, with pinned
  commits and the analyser's pin). `make repos` (`tools/repos/regress.mjs`) reanalyses the regenerable ones with
  Archify @ 694919b, checks dataset/graph/view/projection byte for byte, and times every stage into
  `.ergon/reports/repos/`. First run: all ✓; Django analyse 14.5 s (Archify) vs convert 40 ms + parse 13 + core 8 +
  layout 0.4 + particles 31 (ours). `repos.spec.mjs` draws each registry repo and records its first draw (165–256 ms).
- Django (django/django 7045038, 921 files, 21 modules, 9,376 functions, 307 findings) as a sixth Archify fixture:
  core structure and renderer particles match Archify's own code on a real large repo. Dataset lists are read from
  the directory in the converter and the parity test (a new fixture is tested by being there).
- Blob-radius knee raised 40,000 → 200,000 lines: Django's `db` (55,244 lines) broke particle parity under the old
  knee (docs/decisions.md corrected with the evidence).
- Home Assistant core (11,313 files) could not be analysed by Archify @ 694919b: V8 heap exhaustion at the default heap,
  then "Invalid string length" (a JSON string past V8's limit) with a 32 GB heap. Not an e-graph limit.
- Renderer rests: the idle turn stops after 20 s (`camera.idleSpanMs`); with nothing moving no frame is drawn. Before, a demo tab redrew up to 500 k particles at 60 fps forever (30 % CPU + 25 % GPU process after 5 h).
- TODO_grafo: spec (pliego) moved into `docs/pliego/`; research report `.ergon/reports/plans/grafo.md` — Archify @694919b parity traps P1–P7, findr-lib graph lessons, library versions checked 2026-12-16; phase plan 0–5 written.
- Decided: crates `egraph-core|cli|wasm`, npm `@edamlabs/egraph-viewer`, MIT, decisions in `docs/decisions.md`, all docs in English; house law over the spec.
- Phase 0 (TODO_grafo): Rust workspace `crates/{core,cli}` (edition 2024, toolchain 1.100.0, house lints, cargo-deny, e-law `rust/eager`), renderer package stub, Makefile (`check` = lint·test·deny·law), prek hooks, CI on GitHub Actions; spec translated to English in `docs/spec/`; schemas and minimal example in `schemas/` and `tests/resources/contracts/`.
- Oracle (`tools/oracle`): Archify's `atlas3d.js` vendored byte-identical (sha256 pinned by test), sliced and run in `node:vm` over a three.js r128 shim verified against the r128 sources; per dataset `oracle.json` (structure) + `digest.json` (particle witness). Evidence: minimal → trunk `core`, parents `[1,-1,1]`, layers `[2,0,1]`; archify 20/138/2841/318 trunk `renderers/shared`; langchain-core 21/185/2305/125 with a 17-module cycle; deterministic across runs (vitest, 14 tests).
- Phase 1 (TODO_grafo): `tools/convert/archify.mjs` turns each Atlas payload into graph.json + view.json (`make convert`); ajv tests validate the contract examples and all five datasets, prove the conversion lossless (modules, files, functions, edges, findings) and that each function keeps exactly its own finding. Decision: container name = module path (parity P3); P4 void — Atlas fanIn equals computed fanIn on all datasets.
- Phase 2 (TODO_grafo): `egraph-core` — serde contracts (integral numbers print as integers, indices as -1), validation with 8 stable codes, catalog/lift/strategy/totals/emit pipeline, `dependency-layers` on petgraph `tarjan_scc` with condensation layers, bitset reach, trunk, branch growth and ranks; `egraph validate|project` CLI. Evidence: contract example byte-identical; structural parity (trunk, treeParent, root, rank, layer, inCycle, reach, threads, inside links) on all 5 datasets; 9 validation cases; proptest structure + shuffle invariance (`cargo test -p egraph-core`). P1 resolved with a first-unit-link tie-break that reproduces Archify's edge order deterministically (docs/decisions.md).
- Core: branch growth through a max-heap keyed by the exact tie-break, O(E log E), now the production path; the direct quadratic scan stays as reference and a proptest proves both identical on random graphs with and without cycles.
- Core: `emitCycleSignals` — one `graph/cycle` info signal per cycle group, raising its containers' worst severity; tested.
- Phase 3 MVP (TODO_grafo): `@edamlabs/egraph-renderer` — pure layout/buildParticles/buildThreads ported from atlas3d.js (MIT header per file), three 0.187 scene with Archify shaders, camera, selection, HTML labels, generic panel, blossom theme, en/es; vite demo (`npm run demo`, 127.0.0.1:45173). Evidence: particle buffers equal the oracle within 1e-5 on all 5 datasets from the core projections (57 vitest, 0 skipped); headless demo, no console errors.
- Renderer names each container by the shortest trailing run of its path no other container shares (Archify's
  `moduleLabels` rule): `aivo_agents/api` reads `api`, in labels, panel and tooltip; equal to Archify's labels on all
  four datasets (`renderer/tests/short.test.js`). Side-by-side with Archify's own viewer on aivo: same payload, same tree.
- `egraph-wasm` (wasm-bindgen 0.2.130): `project`/`validate` in the browser; `make wasm` builds into
  `renderer/src/core/pkg/`, `loadCore()` loader; output byte-equal to the committed CLI projections on all 6 fixtures
  (`renderer/tests/core.test.js`, 10 tests). 332 KB raw, 129 KB gzip.
- Core cut (`fold.rs`): maxDepth folding, containerBudget step-down, unitBudget aggregation, open/closed lists,
  `unknown-cut-node`; totals unchanged by folding (16 tests + proptest). `tools/synth` seeded nested generator;
  `make bench` 10k containers / 200k units: 3.1–3.5 s including 67 MB parse and 133 MB write (target 1 s, not met,
  unprofiled). CLI tests (6).
- Renderer: container search (short name or path, top-level first), label/severity filters dimming or hiding in the
  shader, label budget, short unit names, reduced motion, iterative layout (10k-deep chain).
- Renderer `collapse/`: fold/unfold a container from the panel; `explore()` re-projects through the wasm core and
  redraws, keeping camera and selection. Demo `?graph=` mode on a synthetic 2,000-container graph. Size laws go
  logarithmic past Archify's range and haze/branch particles have budgets (docs/decisions.md); parity unchanged;
  ~485 k particles at 40 FPS on an Intel iGPU.
- Integration tier (`make integration`, `tests/integration/`, @playwright/test 1.66.0): 28 cases over the demo,
  tagged by indicator (integrity 7, fidelity 5, interaction 14, performance 2). `tools/acceptance/` ports findr-lib's
  acceptance ideas: bars, Wilson judgement, standings, a reporter writing report.md + ledger.jsonl to
  `.ergon/reports/acceptance/`. 3 consecutive green runs; deep synth 38/30 fps on an Intel iGPU, unfold 1.0–1.3 s.
  CI runs it after merge; FPS only reported on a software rasteriser.
- Renderer: `camera()` and `data-egraph-lit` as observation points; singular plural forms (`hits_one`); wasm built
  under a `wasm` profile without strip (no wasm-bindgen warning), name sections removed (355 KB, 135 KB gzip).
- Synth: code-like names (packages, modules, files with extensions, functions, classes, methods) from a separate
  generator so the structure of a seed does not move; `make synth` builds the demo's deep code base (3,000 containers
  over 7 levels, 60,000 files, 120,000 elements).
- Core performance (118bf5a + fix): 10k containers / 200k units core 1.54–1.71 s → 0.84 s (target 1 s met; read 42,
  parse 317, write 198 ms; machine under load 13–22). Lift by sorted runs instead of a String-keyed BTreeMap, edge
  ends resolved once, foldhash index, owner-bucketed catalog sort, census without per-node Vec, heap keys read once.
  Byte-identical projections; `egraph project --timing`; streamed write.
