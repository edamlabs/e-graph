// A projection-shaped object built from Archify's own structure (the oracle's variables), so the renderer is proven without the core.
import { existsSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { load, particles, run } from '../../../tests/acceptance/oracle/oracle.mjs';

export const ARCHIFY = fileURLToPath(new URL('../../../tests/resources/domains/code/archify/', import.meta.url));
export const CONTRACTS = fileURLToPath(new URL('../../../tests/resources/contracts/', import.meta.url));
export const DATASETS = readdirSync(ARCHIFY, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => d.name).sort();
export const hasProjection = (name) => existsSync(join(ARCHIFY, name, 'projection.json'));

/** The projection Archify's structure implies: index order is Archify's (containers = M, units = F, elements = FN). */
export const projectionFromAtlas = (s) => {
  const size = s.M.map((_, m) => s.F.reduce((sum, f) => sum + (f[1] === m ? f[2] : 0), 0));
  const units = s.M.map((_, m) => s.F.filter((f) => f[1] === m).length);
  const elements = s.M.map((_, m) => s.FN.filter((fn) => s.F[fn[0]][1] === m).length);
  const threads = [...s.pairCount]
    .map(([k, weight]) => [...k.split('>').map(Number), weight])
    .filter(([a, b]) => s.parent[a] !== b)
    .map(([from, to, weight]) => ({ from, to, weight }));
  return {
    schema: 'projection/0.1',
    containers: s.M.map((m, i) => ({
      id: m.id, name: m.path, label: 'Module', path: m.path,
      treeParent: s.parent[i], root: s.rootOf[i], rank: s.rank[i], layer: s.layer[i], trunk: i === s.trunk,
      branchWeight: s.parent[i] === -1 ? 0 : s.pairCount.get(`${i}>${s.parent[i]}`), reach: s.reach[i],
      totals: { containers: 0, units: units[i], elements: elements[i], size: size[i], worstSeverity: null },
    })),
    units: s.F.map((f, i) => ({ id: `f${i}`, name: f[0], label: 'File', container: f[1], size: f[2], aggregated: false })),
    elements: s.FN.map((fn, i) => ({ id: `fn${i}`, name: fn[1], label: 'Function', unit: fn[0], size: fn[3], signal: fn[6] })),
    links: s.E.map(([from, to]) => ({ from, to, label: 'imports', weight: 1 })),
    threads,
    signals: s.FD.map((f, i) => ({ id: `s${i}`, kind: f.kind, severity: f.severity, message: f.title ?? '', containers: [], units: [], elements: [], links: [] })),
    stats: { hasCycles: s.compSize.some((n) => n > 1) },
    theme: { name: 'blossom' },
  };
};

/** Archify's own particles for a dataset, with the projection built from the same run. */
export const oracleOf = (name) => {
  const { atlas } = load(join(ARCHIFY, name, 'dataset.js'));
  const state = run(atlas);
  return { projection: projectionFromAtlas(state), dump: particles(state) };
};
