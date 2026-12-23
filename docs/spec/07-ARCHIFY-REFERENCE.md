# Archify reference

## Repository and version

- Repository: `https://github.com/tt-a1i/archify`
- Commit reviewed when writing this specification: `694919b8b402137380e97b4f65f0f9ae244cf622` (16 December 2026), version 3.3.5 of the `archify` package.

Always work on that commit. The line numbers in this document refer to it and are indicative: confirm each block by reading the file.

Parity is measured against that one pinned commit of Archify; never another.

- `overlay/client/atlas3d.js` sha256: `3abca42bde93e917c4751ad8d98418d52ad577b79ede0c353ac125855f44bc23`

```sh
git clone https://github.com/tt-a1i/archify ../archify
git -C ../archify checkout 694919b8b402137380e97b4f65f0f9ae244cf622
```

The clone is a reading reference only: the oracle runs from its vendored copy, `tests/acceptance/oracle/vendor/atlas3d.js`,
whose bytes a test pins to the hash above.

## Files that matter

| Path | What it contains | Use |
| --- | --- | --- |
| `archify/modules/code-analysis/overlay/client/atlas3d.js` | The full Atlas 3D view, 728 lines | Main source |
| `archify/modules/code-analysis/overlay/client/atlas3d.css` | View styles, 156 lines | Source of the interface look |
| `archify/modules/code-analysis/overlay/atlas.mjs` | `buildAtlas`: builds the data the view reads | To understand the data format |
| `archify/modules/code-analysis/evaluate/rules/coupling/scc.mjs` | Iterative Tarjan, 61 lines | Reading only |
| `experiments/atlas-3d/` | Standalone proof of concept with two datasets | Test data and model description |
| `experiments/atlas-3d/README.md` | Table of what each part of the tree represents | Required reading |

## Map of `atlas3d.js`

| Lines | Block | Destination in the new project |
| --- | --- | --- |
| 1–20 | Comment explaining the model | Documentation |
| 32–83 | three.js loading and HTML setup | Rebuilt |
| 89–166 | Structure: aggregation, reach, Tarjan, layers, trunk, growth, levels | Core (reimplemented in Rust). Also the oracle |
| 168–203 | Layout: heights, radii, angular split, roots on the ground | `renderer/src/layout/` |
| 205–282 | Particles: flowers, trunk, bark, crowns, branches, ground | `renderer/src/particles/` |
| 283–325 | Geometry, renderer, camera and shader material | `renderer/src/render/` |
| 326–371 | Threads, selection lines, ring, box and axes | `renderer/src/render/` |
| 374–432 | Camera and labels | `renderer/src/interaction/` |
| 433–470 | Selection and marks | `renderer/src/interaction/` |
| 499–628 | Side panel, specific to code findings | Rebuilt in a generic version |
| 629–686 | Pointer events and draw loop | `renderer/src/interaction/` |
| 687–726 | Saving and restoring the selection | Not brought over |

## Archify data format

What `atlas3d.js` reads (and what `tests/resources/domains/code/convert/archify.mjs` converts):

```
modules   [{ id, label, path, rootGroup, fanIn, fanOut }]
files     [[path, module index, lines]]
edges     [[source file, target file]]
functions [[file, name, line, complexity, nesting, length, finding or -1, range, fingerprint, stable name]]
findings  [{ id, code, severity, kind, ... }]
coverage  { records, resolved, external, unknown, outside, parseErrors, excluded }
```

The datasets in `experiments/atlas-3d/data-*.js` assign that object to `window.ATLAS_DATASETS[...]`; to use them from Node the object has to be extracted.

| Dataset | Content |
| --- | --- |
| `archify` | 20 modules, 138 files, 2,841 functions, 318 findings |
| `langchain-core` | 21 modules, 185 files, 2,305 functions, 125 findings; includes a 17-module cycle |

These figures are the ones the experiment's README declares. Check them when converting.

## The oracle

`tests/acceptance/oracle/oracle.mjs` slices the vendored file from its `structure` marker to the line that builds the
`BufferGeometry`, wraps the slice in a function, and runs it in a `node:vm` context against a minimal three.js r128
shim (`three.mjs`). No line of Archify is rewritten.

Per dataset under `tests/resources/domains/code/archify/<name>/`:

| File | Content |
| --- | --- |
| `dataset.js` | The Atlas payload (`buildAtlas` output), as Archify commits it |
| `oracle.json` | `trunk`, `parent`, `rootOf`, `rank`, `layer`, `comp`, `inCycle`, `reach`, `order`, `threads` (Archify order) |
| `digest.json` | Particle count per kind and the SHA-256 of the full particle dump |

`make oracle` regenerates them; `make test` fails when a committed file differs from a fresh run or when two runs differ.
The full particle buffers are not committed (tens of MB): the renderer's parity test produces them on demand from
the oracle, and `digest.json` pins them.

| Dataset | Origin | Modules | Files | Functions | Findings | Note |
| --- | --- | --- | --- | --- | --- | --- |
| `minimal` | hand-written twin of `tests/resources/contracts` | 3 | 3 | 2 | 1 | trunk `core`, parents `[1,-1,1]`, layers `[2,0,1]` |
| `archify` | Archify `experiments/atlas-3d` | 20 | 138 | 2,841 | 318 | trunk `renderers/shared` |
| `langchain-core` | Archify `experiments/atlas-3d` | 21 | 185 | 2,305 | 125 | 17-module cycle |
| `e-law` | `build-data.mjs` on edamlabs/e-law | 7 | 155 | 1,281 | 13 | Rust |
| `aivo` | `build-data.mjs` on findr/aivo-agents | 12 | 332 | 1,593 | 28 | 7-module cycle |
| `django` | `code-analysis prepare` + `build-data.mjs` on django/django `7045038` (BSD-3) | 21 | 921 | 9,376 | 307 | trunk `conf`; largest module 55,244 lines |

The real repositories behind these fixtures are listed with their pinned commit in `tests/resources/domains/code/repos.json`.
`make repos` checks each one out, reruns Archify at its pin where the fixture can be regenerated (`regenerate: true`),
checks every committed file still comes out byte for byte, and times each stage. The report goes to
`.ergon/reports/repos/<stamp>/`. The integration tier draws every repository of the list (`repos.spec.mjs`).

## Known parity traps

The structure block breaks some ties by insertion order and by names the contracts do not carry yet. They are
decided in phase 1 against the oracle's numbers:

1. Branch growth on a full tie keeps the first candidate seen: modules by index, then each module's targets in the
   order their pair first appears in `edges` (Map insertion order), not by target index.
2. The alphabetical tie-break compares `M[m].label`, Archify's shortest unambiguous label, not the module path.
3. Modules are indexed by `path` then `id`; the projection orders containers by its own `path`, built from names.
   Nested paths (`explainer/vendor`, label `vendor`) make the two orders diverge if `name` is the label.
4. The trunk's `fanIn` tie-break reads `M[i].fanIn` from the analyzer's module graph, not a count over the edges.
5. JavaScript `<` compares UTF-16 code units; Rust `str` compares UTF-8 bytes. Equal on the BMP.

## Licences

This is not legal advice. The project owner must confirm it before publishing anything.

- The Archify repository is currently distributed under **Apache-2.0** (`LICENSE`, with a `NOTICE` file). Code contributed before its licence change remains available under MIT (`LICENSE-MIT`).
- The module `archify/modules/code-analysis/` declares an **MIT** licence in its own `LICENSE` and in its `package.json`. `atlas3d.js` and `atlas3d.css` live there.
- `experiments/atlas-3d/` has no licence of its own, so the repository's applies.
- three.js is MIT.

What to do:

1. For the renderer code, start from the files of the `code-analysis` module (MIT), not from the copy in `experiments/`.
2. Copy that module's `LICENSE` and `NOTICE` into `THIRD_PARTY_NOTICES.md` and cite the repository and the commit.
3. In each renderer file derived from `atlas3d.js` or `atlas3d.css`, put a header saying so, with the original copyright notice.
4. The datasets from `experiments/` are used only as test data. Keep the Apache-2.0 notice and the repository's `NOTICE` next to them, and state that `langchain-core` comes from the analysis of a third-party project.
5. The oracle contains unmodified original code: it carries the same header and lives in `tests/acceptance/oracle/`, outside what is distributed as product.
6. The Rust core is a new implementation from the description of the algorithm. Its documentation mentions that the method comes from Archify's Atlas 3D view.
