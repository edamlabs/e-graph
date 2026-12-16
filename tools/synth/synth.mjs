// Seeded, deterministic generator of nested graph.json + view.json at any size: the input of `make bench` and of
// the cut's scale tests. Same params, same bytes. Domain-free: containers, units, elements, edges, signals.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const DEFAULTS = Object.freeze({
  seed: 1,
  containers: 100,
  units: 1000,
  elements: 0,
  edges: 2000,
  signals: 10,
  levels: 5,
  roots: 8,
  back: 0.01,
});

export const VIEW = Object.freeze({
  schema: 'view/0.1',
  roles: { Package: 'container', Module: 'container', File: 'unit', Function: 'element', Class: 'element', Method: 'element' },
  strategy: { type: 'dependency-layers', relations: ['imports'] },
  metrics: { unitSize: 'size', elementSize: 'size', elementOrder: 'order' },
  theme: { name: 'blossom' },
});

const SEVERITIES = Object.freeze(['info', 'warning', 'error']);
const KINDS = Object.freeze(['complexity', 'size', 'coupling', 'naming']);
const ELEMENTS = Object.freeze(['Function', 'Function', 'Function', 'Method', 'Method', 'Class']);

// Words a code base would use, drawn by their own generator so naming never moves the structure of a seed.
const WORDS = Object.freeze([
  'api', 'auth', 'cache', 'cli', 'config', 'core', 'db', 'engine', 'events', 'http', 'io', 'jobs', 'log', 'mail',
  'metrics', 'models', 'net', 'parse', 'ports', 'query', 'queue', 'render', 'rpc', 'schema', 'search', 'store',
  'stream', 'sync', 'tasks', 'text', 'time', 'utils', 'view', 'web', 'worker', 'graph', 'index', 'policy', 'audit',
]);
const VERBS = Object.freeze(['build', 'load', 'parse', 'read', 'write', 'resolve', 'emit', 'merge', 'split', 'check', 'run', 'open']);
const EXT = Object.freeze(['ts', 'ts', 'py', 'rs', 'go']);

/** mulberry32: 32-bit state, uniform in [0, 1). */
export const rng = (seed) => {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
};

const pad = (i) => String(i).padStart(6, '0');

/** Parent of container `i`: none for the first `roots`, else a random earlier container above the deepest level. */
const containers = ({ containers: n, roots, levels }, next, word) => {
  const depth = [];
  const open = [];
  const taken = new Map();
  /** A word unused among the siblings of `parent`, numbered once the words run out. */
  const nameUnder = (parent) => {
    const used = taken.get(parent) ?? new Set();
    taken.set(parent, used);
    const base = word(WORDS);
    const name = used.has(base) ? `${base}${used.size}` : base;
    used.add(name);
    return name;
  };
  return Array.from({ length: n }, (_, i) => {
    const parent = i < roots || open.length === 0 ? null : open[Math.floor(next() * open.length)];
    depth[i] = parent === null ? 0 : depth[parent] + 1;
    if (depth[i] < levels - 1) open.push(i);
    return {
      id: `c${pad(i)}`,
      label: depth[i] < levels - 1 ? 'Package' : 'Module',
      name: nameUnder(parent),
      parent: parent === null ? null : `c${pad(parent)}`,
    };
  });
};

const pick = (count, next) => Math.floor(next() * count);

/** The graph for `params`: containers nested up to `levels`, units spread over them, elements over units. */
export const graph = (params) => {
  const p = { ...DEFAULTS, ...params };
  const next = rng(p.seed);
  const naming = rng(p.seed ^ 0x9e3779b9);
  const word = (bank) => bank[Math.floor(naming() * bank.length)];
  const boxes = containers(p, next, word);
  const paths = [];
  boxes.forEach((b, i) => (paths[i] = b.parent === null ? b.name : `${paths[Number(b.parent.slice(1))]}/${b.name}`));
  const units = Array.from({ length: p.units }, (_, i) => {
    const owner = pick(boxes.length, next);
    return {
      owner,
      node: {
        id: `u${pad(i)}`,
        label: 'File',
        name: `${paths[owner]}/${word(VERBS)}_${word(WORDS)}${i}.${word(EXT)}`,
        parent: boxes[owner].id,
        metrics: { size: 1 + pick(500, next) },
      },
    };
  });
  const elements = Array.from({ length: p.elements }, (_, i) => ({
    id: `e${pad(i)}`,
    label: word(ELEMENTS),
    name: `${word(VERBS)}_${word(WORDS)}`,
    parent: units[pick(units.length, next)].node.id,
    metrics: { size: 1 + pick(30, next), order: i },
  }));
  const edges = Array.from({ length: units.length > 1 ? p.edges : 0 }, () => {
    const [a, b] = [pick(units.length, next), pick(units.length, next)];
    const [from, to] = units[a].owner >= units[b].owner ? [a, b] : [b, a];
    const flip = next() < p.back;
    return {
      from: units[flip ? to : from].node.id,
      to: units[flip ? from : to].node.id,
      label: 'imports',
      weight: 1 + pick(3, next),
    };
  });
  const targets = [...units.map((u) => u.node.id), ...elements.map((e) => e.id)];
  const signals = Array.from({ length: targets.length > 0 ? p.signals : 0 }, (_, i) => ({
    id: `s${pad(i)}`,
    kind: `synth/${KINDS[i % KINDS.length]}`,
    severity: SEVERITIES[pick(SEVERITIES.length, next)],
    message: `${KINDS[i % KINDS.length]} · ${word(WORDS)}`,
    nodes: [targets[pick(targets.length, next)]],
  }));
  return {
    schema: 'graph/0.1',
    domain: 'synth',
    title: `synth seed ${p.seed}`,
    nodes: [...boxes, ...units.map((u) => u.node), ...elements],
    edges,
    signals,
  };
};

/** `{ graph, view }` documents for `params`. */
export const generate = (params = {}) => ({ graph: graph(params), view: VIEW });

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [out, ...flags] = process.argv.slice(2);
  const params = Object.fromEntries(
    flags.map((flag) => {
      const [key, value] = flag.replace(/^--/, '').split('=');
      return [key, Number(value)];
    }),
  );
  const unknown = Object.keys(params).filter((key) => !(key in DEFAULTS));
  if (out === undefined || unknown.length > 0) {
    process.stderr.write(`usage: synth.mjs <outdir> [--${Object.keys(DEFAULTS).join('=N] [--')}=N]\n`);
    process.exit(1);
  }
  mkdirSync(out, { recursive: true });
  Object.entries(generate(params)).forEach(([name, doc]) =>
    writeFileSync(join(out, `${name}.json`), `${JSON.stringify(doc)}\n`),
  );
}
