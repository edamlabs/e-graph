import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import Ajv2020 from 'ajv/dist/2020.js';
import { describe, expect, test } from 'vitest';
import { load } from '../../../../../acceptance/oracle/oracle.mjs';
import { DATASETS, documents, ROOT } from '../archify.mjs';

const SCHEMAS = fileURLToPath(new URL('../../../../../../docs/schemas/', import.meta.url));
const CONTRACTS = fileURLToPath(new URL('../../../../contracts/', import.meta.url));
const ajv = new Ajv2020({ allErrors: true, strict: false });
const schema = (name) => ajv.compile(JSON.parse(readFileSync(join(SCHEMAS, `${name}.schema.json`), 'utf8')));
const VALIDATE = Object.freeze({ graph: schema('graph'), view: schema('view'), projection: schema('projection'), annotation: schema('annotation') });
const json = (dir, file) => JSON.parse(readFileSync(join(dir, file), 'utf8'));
const valid = (kind, doc) => (VALIDATE[kind](doc) ? [] : VALIDATE[kind].errors);

test.each(['graph', 'view', 'projection'])('contract example %s.json validates', (kind) => {
  expect(valid(kind, json(CONTRACTS, `${kind}.json`))).toEqual([]);
});

test('the annotated contract example validates: graph, projection and both annotation documents', () => {
  const dir = join(CONTRACTS, 'annotated');
  expect(valid('graph', json(dir, 'graph.json'))).toEqual([]);
  expect(valid('projection', json(dir, 'projection.json'))).toEqual([]);
  expect(valid('annotation', json(dir, 'risk.annotation.json'))).toEqual([]);
  expect(valid('annotation', json(dir, 'tags.annotation.json'))).toEqual([]);
});

test('the annotation schema refuses a document without a namespace, with a wrong digest or with a stray field', () => {
  const doc = json(join(CONTRACTS, 'annotated'), 'risk.annotation.json');
  const { namespace, ...bare } = doc;
  expect(valid('annotation', bare)).not.toEqual([]);
  expect(valid('annotation', { ...doc, digest: 'abc' })).not.toEqual([]);
  expect(valid('annotation', { ...doc, extra: 1 })).not.toEqual([]);
  expect(valid('annotation', { ...doc, errors: [{ namespace: 'x', kind: 'weird', message: '' }] })).not.toEqual([]);
});

describe.each(DATASETS)('%s', (name) => {
  const dir = join(ROOT, name);

  test('graph.json, view.json and the projection.json of the core validate', () => {
    expect(valid('graph', json(dir, 'graph.json'))).toEqual([]);
    expect(valid('view', json(dir, 'view.json'))).toEqual([]);
    expect(valid('projection', json(dir, 'projection.json'))).toEqual([]);
  });

  test('conversion loses nothing', () => {
    const { atlas: A } = load(join(dir, 'dataset.js'));
    const g = json(dir, 'graph.json');
    const count = (label) => g.nodes.filter((n) => n.label === label).length;
    expect([count('Module'), count('File'), count('Function'), g.edges.length, g.signals.length]).toEqual([
      A.modules.length,
      A.files.length,
      A.functions.length,
      A.edges.length,
      A.findings.length,
    ]);
  });

  test('every function keeps its own finding as its only function signal', () => {
    const { atlas: A } = load(join(dir, 'dataset.js'));
    const g = json(dir, 'graph.json');
    const byFunction = new Map();
    g.signals.forEach((s, i) => s.nodes.filter((n) => n.startsWith('function:')).forEach((n) => byFunction.set(n, [...(byFunction.get(n) ?? []), i])));
    A.functions.forEach((fn, i) => expect(byFunction.get(`function:${String(i).padStart(6, '0')}`) ?? [-1]).toEqual([fn[6]]));
  });

  test('committed files are what the converter produces now', () => {
    Object.entries(documents(name)).forEach(([file, text]) => expect(text).toBe(readFileSync(join(dir, file), 'utf8')));
  });
});
