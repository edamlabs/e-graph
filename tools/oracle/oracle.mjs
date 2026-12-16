// The oracle: Archify's own structure, layout and particle code, run unmodified on a fixed dataset.
// The vendored file is sliced between two of its own lines and executed inside a wrapper; no line is rewritten.
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';
import { THREE } from './three.mjs';

const VENDOR = fileURLToPath(new URL('./vendor/atlas3d.js', import.meta.url));
const FROM = '// ---------------------------------------------------------------- structure';
const TO = 'const geom = new THREE.BufferGeometry();';
const EXPORTS = 'M, F, E, FN, FD, trunk, parent, rootOf, rank, layer, comp, compSize, reach, order, pairCount, insideDeps, pos, col, size, alpha, delay, aFile, aMod, aFn';
const KINDS = Object.freeze(['element', 'haze', 'bark', 'branch', 'ground']);

const slice = (text) => {
  const lines = text.split('\n');
  const from = lines.findIndex((line) => line.trim() === FROM);
  const to = lines.findIndex((line) => line.trim() === TO);
  if (from < 0 || to <= from) throw new Error('oracle: vendored atlas3d.js lost its structure or particle markers');
  return lines.slice(from, to).join('\n');
};

const program = new vm.Script(
  `(function (A, THREE) {\nconst M = A.modules, F = A.files, E = A.edges, FN = A.functions, FD = A.findings;\n${slice(readFileSync(VENDOR, 'utf8'))}\nreturn { ${EXPORTS} };\n})`,
  { filename: 'atlas3d.js' },
);

/** The Atlas payload a `data-*.js` file assigns to `window.ATLAS_DATASETS`, with its key. */
export const load = (path) => {
  const sandbox = { window: {} };
  vm.runInNewContext(readFileSync(path, 'utf8'), sandbox, { filename: path });
  const [[key, atlas]] = Object.entries(sandbox.window.ATLAS_DATASETS);
  return { key, atlas };
};

const kindOf = (trunk, file, mod, fn) =>
  fn >= 0 ? 'element' : file >= 0 ? 'haze' : mod === -1 ? 'ground' : mod === trunk ? 'bark' : 'branch';

/** Archify's own variables after its structure, layout and particle code ran on one Atlas payload. */
export const run = (atlas) => program.runInNewContext({})(atlas, THREE);

/** The structure the core must reproduce, as a plain JSON-ready object. */
export const structure = (key, s) => {
  const threads = [...s.pairCount]
    .map(([k, weight]) => [...k.split('>').map(Number), weight])
    .filter(([a, b]) => s.parent[a] !== b)
    .map(([from, to, weight]) => ({ from, to, weight }));
  return {
    dataset: key,
    counts: { modules: s.M.length, files: s.F.length, edges: s.E.length, functions: s.FN.length, findings: s.FD.length },
    modules: s.M.map(({ id, label, path }) => ({ id, label, path })),
    trunk: s.trunk,
    parent: s.parent,
    rootOf: s.rootOf,
    rank: s.rank,
    layer: s.layer,
    comp: s.comp,
    inCycle: s.comp.map((c) => s.compSize[c] > 1),
    reach: s.reach,
    order: s.order,
    insideDeps: s.insideDeps,
    threads,
  };
};

/** Archify's particle buffers, each particle tagged with the kind of thing it draws. */
export const particles = (s) => {
  const kind = s.aFn.map((fn, i) => kindOf(s.trunk, s.aFile[i], s.aMod[i], fn));
  return { kind, position: s.pos, color: s.col, size: s.size, alpha: s.alpha, delay: s.delay, unit: s.aFile, container: s.aMod, element: s.aFn };
};

/** Particle count per kind and a SHA-256 of the canonical buffers: the committed witness of the particle dump. */
export const digest = (dump) => ({
  count: dump.kind.length,
  kinds: Object.fromEntries(KINDS.map((k) => [k, dump.kind.filter((x) => x === k).length])),
  sha256: createHash('sha256').update(JSON.stringify(dump)).digest('hex'),
});

/** Canonical bytes of an oracle document: two-space JSON, trailing newline. */
export const bytes = (doc) => `${JSON.stringify(doc, null, 2)}\n`;
