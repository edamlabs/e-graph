import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, test } from 'vitest';
import Ajv2020 from 'ajv/dist/2020.js';
import { generate } from '../../tests/resources/synth/synth.mjs';
import { loadCore } from '../src/core/index.js';

const RESOURCES = fileURLToPath(new URL('../../tests/resources/', import.meta.url));
const WASM = fileURLToPath(new URL('../src/core/pkg/wasm_bg.wasm', import.meta.url));
const ARCHIFY = join(RESOURCES, 'domains/code/archify');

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

  test('an annotated graph projects, in wasm, to the CLI bytes: namespaces, own values and roll-ups', () => {
    const annotated = join(RESOURCES, 'contracts/annotated');
    const projected = core.project(JSON.parse(read(annotated, 'graph.json')), JSON.parse(read(annotated, 'view.json')), {});
    expect(`${JSON.stringify(projected, null, 2)}\n`).toBe(read(annotated, 'projection.json'));
    expect(projected.containers.find((c) => c.id === 'm-core').rollup['acme.risk'].score).toBe(9);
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

  test('a cut projection, folded and aggregated, still validates against the contract', () => {
    const ajv = new Ajv2020({ allErrors: true, strict: false });
    const valid = ajv.compile(JSON.parse(readFileSync(join(RESOURCES, '../../docs/schemas/projection.schema.json'), 'utf8')));
    const { graph, view } = generate({ containers: 300, units: 3000, elements: 4000, edges: 5000, signals: 30, levels: 5 });
    const container = graph.nodes.find((n) => n.parent === null).id;
    const projection = core.project(graph, { ...view, limits: { maxDepth: 2, containerBudget: 40, unitBudget: 500 } }, { expanded: [container], collapsed: [] });
    expect(projection.containers.some((c) => c.collapsed)).toBe(true);
    expect(projection.units.some((u) => u.aggregated)).toBe(true);
    expect(valid(projection) ? [] : valid.errors).toEqual([]);
  });
});
