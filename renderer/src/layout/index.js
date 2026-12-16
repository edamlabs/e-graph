// Derived from Archify atlas3d.js (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b
// Layout: where each container hangs and where each unit blooms. Structure (trunk, treeParent, rank, reach) is read from the projection, never computed.
import { rand } from '../particles/rng.js';

const vec = (x, y, z) => ({ x, y, z });

/** Unit indices grouped by container, in projection order. */
const groupUnits = (projection) => {
  const unitsOf = projection.containers.map(() => []);
  projection.units.forEach((u, i) => unitsOf[u.container].push(i));
  return unitsOf;
};

/** Children lists by treeParent, in container order. */
const groupChildren = (containers) => {
  const children = containers.map(() => []);
  containers.forEach((c, i) => c.treeParent !== -1 && children[c.treeParent].push(i));
  return children;
};

/**
 * Container positions and unit centres of a projection.
 *
 * Returns plain data: `nodes[c]`, `unitCenter[u]` ({x,y,z} or null), `placements` (every unit in draw order with its
 * container, centre and spread), `layerY[rank]`, `trunk` (-1 when empty), `maxRank`, `trunkHeight`, `blob[c]`.
 */
export const layout = (projection, config) => {
  const L = config.layout;
  const { containers, units } = projection;
  const trunk = containers.findIndex((c) => c.trunk);
  if (containers.length > 0 && trunk === -1) throw new TypeError('projection has containers but none is the trunk');

  const sizeOf = containers.map((c) => c.totals.size);
  const layerY = (r) => (r === 0 ? 0 : L.trunkHeight + L.layerLift + (r - 1) * L.layerHeight);
  const crownR = (r) => L.crownRadius[Math.min(r, L.crownRadius.length - 1)];
  // Archify's square-root law holds up to the knee, above every real module it was tuned on; past it a folded
  // container holding a whole subtree grows by the logarithm, so it never swallows the layer spacing.
  const blobR = (m) =>
    L.blobBase + L.blobPerRoot * Math.sqrt(Math.min(sizeOf[m], L.blobKnee)) + (sizeOf[m] > L.blobKnee ? L.blobTail * Math.log(sizeOf[m] / L.blobKnee) : 0);
  // A unit's square root, the same up to the knee (above every real file) and logarithmic past it: an aggregated
  // unit standing for thousands keeps a readable spread.
  const rootOf = (size) => Math.sqrt(Math.min(size, L.unitKnee)) * (1 + (size > L.unitKnee ? L.unitTail * Math.log(size / L.unitKnee) : 0));
  const maxRank = containers.reduce((m, c) => Math.max(m, c.rank), 1);
  const unitsOf = groupUnits(projection);
  const children = groupChildren(containers);
  const nodes = containers.map(() => null);
  const unitCenter = units.map(() => null);
  const placements = [];

  // Subtree weights, children before parents: a pre-order walk from the roots, read backwards. Explicit stack, so depth is bounded by memory, not by the call stack.
  const weights = containers.map(() => 0);
  const walk = [];
  const pending = containers.flatMap((c, i) => (c.treeParent === -1 ? [i] : []));
  while (pending.length) {
    const m = pending.pop();
    walk.push(m);
    children[m].forEach((c) => pending.push(c));
  }
  walk.reduceRight((_, m) => {
    weights[m] = Math.sqrt(sizeOf[m] + L.weightBase) + children[m].reduce((s, c) => s + weights[c], 0);
  }, null);
  const weight = (m) => weights[m];

  // Children share the circle around their parent in proportion to their subtree. A node's placement depends only on its
  // own seed and its span, so visiting order does not matter: the work list replaces the recursion with identical output.
  const place = (root, from, to) => {
    const work = [[root, from, to]];
    while (work.length) {
      const [m, a0, a1] = work.pop();
      const kids = children[m].slice().sort((p, q) => weight(q) - weight(p) || (containers[p].name < containers[q].name ? -1 : 1));
      // Interleave large and small so neighbours differ in size.
      const seq = [];
      while (kids.length) {
        seq.push(kids.shift());
        if (kids.length) seq.push(kids.pop());
      }
      const total = seq.reduce((s, c) => s + weight(c), 0) || 1;
      let a = a0;
      seq.forEach((c, k) => {
        const span = ((a1 - a0) * weight(c)) / total;
        const mid = a + span / 2;
        const r = rand(c * config.seeds.containerMul + config.seeds.containerAdd);
        const radius = crownR(containers[c].rank) * (L.radiusJitter[0] + L.radiusJitter[1] * r());
        const y = layerY(containers[c].rank) + L.heightStep[k % 2] + (r() - 0.5) * L.heightJitter;
        nodes[c] = vec(Math.cos(mid) * radius, y, Math.sin(mid) * radius);
        work.push([c, a, a + span]);
        a += span;
      });
    }
  };

  // A container's units bloom on its node; the trunk's are stacked up the trunk, the largest at the base.
  const bloom = (unit, container, center, spread) => {
    unitCenter[unit] = center;
    placements.push({ unit, container, center, spread });
  };

  if (trunk !== -1) {
    nodes[trunk] = vec(0, L.trunkHeight, 0);
    place(trunk, 0, Math.PI * 2);
    // Foundations other than the trunk (and anything growing from them) sit on the ground around it.
    const grounded = containers
      .map((_, i) => i)
      .filter((i) => !nodes[i] && containers[i].treeParent === -1)
      .sort((a, b) => containers[b].reach - containers[a].reach || sizeOf[b] - sizeOf[a]);
    grounded.forEach((g, k) => {
      const a = Math.PI * L.ground.phase + (k / Math.max(1, grounded.length)) * Math.PI * 2;
      nodes[g] = vec(Math.cos(a) * L.ground.radius, L.ground.height, Math.sin(a) * L.ground.radius);
      place(g, a - L.ground.arc, a + L.ground.arc);
    });

    const T = L.trunkUnit;
    const trunkRadius = (y) => T.radiusBase - T.radiusTaper * (y / L.trunkHeight);
    const stacked = unitsOf[trunk].slice().sort((a, b) => units[b].size - units[a].size || (units[a].name < units[b].name ? -1 : 1));
    stacked.forEach((u, k) => {
      const y = T.floor + ((k + 0.5) / stacked.length) * (L.trunkHeight - T.margin);
      const a = k * T.spiral;
      const rr = trunkRadius(y) * T.radiusShare;
      bloom(u, trunk, vec(Math.cos(a) * rr, y, Math.sin(a) * rr), T.spreadBase + T.spreadPerRoot * rootOf(units[u].size));
    });
  }

  // Crowns: each container's units on a sphere around its node.
  const C = L.crownUnit;
  containers.forEach((_, m) => {
    if (m === trunk || !nodes[m]) return;
    const files = unitsOf[m].slice().sort((a, b) => units[b].size - units[a].size);
    const R = blobR(m);
    const n = files.length;
    files.forEach((u, k) => {
      const t = n === 1 ? 0 : (k + 0.5) / n;
      const phi = Math.acos(1 - 2 * t);
      const th = k * C.spiral;
      const d = n === 1 ? 0 : R * C.reach * Math.cbrt((k + 1) / n);
      const center = vec(nodes[m].x + d * Math.sin(phi) * Math.cos(th), nodes[m].y + d * Math.cos(phi) * C.squash, nodes[m].z + d * Math.sin(phi) * Math.sin(th));
      bloom(u, m, center, C.spreadBase + C.spreadPerRoot * rootOf(units[u].size));
    });
  });

  return {
    trunk,
    maxRank,
    trunkHeight: L.trunkHeight,
    layerY: Array.from({ length: maxRank + 1 }, (_, r) => layerY(r)),
    nodes,
    blob: containers.map((_, m) => blobR(m)),
    unitCenter,
    placements,
  };
};
