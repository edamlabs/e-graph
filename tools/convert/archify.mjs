// Archify Atlas payload (overlay/atlas.mjs shape) → graph.json + view.json. Domain knowledge lives here, never in
// crates/ or renderer/. Modules become containers, files units, functions elements, file imports edges, findings signals.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { load } from '../oracle/oracle.mjs';

const ROOT = fileURLToPath(new URL('../../tests/resources/archify/', import.meta.url));
const DATASETS = Object.freeze(['minimal', 'archify', 'langchain-core', 'e-law', 'aivo']);

const moduleId = (m) => `module:${m.id}`;
const fileId = (path) => `file:${path}`;
const functionId = (i) => `function:${String(i).padStart(6, '0')}`;

/** Node ids a finding names, by the kind buildAtlas gave it. Functions are named through their own finding index. */
const named = (A, finding, index) => {
  const mod = (i) => moduleId(A.modules[i]);
  const file = (i) => fileId(A.files[i][0]);
  const functions = A.functions.flatMap((fn, i) => (fn[6] === index ? [functionId(i)] : []));
  const byKind = {
    function: () => functions,
    module: () => [mod(finding.module)],
    area: () => [mod(finding.module)],
    modules: () => finding.modules.map(mod),
    edges: () => (finding.module === undefined ? [] : [mod(finding.module)]),
    cycle: () => finding.files.map(file),
    file: () => (finding.files ?? [finding.file]).map(file),
    other: () => [],
  };
  return [...new Set([...(byKind[finding.kind] ?? byKind.other)(), ...(finding.kind === 'function' ? [] : functions)])];
};

/** The graph document of one Atlas payload. */
export const graph = (key, A) => ({
  schema: 'graph/0.1',
  domain: 'code',
  title: key,
  nodes: [
    ...A.modules.map((m) => ({ id: moduleId(m), label: 'Module', name: m.path, parent: null, props: { label: m.label } })),
    ...A.files.map(([path, m, loc]) => ({
      id: fileId(path),
      label: 'File',
      name: path,
      parent: moduleId(A.modules[m]),
      metrics: { loc },
      source: { uri: path },
    })),
    ...A.functions.map(([f, name, line, complexity, nesting, length], i) => ({
      id: functionId(i),
      label: 'Function',
      name,
      parent: fileId(A.files[f][0]),
      metrics: { complexity, order: line, nesting, length },
      source: { uri: A.files[f][0], range: { line } },
    })),
  ],
  edges: A.edges.map(([a, b]) => ({ from: fileId(A.files[a][0]), to: fileId(A.files[b][0]), label: 'imports' })),
  signals: A.findings.map((f, i) => ({
    id: f.id,
    kind: f.code,
    severity: f.severity,
    ...(f.title === undefined ? {} : { message: f.title }),
    nodes: named(A, f, i),
    ...(f.kind === 'edges' ? { edges: f.edges.map(([a, b]) => [fileId(A.files[a][0]), fileId(A.files[b][0])]) } : {}),
  })),
});

/** The view that reads a converted Atlas payload the way Atlas 3D does. */
export const VIEW = Object.freeze({
  schema: 'view/0.1',
  roles: { Module: 'container', File: 'unit', Function: 'element' },
  strategy: { type: 'dependency-layers', relations: ['imports'] },
  metrics: { unitSize: 'loc', elementSize: 'complexity', elementOrder: 'order' },
  theme: { name: 'blossom' },
});

const bytes = (doc) => `${JSON.stringify(doc, null, 2)}\n`;

/** graph.json and view.json of one dataset directory, as canonical bytes. */
export const documents = (name) => {
  const { key, atlas } = load(join(ROOT, name, 'dataset.js'));
  return { 'graph.json': bytes(graph(key, atlas)), 'view.json': bytes(VIEW) };
};

export { DATASETS, ROOT };

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  DATASETS.forEach((name) =>
    Object.entries(documents(name)).forEach(([file, text]) => writeFileSync(join(ROOT, name, file), text)),
  );
}
