# Open decisions

Decisions that belong to the project owner. Decided rows carry their value and date; each open row carries a provisional value so work does not stop. If an open decision blocks the current phase, ask.

| # | Decision | Value | Status | Blocks |
| --- | --- | --- | --- | --- |
| 1 | Name of the project, the crates and the renderer package | `egraph`; crates in `crates/core`, `crates/cli`, `crates/wasm` as `egraph-core`, `egraph-cli` (binary `egraph`), `egraph-wasm`; renderer `@edamlabs/egraph-renderer`. `publish = false` until a public name is chosen (crates.io `egraph` and `egraph-core` are taken) | Decided 2026-12-16 | Publishing under a public name |
| 2 | Licence of the new repository | MIT | Decided 2026-12-16 | — |
| 3 | Legal review of the reuse of Archify code and data | Follow `07-ARCHIFY-REFERENCE.md` | Provisional | Publishing |
| 4 | Language of the repository documentation | English; code and contracts in English | Decided 2026-12-16 | — |
| 5 | Where the repository is hosted and which continuous integration is used | GitHub and GitHub Actions | Decided 2026-12-16 | — |
| 6 | TypeScript or JavaScript in the renderer | JavaScript with JSDoc types, built and tested with vite and vitest | Decided 2026-12-16 | — |
| 7 | Target graph size for the core | 10,000 containers and 200,000 units in under one second | Provisional | Phase 2, the measurement only |
| 8 | Target size for the renderer and default budgets | 400 containers and 20,000 units visible at once; 500,000 particles | Provisional | Phase 5 |
| 9 | Browsers and devices the renderer must support | Current desktop browsers with WebGL 2 | Provisional | Phase 3 |
| 10 | Renderer interface languages | Spanish and English | Provisional | Phase 3 |
| 11 | What to do if exact parity with Archify clashes with determinism or generalisation | Keep parity on the Archify fixtures and document the difference | Provisional | Phases 2 and 3 |
| 12 | Whether generic graph rules (cycles as signals, highly connected nodes) enter the core now | Only cycles, and only if the view asks for them | Provisional | Nothing |
| 13 | Default theme for non-code domains | The same `blossom`; a second theme only as a test in phase 4 | Provisional | Nothing |

The values in rows 7 and 8 are unmeasured starting estimates. Phase 5 must replace them with measured figures.

Python bindings get no crate until their phase.
