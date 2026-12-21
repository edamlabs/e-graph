// Folding and unfolding: the cut a click asks for, and the loop that asks the core for the projection it gives.
// The renderer never computes structure: it only edits the cut (ids to open, ids to close) and draws what comes back.

import { nextView } from './strategy.js';

export const EMPTY_CUT = Object.freeze({ expanded: Object.freeze([]), collapsed: Object.freeze([]) });

const without = (list, id) => list.filter((x) => x !== id);
const adding = (list, id) => [...without(list, id), id].sort();

/** 'open' for a container with folded content, 'close' for one whose children are drawn, null when there is nothing to fold. */
export const foldable = (projection, index) => {
  const c = projection.containers[index];
  if (c.collapsed) return 'open';
  return projection.containers.some((o) => o.containmentParent === index) ? 'close' : null;
};

/** The cut after a click on container `index`: opening lists it in `expanded`, closing in `collapsed`; never both. */
export const toggle = (cut, projection, index) => {
  const way = foldable(projection, index);
  if (!way) return cut;
  const { id } = projection.containers[index];
  return way === 'open'
    ? { expanded: adding(cut.expanded, id), collapsed: without(cut.collapsed, id) }
    : { expanded: without(cut.expanded, id), collapsed: adding(cut.collapsed, id) };
};

/**
 * Wire a renderer to a core over one graph and view: each 'expand' event re-projects with the new cut and redraws,
 * keeping the camera and re-selecting the container that was toggled; each 'strategy' event does the same with the
 * view rebuilt for the chosen strategy (`nextView`, always from the original `view`), keeping the cut. `projection`,
 * when given, is what the renderer already draws for `cut`, so the first draw is not repeated.
 * Returns `{ cut(), projection(), view(), dispose() }`.
 */
export const explore = ({ renderer, core, graph, view, cut = EMPTY_CUT, projection: drawn, onProject }) => {
  let current = cut;
  let active = view;
  let projection = drawn ?? core.project(graph, active, current);
  if (!drawn) renderer.setProjection(projection);
  onProject?.(projection, current);
  const redraw = (id) => {
    projection = core.project(graph, active, current);
    renderer.setProjection(projection);
    const again = id === undefined ? -1 : projection.containers.findIndex((c) => c.id === id);
    if (again >= 0) renderer.select({ type: 'container', index: again });
    onProject?.(projection, current);
  };
  const offExpand = renderer.on('expand', ({ index }) => {
    const next = toggle(current, projection, index);
    if (next === current) return;
    current = next;
    redraw(projection.containers[index].id);
  });
  const offStrategy = renderer.on('strategy', ({ type }) => {
    active = nextView(view, graph, type);
    redraw();
  });
  return { cut: () => current, projection: () => projection, view: () => active, dispose: () => (offExpand(), offStrategy()) };
};
