# Phase plan

Six phases. Each ends with a report (see `00-AGENT-BRIEF.md`) and the next one does not start until the criteria of the previous one are met.

| Phase | Outcome | Depends on |
| --- | --- | --- |
| 0 | Repository, pinned reference, oracle and test data | — |
| 1 | Validated contracts and converter for Archify data | 0 |
| 2 | Rust core with structural parity | 1 |
| 3 | Renderer that reads the projection, with visual parity | 2 |
| 4 | Decoupling proven with a second domain | 3 |
| 5 | Collapse, filter and core in WebAssembly | 4 |

Phases 2 and 3 may partly overlap: the renderer can start against `tests/resources/contracts/projection.json` while the core matures.

---

## Phase 0. Preparation

**Goal.** Have the ground ready and a reference to measure against.

**Tasks**

1. Create the repository with the structure of `02-ARCHITECTURE.md`, continuous integration for Rust and JavaScript, and `THIRD_PARTY_NOTICES.md`.
2. Clone Archify outside the repository, at the reference commit. Record the commit in `docs/spec/07-ARCHIFY-REFERENCE.md`.
3. Build the **oracle** in `tests/acceptance/oracle/`: a Node script that loads an Archify dataset, runs the original structure block of `atlas3d.js` and writes `trunk`, `parent`, `rootOf`, `rank`, `layer`, `comp`, `reach` and the list of threads as JSON. The original block is copied with its attribution header; it is not rewritten.
4. Extend the oracle to also dump the original particle buffers (position, colour, size, opacity, and which unit and element each one belongs to), replacing three.js with a minimal vector if needed to run it without a browser.
5. Store as test data the two datasets Archify ships in `experiments/atlas-3d/` (`archify` and `langchain-core`) and the oracle output for each. The second contains a 17-module cycle, the case that puts Tarjan to the test.

**Acceptance criteria**

- Continuous integration passes on a repository with no functionality yet.
- The oracle produces output for both datasets and running it again gives the same bytes.
- For the specification's minimal example, the oracle gives trunk `core`, parents `[1, -1, 1]` and levels `[2, 0, 1]`.

---

## Phase 1. Contracts

**Goal.** Fix the three documents and have real data in the input format.

**Tasks**

1. Place the schemas in `docs/schemas/` and the examples in `tests/resources/contracts/`. Add a test that validates each example against its schema.
2. Write `tests/resources/domains/code/convert/archify.mjs`: converts an Archify dataset (the format of `overlay/atlas.mjs`) into `graph.json` and its `view.json`. Modules become containers, files units, functions elements, dependencies between files `imports` edges, findings signals.
3. Generate `tests/resources/domains/code/archify/<dataset>/` with the two converted datasets.
4. Review the contracts with a critical eye. If something in the real data does not fit, propose the change before touching the schema.

**Acceptance criteria**

- The examples and the two fixtures validate against the schemas.
- The conversion loses nothing: the number of modules, files, functions, dependencies and findings of each dataset matches the number of nodes, edges and signals of the converted graph.

---

## Phase 2. Core

**Goal.** The core produces correct projections, checked against Archify.

**Tasks**

1. Model types, and reading and writing with `serde`.
2. Validation with error codes.
3. `dependency-layers` strategy per `04-CORE.md`, with `petgraph`.
4. Branches, threads, totals, signals and output order.
5. Command line `validate` and `project`.
6. Priority-queue version of branch growth and equivalence test against the direct one.

**Acceptance criteria**

- `tests/resources/contracts/graph.json` with `tests/resources/contracts/view.json` produces exactly `tests/resources/contracts/projection.json`.
- **Structural parity.** For the two Archify fixtures, `trunk`, `treeParent`, `root`, `rank`, `layer`, `inCycle` and the threads match the oracle output, container by container.
- The property tests of `04-CORE.md` pass.
- The output is byte-identical across runs and when the input is shuffled.
- `cargo clippy` with no warnings, no `unsafe`, no `panic` reachable from the public interface.

If at some point exact parity forces reproducing an accidental tie-break of the original (one that depends on insertion order), reproduce it for parity and record it. Do not give up parity without asking.

---

## Phase 3. Renderer

**Goal.** The renderer draws the projection with the same look as Archify, without computing structure.

**Tasks**

1. Package in `renderer/` with current three.js as a dependency.
2. `layout`, `buildParticles` and `buildThreads` as pure functions, from the original's layout and particle block.
3. Scene, shaders, camera, selection, labels, growth animation.
4. `blossom` theme with Archify's values, and configuration with its constants.
5. Generic side panel and the public interface of `05-RENDERER.md`.
6. Demo page that loads any `projection.json`.

**Acceptance criteria**

- **Visual parity.** For the two fixtures, the `buildParticles` buffers match the oracle's: same number of particles per type and same positions within a tolerance of 1e-5.
- The renderer contains no computation of cycles, layers, trunk or parent assignment.
- The demo opens the two fixtures and the minimal example without console errors.
- Rotating, zooming, and selecting a unit, container and signal work. With reduced motion there is no animation.
- A screenshot of the `archify` fixture next to one of the original view, with the same camera, is delivered in the report for human review.

---

## Phase 4. Decoupling proven

**Goal.** Show that neither the core nor the renderer depends on the code domain. This is the milestone that unlocks the engine layer.

**Tasks**

1. `containment` strategy in the core.
2. `tests/resources/domains/filesystem/convert/filesystem.mjs`: walks a folder and produces `graph.json` with folders as containers and files as units (size in bytes), no elements and no edges, with its `view.json`. It must allow including or omitting hidden files.
3. `tests/resources/domains/filesystem/` with a fixed multi-level tree included in the repository.
4. A theme other than `blossom` for that fixture, to check that the look changes without touching code.
5. Clean up any leftover domain vocabulary.

**Acceptance criteria**

- The folder fixture is projected and drawn: the trunk is the root folder, height is depth and each file is a flower.
- A third, synthetic case with nested containers and edges is projected with `dependency-layers` and with `containment`, and both outputs validate.
- An automated search in `crates/` and `renderer/src/` finds none of the words `module`, `file`, `function`, `import`, `finding`, `loc` or `complexity` as identifiers or interface text. The test is part of continuous integration. Justified exceptions (for example, `import` as a language keyword) are listed explicitly.
- The two Archify fixtures still meet the parity of phases 2 and 3.

**Status (2026-12-22).** Met. Task 2 is a real domain, not a converter: `crates/domains/filesystem` (`egraph scan
--domain filesystem`, `egraph.scan` in Python). The fixture is drawn by `tests/acceptance/filesystem.spec.mjs` under the
`moss` theme; the synthetic case is `tests/resources/nested`, held by `kernel::strategy::tests` and drawn under both
strategies; the scan is `tests/vocabulary` (vitest, part of `make check`), its exceptions listed in the scanner;
`make parity` unchanged.

---

## Phase 5. Collapse, filter and WebAssembly

**Goal.** Keep the renderer usable with large graphs.

**Tasks**

1. Cut in the core: depth, budgets and explicit lists of open and closed containers.
2. `wasm`: the core compiled to WebAssembly with a `project` function.
3. Renderer `collapse/` module: drawing of folded containers, open and close, animated transition.
4. Filters by label and by severity.
5. Limit and priority of HTML labels.
6. Generator of large synthetic graphs for measurement, in `tests/resources/synth/`.

**Acceptance criteria**

- The projection produced by the WebAssembly package is identical to the command line's for the same data.
- With a synthetic graph of the target size (see `09-OPEN-DECISIONS.md`), the renderer opens with the default cut and keeps a smooth frame rate; the report includes the measurements and the machine.
- Opening and closing a container updates the drawing without reloading the page, and the displayed `totals` do not change on folding.
- With no limits in the view, the results of phases 2 to 4 do not change.

---

## Afterwards

With phase 5 closed, core and renderer are decoupled and tested. The next work is the engine layer, described in `08-FUTURE-ENGINES.md`. It is not part of this assignment.
