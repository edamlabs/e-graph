import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import Ajv2020 from 'ajv/dist/2020.js';
import { expect, test } from 'vitest';
import { VIEW, generate } from '../synth.mjs';

const SCHEMAS = fileURLToPath(new URL('../../../../docs/schemas/', import.meta.url));
const ajv = new Ajv2020({ allErrors: true, strict: false });
const schema = (name) => ajv.compile(JSON.parse(readFileSync(join(SCHEMAS, `${name}.schema.json`), 'utf8')));
const VALIDATE = Object.freeze({ graph: schema('graph'), view: schema('view') });
const valid = (kind, doc) => (VALIDATE[kind](doc) ? [] : VALIDATE[kind].errors);

const PARAMS = { seed: 7, containers: 60, units: 400, elements: 300, edges: 900, signals: 12 };

test('documents validate against their schemas', () => {
  const { graph, view } = generate(PARAMS);
  expect(valid('graph', graph)).toEqual([]);
  expect(valid('view', view)).toEqual([]);
});

test('same seed gives the same bytes, another seed does not', () => {
  const bytes = (params) => JSON.stringify(generate(params));
  expect(bytes(PARAMS)).toBe(bytes(PARAMS));
  expect(bytes(PARAMS)).not.toBe(bytes({ ...PARAMS, seed: 8 }));
});

test('counts are honoured and ids are unique', () => {
  const { graph } = generate(PARAMS);
  const count = (role) => graph.nodes.filter((n) => VIEW.roles[n.label] === role).length;
  expect([count('container'), count('unit'), count('element')]).toEqual([60, 400, 300]);
  expect([graph.edges.length, graph.signals.length]).toEqual([900, 12]);
  expect(new Set(graph.nodes.map((n) => n.id)).size).toBe(graph.nodes.length);
});

test('containers nest several levels, parents before children, within the level cap', () => {
  const { graph } = generate({ ...PARAMS, containers: 200, levels: 4 });
  const boxes = graph.nodes.filter((n) => VIEW.roles[n.label] === 'container');
  const depth = new Map();
  boxes.forEach((b) => depth.set(b.id, b.parent === null ? 0 : depth.get(b.parent) + 1));
  expect(Math.max(...depth.values())).toBe(3);
});

test('edges and signals name existing nodes', () => {
  const { graph } = generate(PARAMS);
  const ids = new Set(graph.nodes.map((n) => n.id));
  expect(graph.edges.every((e) => ids.has(e.from) && ids.has(e.to))).toBe(true);
  expect(graph.signals.every((s) => s.nodes.every((id) => ids.has(id)))).toBe(true);
});
