// Derived from Archify atlas3d.js (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b
// The particle cloud as typed buffers: flowers (elements and haze), trunk bark, branch streams and ground dust.
import { rgb } from '../themes/index.js';
import { cubic } from './curve.js';
import { gauss, rand } from './rng.js';

export const KINDS = Object.freeze(['element', 'haze', 'bark', 'branch', 'ground']);

/** Name of a particle's kind: what it draws, from its three back-references. */
const kindOf = (trunk, unit, container, element) =>
  element >= 0 ? 'element' : unit >= 0 ? 'haze' : container === -1 ? 'ground' : container === trunk ? 'bark' : 'branch';

/**
 * Buffers of every particle, in Archify's draw order. `position`, `color` (3 floats each), `size`, `alpha`, `delay` are
 * Float32Array; `unit`, `container`, `element` are Int32Array back-references (-1 for decoration); `kindNames[i]` names
 * what particle i draws; `elementParticle[k]` is the particle index of element k.
 */
export const buildParticles = (projection, layoutResult, theme, config) => {
  const P = config.particles;
  const { containers, units, elements, signals } = projection;
  const { trunk, nodes, placements, trunkHeight } = layoutResult;
  const yTop = layoutResult.layerY[layoutResult.maxRank] + P.delay.top;
  const C = {
    bark: rgb(theme.palette.bark), branch: rgb(theme.palette.branch), haze: rgb(theme.palette.haze), ground: rgb(theme.palette.ground),
    plain: rgb(theme.palette.element), ...Object.fromEntries(Object.entries(theme.severities).map(([k, v]) => [k, rgb(v)])),
  };
  const elementsOf = units.map(() => []);
  elements.forEach((e, i) => elementsOf[e.unit].push(i));

  const pos = [], col = [], size = [], alpha = [], delay = [], aUnit = [], aContainer = [], aElement = [];
  const elementParticle = new Int32Array(elements.length).fill(-1);
  const push = (x, y, z, c, s, al, unit, container, element) => {
    pos.push(x, y, z);
    col.push(c[0], c[1], c[2]);
    size.push(s);
    alpha.push(al);
    delay.push(Math.min(1, Math.max(0, (y + P.delay.pad) / (yTop + P.delay.pad))) * P.delay.span);
    aUnit.push(unit);
    aContainer.push(container);
    aElement.push(element);
  };

  // Haze is one speck per few lines; past the budget every unit thins by the same factor and keeps at least one.
  const hazeWanted = units.reduce((sum, u) => sum + Math.max(1, Math.ceil(u.size * theme.hazePerSize)), 0);
  const hazeRate = theme.hazePerSize * Math.min(1, P.hazeMax / Math.max(1, hazeWanted));

  const blossom = ({ unit, container, center, spread }) => {
    const r = rand(unit * config.seeds.unitMul + config.seeds.unitAdd);
    const E = P.element, H = P.haze;
    elementsOf[unit].forEach((i) => {
      const e = elements[i];
      const severity = e.signal === -1 ? undefined : signals[e.signal]?.severity;
      const x = center.x + gauss(r) * spread * E.scatter;
      const y = center.y + gauss(r) * spread * E.scatter;
      const z = center.z + gauss(r) * spread * E.scatter;
      const known = severity !== undefined && C[severity] !== undefined;
      elementParticle[i] = aElement.length;
      push(
        x, y, z,
        known ? C[severity] : C.plain,
        known ? E.signalSize[0] + Math.min(Math.sqrt(e.size), E.signalCap) * E.signalSize[1] : E.plainSize[0] + Math.sqrt(e.size) * E.plainSize[1],
        known ? E.signalAlpha : E.plainAlpha,
        unit, container, i,
      );
    });
    // At least one speck, so an empty unit is still in the model.
    const n = Math.max(1, Math.ceil(units[unit].size * hazeRate));
    Array.from({ length: n }, () => {
      const x = center.x + gauss(r) * spread * H.scatter;
      const y = center.y + gauss(r) * spread * H.scatter;
      const z = center.z + gauss(r) * spread * H.scatter;
      push(x, y, z, C.haze, H.size[0] + r() * H.size[1], H.alpha[0] + r() * H.alpha[1], unit, container, -1);
    });
  };

  if (trunk !== -1) {
    placements.filter((p) => p.container === trunk).forEach(blossom);
    // Bark and root flare: structure only, no data of their own.
    const B = P.bark;
    const r = rand(config.seeds.bark);
    const trunkRadius = (y) => config.layout.trunkUnit.radiusBase - config.layout.trunkUnit.radiusTaper * (y / trunkHeight);
    Array.from({ length: B.count }, () => {
      const y = r() * trunkHeight;
      const a = r() * Math.PI * 2;
      const rr = trunkRadius(y) * (B.spread[0] + r() * B.spread[1]) + (y < B.flareHeight ? (B.flareHeight - y) * B.flare * r() : 0);
      push(Math.cos(a) * rr, y, Math.sin(a) * rr, C.bark, B.size[0] + r() * B.size[1], B.alpha, -1, trunk, -1);
    });
  }
  placements.filter((p) => p.container !== trunk).forEach(blossom);

  // Branches: a stream of particles from the parent to each container, thicker for more weight.
  const G = P.branch;
  // Weight drives a stream's thickness by its square root up to the knee (above every real branch), then by the
  // logarithm; and its particle count, thinned past the budget by one factor for every branch.
  const rootOf = (w) => Math.sqrt(Math.min(w, P.weightKnee)) * (1 + (w > P.weightKnee ? 0.5 * Math.log(w / P.weightKnee) : 0));
  const streams = containers.filter((c, m) => c.treeParent !== -1 && nodes[m] && nodes[c.treeParent]);
  const wanted = streams.reduce((sum, c) => sum + G.base + G.perWeight * c.branchWeight, 0);
  const thin = Math.min(1, P.branchMax / Math.max(1, wanted));
  containers.forEach((c, m) => {
    if (c.treeParent === -1 || !nodes[m] || !nodes[c.treeParent]) return;
    const to = nodes[m];
    const from = c.treeParent === trunk ? { x: to.x * G.start, y: trunkHeight - G.startDrop, z: to.z * G.start } : nodes[c.treeParent];
    const ox = (to.x - from.x) * G.out;
    const oz = (to.z - from.z) * G.out;
    const ctrl1 = { x: from.x + ox * G.ctrlA[0], y: from.y + (to.y - from.y) * G.ctrlA[1] + G.ctrlA[2], z: from.z + oz * G.ctrlA[0] };
    const ctrl2 = { x: to.x - ox * G.ctrlB[0], y: to.y - G.ctrlB[1], z: to.z - oz * G.ctrlB[0] };
    const w = c.branchWeight;
    const r = rand(m * config.seeds.branchMul);
    const thick = G.thick[0] + G.thick[1] * rootOf(w);
    Array.from({ length: thin === 1 ? G.base + G.perWeight * w : Math.max(1, Math.floor((G.base + G.perWeight * w) * thin)) }, () => {
      const t = r();
      const p = cubic(t, from, ctrl1, ctrl2, to);
      const taper = thick * (1 - G.taper * t);
      const x = p.x + gauss(r) * taper;
      const y = p.y + gauss(r) * taper;
      const z = p.z + gauss(r) * taper;
      push(x, y, z, C.branch, G.size[0] + r() * G.size[1], G.alpha, -1, m, -1);
    });
  });

  // Ground: a faint disc of dust so the grounded foundations read as standing on something.
  const D = P.ground;
  const r = rand(config.seeds.ground);
  Array.from({ length: D.count }, () => {
    const a = r() * Math.PI * 2;
    const rr = Math.sqrt(r()) * D.radius;
    push(Math.cos(a) * rr, D.floor + r() * D.thickness, Math.sin(a) * rr, C.ground, D.size, D.alpha, -1, -1, -1);
  });

  const unit = Int32Array.from(aUnit);
  const container = Int32Array.from(aContainer);
  const element = Int32Array.from(aElement);
  return {
    count: size.length,
    position: Float32Array.from(pos),
    color: Float32Array.from(col),
    size: Float32Array.from(size),
    alpha: Float32Array.from(alpha),
    delay: Float32Array.from(delay),
    unit,
    container,
    element,
    kindNames: Array.from(element, (e, i) => kindOf(trunk, unit[i], container[i], e)),
    elementParticle,
  };
};
