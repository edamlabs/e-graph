# Renderer (JavaScript)

## Responsibility

Draw a projection as a 3D particle tree and let the user explore it. The renderer computes no structure: everything it needs to know about who hangs from whom and at what height comes in the projection.

## Starting point

The reference file is Archify's `archify/modules/code-analysis/overlay/client/atlas3d.js` (see `07-ARCHIFY-REFERENCE.md`). It has three blocks:

| Block | What it does | Destination |
| --- | --- | --- |
| Structure | Aggregates dependencies, Tarjan, layers, trunk, branches, levels | Removed from the renderer: the core does it now |
| Layout and particles | Places nodes, generates flowers, trunk, branches and ground | Kept and generalised |
| Scene and interaction | Shaders, camera, selection, labels, panel | Kept and generalised |

## What is kept

This is what gives the look. Reproduce it faithfully.

**Drawing**

- A single particle cloud (`THREE.Points`) with per-particle attributes: position, colour, size, opacity, appearance delay and selection mark.
- Material with custom shaders, additive blending, no depth write. The vertex shader scales the point with distance and makes it appear according to its delay; the fragment shader draws a soft disc with a brighter centre.
- Bottom-to-top growth animation on open, of about 2.6 seconds.
- Dimming of everything not selected and highlighting of the selection via the per-particle mark.
- Threads as very faint Bézier curves in a single `LineSegments`. Selection threads more visible on top.
- Ring over the selected element.

**Layout** (computed in the renderer, from the projection)

- Vertical trunk of fixed height; each height level adds a fixed distance.
- Crown radius as a function of level: narrow at the bottom, wide in the middle, narrow at the top.
- Each container splits the angle it gets among its children in proportion to the weight of their subtrees, alternating large and small.
- Roots that are not the trunk are placed on the ground, around it.
- Trunk units stacked along the trunk, the largest at the base. Units of the other containers spread on a sphere around their node.
- Each unit is a flower: its elements as bright points with Gaussian scatter and a haze proportional to its size.
- Branches as particle streams along a cubic Bézier curve, thicker the greater the weight.
- Trunk bark and ground dust as decorative particles, carrying no data.
- Pseudo-random generator seeded by index, so the same datum always gives the same drawing.

**Interaction**

- Orbit camera with drag, wheel zoom, double-click reset and slow rotation when idle.
- Unit selection by on-screen proximity. HTML labels over containers, projected to screen.
- Redraw only when something changes. Respect `prefers-reduced-motion`.
- Consistency check: what is drawn matches the projection's totals.

## What is generalised

| In Archify | In the new renderer |
| --- | --- |
| module, file, function | container, unit, element |
| finding | signal |
| lines of code | `units[].size` |
| complexity | `elements[].size` |
| fixed colours | theme |
| one haze mote every 4 lines | `theme.hazePerSize`, with that value as default |
| English and Chinese text inside the code | strings in a separate dictionary; Spanish and English |
| side panel with finding texts and a button to copy a prompt | generic panel: name, label, path, metrics, signals and links to `source` |
| three.js r128 embedded as text | current three.js as a regular dependency |
| DOM identifiers prefixed `bauify-` | the project's own prefix |

The size and brightness formulas are kept, but read from the projection. The fixed numbers (heights, radii, decorative particle counts) move to a configuration object with Archify's values as defaults.

## What is not brought over

- The 2D view (`atlas.js`), the classic analysis panel and everything related to architecture diagrams.
- Saving and restoring the selection through function fingerprints.
- The change-review (pull request) mode and the comparison between runs.

## Theme

A theme defines the look without touching the code:

```json
{
  "name": "blossom",
  "background": "#0c0a0e",
  "palette": {
    "bark": "#f2e2e6", "branch": "#e9cdd6", "haze": "#f1c9d4", "ground": "#b9a3ad",
    "element": "#f7e6ea", "thread": "#c9b8ff", "selection": "#ffd1dc"
  },
  "severities": { "info": "#ff8fb1", "warning": "#ff3b6b", "error": "#ff1f4b" },
  "labels": { "Module": { "color": null } },
  "hazePerSize": 0.25
}
```

The colours are Archify's: `palette` and `severities` come from `atlas3d.js`, and the background is the canvas clear colour. The rest of the interface look (labels, panels, typography) is in `atlas3d.css`. `labels` lets a label have its own colour; if null, the palette's is used. The theme arrives in `projection.theme`; if it carries only `name`, the renderer uses its built-in theme of that name.

## Interface

ES module package `@edamlabs/egraph-renderer`. Indicative names:

```js
import { createRenderer } from '@edamlabs/egraph-renderer';

const renderer = createRenderer(hostElement, projection, { theme, locale, config, door, under }); // door, under: 12-INTRINSICS.md; a door's annotators run from the panel, 13-CONTENT.md (The viewer)

renderer.setProjection(next);                 // replaces the data
renderer.select({ type: 'container', index }); // also 'unit', 'element', 'signal'
renderer.clearSelection();
renderer.setFilter({ labels, severities, query, annotation: { namespace, key, value } }); // a trait: namespace = intrinsics.name
renderer.on('select', handler);
renderer.on('expand', handler);               // phase 5
renderer.resetCamera();
renderer.dispose();
```

Internal structure in three pure functions, testable without a browser, plus the part that touches WebGL:

1. `layout(projection, config)` returns container positions and unit centres.
2. `buildParticles(projection, layout, theme, config)` returns the cloud's buffers (`Float32Array`).
3. `buildThreads(projection, layout)` returns the thread vertices.
4. `render/` and `interaction/` create the scene and handle events.

## Collapse and filter (phase 5)

A separate module, `collapse/`, that does not exist in Archify.

- A container with `collapsed: true` is drawn as a single flower sized by its `totals`, with an indicator that it can be opened.
- On open or close, the renderer requests a new projection from the core with the updated cut and animates the transition.
- The core is used in the browser as WebAssembly, through a single function: `project(graph, view, cut)`.
- Budget: if the projection exceeds what the renderer can draw smoothly, it requests a tighter cut. Provisional values in `09-OPEN-DECISIONS.md`.
- Filters by label and by severity: they dim or hide particles without recomputing the structure.
- HTML labels have a visible maximum; the trunk, the selection and what is closest to the camera take priority.

## Tests

Built and tested with vite and vitest.

- **Buffers.** `layout` and `buildParticles` are pure functions: tested in Node without WebGL.
- **Parity.** For the Archify data, the number of particles of each type and their positions must match those of the original file (same seed, same formulas), within a tolerance of 1e-5. If a generalisation prevents it, document the difference and ask for confirmation.
- **Consistency.** Units and elements drawn equal those of the projection; branches plus threads plus inside equal the total of `links`.
- **Browser smoke test.** The demo page loads each fixture without console errors. For screenshots, stop the draw loop and render a single frame.
