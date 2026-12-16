// Derived from Archify atlas3d.js (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b
// What a selection lights: containers and units to keep bright, link lines to draw, and the element to ring.

/**
 * `sel` is `{ type: 'container' | 'unit' | 'element' | 'signal', index }`; any other value selects nothing.
 * Returns `{ containers: Set, units: Set, lines: [{from, to}], ring }` (`ring` is an element index or -1).
 */
export const selectionOf = (projection, layoutResult, sel) => {
  const { nodes, unitCenter } = layoutResult;
  const out = { containers: new Set(), units: new Set(), lines: [], ring: -1 };
  const linkLines = (links) => links.map((l) => ({ from: unitCenter[l.from], to: unitCenter[l.to] }));
  const surface = (c) => {
    const seen = new Set();
    return projection.links.flatMap((l) => {
      const from = projection.units[l.from].container;
      const key = `${from}>${l.to}`;
      if (projection.units[l.to].container !== c || from === c || seen.has(key)) return [];
      seen.add(key);
      return [{ from: nodes[from], to: unitCenter[l.to] }];
    });
  };
  const signalOf = (s) => {
    s.containers.forEach((c) => out.containers.add(c));
    s.units.forEach((u) => out.units.add(u));
    s.elements.forEach((e) => out.units.add(projection.elements[e].unit));
    const links = s.links.map((i) => projection.links[i]);
    links.forEach((l) => [l.from, l.to].forEach((u) => out.units.add(u)));
    out.lines.push(...linkLines(links));
    out.ring = s.elements.length === 1 ? s.elements[0] : -1;
  };
  const handlers = {
    container: (i) => {
      out.containers.add(i);
      out.lines.push(...surface(i));
    },
    unit: (i) => out.units.add(i),
    element: (i) => {
      out.units.add(projection.elements[i].unit);
      out.ring = i;
    },
    signal: (i) => signalOf(projection.signals[i]),
  };
  handlers[sel?.type]?.(sel.index);
  out.lines = out.lines.filter((l) => l.from && l.to);
  return out;
};
