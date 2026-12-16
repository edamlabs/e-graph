# Archify reference

Parity is measured against one pinned commit of Archify; never another.

- Repository: <https://github.com/tt-a1i/archify>
- Commit: `694919b8b402137380e97b4f65f0f9ae244cf622` (2026-12-16, package `archify` 3.3.5)
- `overlay/client/atlas3d.js` sha256: `3abca42bde93e917c4751ad8d98418d52ad577b79ede0c353ac125855f44bc23`

```sh
git clone https://github.com/tt-a1i/archify ../archify
git -C ../archify checkout 694919b8b402137380e97b4f65f0f9ae244cf622
```

The clone is a reading reference only: the oracle runs from its vendored copy, `tools/oracle/vendor/atlas3d.js`,
whose bytes a test pins to the hash above. The file map is in `docs/spec/07-ARCHIFY-REFERENCE.md`.

## The oracle

`tools/oracle/oracle.mjs` slices the vendored file from its `structure` marker to the line that builds the
`BufferGeometry`, wraps the slice in a function, and runs it in a `node:vm` context against a minimal three.js r128
shim (`three.mjs`). No line of Archify is rewritten.

Per dataset under `tests/resources/archify/<name>/`:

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

The real repositories behind these fixtures are listed with their pinned commit in `tests/integration/repos.json`.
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
