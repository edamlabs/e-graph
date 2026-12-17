// Derived from Archify atlas3d.js (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b
// Every fixed number of Archify's layout and particle blocks, as a default. Override any subset through createRenderer(..., { config }).

const deepFreeze = (value) => {
  if (value !== null && typeof value === 'object') Object.values(value).forEach(deepFreeze);
  return Object.freeze(value);
};

export const DEFAULT_CONFIG = deepFreeze({
  layout: {
    trunkHeight: 1.7,
    layerHeight: 0.8,
    layerLift: 0.25,
    crownRadius: [0, 1.2, 1.6, 1.55, 1.25, 0.9],
    blobBase: 0.3,
    blobPerRoot: 0.0068,
    blobKnee: 200000,
    blobTail: 0.25,
    unitKnee: 20000,
    unitTail: 0.1,
    weightBase: 400,
    radiusJitter: [0.86, 0.28],
    heightStep: [-0.13, 0.35],
    heightJitter: 0.29,
    ground: { radius: 1.4, height: 0.2, phase: 0.25, arc: 0.5 },
    trunkUnit: { floor: 0.12, margin: 0.18, spiral: 2.39996, radiusBase: 0.27, radiusTaper: 0.13, radiusShare: 0.55, spreadBase: 0.06, spreadPerRoot: 0.0015 },
    crownUnit: { spiral: 2.39996, reach: 0.62, squash: 0.8, spreadBase: 0.1, spreadPerRoot: 0.0036 },
  },
  seeds: { containerMul: 7919, containerAdd: 13, unitMul: 31, unitAdd: 7, branchMul: 104729, bark: 99, ground: 7 },
  particles: {
    element: { scatter: 0.5, plainSize: [2.6, 0.6], plainAlpha: 0.6, signalSize: [4.2, 0.95], signalCap: 11, signalAlpha: 1 },
    hazeMax: 380000,
    branchMax: 60000,
    weightKnee: 400,
    haze: { scatter: 0.85, size: [1.7, 1.7], alpha: [0.15, 0.11] },
    bark: { count: 5200, size: [1.3, 1.1], alpha: 0.3, spread: [0.7, 0.35], flareHeight: 0.25, flare: 1.4 },
    branch: { base: 160, perWeight: 30, thick: [0.01, 0.011], taper: 0.55, size: [1.2, 1.1], alpha: 0.32, start: 0.08, startDrop: 0.12, out: 0.45, ctrlA: [0.3, 0.55, 0.12], ctrlB: [0.35, 0.22] },
    ground: { count: 900, radius: 1.75, floor: -0.01, thickness: 0.02, size: 1.2, alpha: 0.12 },
    delay: { span: 0.85, pad: 0.3, top: 0.6 },
  },
  threads: { segments: 24, lift: 0.15, spread: 0.12, selectionLift: 0.05 },
  camera: { fov: 38, near: 0.05, far: 100, theta: 0.65, phi: 1.36, phiMin: 0.35, phiMax: 1.62, distFactor: 1.55, distMin: 0.28, distMax: 2.2, targetShare: 0.9, idleMs: 2500, idleSpanMs: 20000, idleSpeed: 0.0016 },
  scene: { growMs: 2600, growOvershoot: 1.18, scaleDivisor: 95, pixelRatioCap: 2, boxMargin: 0.18, threadOpacity: [0.08, 0.03], selectionOpacity: 0.55, filterDim: 0.07 },
  labels: { max: 24 },
  find: { maxResults: 40 },
  content: { maxChars: 12000 },
  pick: { radius: 22, tie: 30 },
});

const isTable = (v) => v !== null && typeof v === 'object' && !Array.isArray(v);

const merge = (base, over) =>
  Object.fromEntries(Object.entries(base).map(([k, v]) => [k, over?.[k] === undefined ? v : isTable(v) ? merge(v, over[k]) : over[k]]));

/** Defaults with the caller's overrides laid on top, key by key. */
export const resolveConfig = (over) => merge(DEFAULT_CONFIG, over ?? {});
