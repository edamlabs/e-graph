import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, test } from 'vitest';
import { loadCore } from '../src/core/index.js';

const RESOURCES = fileURLToPath(new URL('../../tests/resources/', import.meta.url));
const WASM = fileURLToPath(new URL('../src/core/pkg/egraph_wasm_bg.wasm', import.meta.url));
const ARCHIFY = join(RESOURCES, 'archify');

const datasets = [
  ...readdirSync(ARCHIFY, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => join(ARCHIFY, d.name)),
  join(RESOURCES, 'contracts'),
].filter((dir) => existsSync(join(dir, 'projection.json')));
const read = (dir, file) => readFileSync(join(dir, file), 'utf8');

let core;
beforeAll(async () => {
  core = await loadCore({ bytes: readFileSync(WASM) });
});

describe('wasm core', () => {
  test('there are datasets to prove it on', () => {
    expect(datasets.length).toBeGreaterThanOrEqual(5);
  });

  test.each(datasets.map((d) => [d.replace(RESOURCES, ''), d]))('%s: projection equals the CLI bytes', (_, dir) => {
    const { project } = core;
    // Same bytes as the CLI: re-serialising the loader's object must reproduce the committed file.
    const projected = project(JSON.parse(read(dir, 'graph.json')), JSON.parse(read(dir, 'view.json')), {});
    expect(`${JSON.stringify(projected, null, 2)}\n`).toBe(read(dir, 'projection.json'));
  });

  test('empty cut spellings agree', () => {
    const [dir] = datasets;
    const [graph, view] = ['graph.json', 'view.json'].map((f) => JSON.parse(read(dir, f)));
    expect(core.project(graph, view, { expanded: [], collapsed: [] })).toEqual(core.project(graph, view));
  });

  test('a graph that breaks its view fails as code: message', () => {
    const [dir] = datasets;
    const view = JSON.parse(read(dir, 'view.json'));
    const graph = { schema: 'graph/9.9', nodes: [], edges: [] };
    expect(() => core.project(graph, view)).toThrow(/^unsupported-schema: /);
    expect(() => core.validate(graph, view)).toThrow(/^unsupported-schema: /);
  });

  test('a malformed document fails as parse: name', () => {
    expect(() => core.project({}, {}, {})).toThrow(/^parse: graph: /);
  });
});
