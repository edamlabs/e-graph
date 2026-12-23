// Derived from Archify atlas3d.js (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b
// Archify's consistency check: what is drawn is what the projection says there is.

const distinct = (ids) => new Set(Array.from(ids).filter((i) => i >= 0)).size;

/** Counts drawn against counts declared; `ok` only when elements, units and the link split all agree. */
export const consistency = (projection, built) => {
  const declared = projection.stats;
  const linkWeight = projection.links.reduce((s, l) => s + l.weight, 0);
  const parts = [declared?.insideLinks, declared?.branchLinks, declared?.threadLinks, declared?.otherLinks];
  const split = parts.every(Number.isFinite) ? parts.reduce((a, b) => a + b) : linkWeight;
  const result = {
    elements: [distinct(built.element), projection.elements.length],
    units: [distinct(built.unit), projection.units.length],
    links: [split, linkWeight],
  };
  return { ...result, ok: Object.values(result).every(([drawn, declaredCount]) => drawn === declaredCount) };
};
