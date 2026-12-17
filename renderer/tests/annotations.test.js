import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { annotationKeysOf, compileFilter } from '../src/interaction/filter.js';
import { rowsOf, valueText } from '../src/interaction/annotations.js';
import { createPanel } from '../src/interaction/panel.js';
import { short } from '../src/interaction/short.js';
import { translator } from '../src/i18n/index.js';
import { FakeElement, fakeDocument } from './helpers/dom.js';

const CONTRACTS = fileURLToPath(new URL('../../tests/resources/contracts/', import.meta.url));
const SOURCE = fileURLToPath(new URL('../src/', import.meta.url));
const projection = JSON.parse(readFileSync(join(CONTRACTS, 'annotated/projection.json'), 'utf8'));
const plain = JSON.parse(readFileSync(join(CONTRACTS, 'projection.json'), 'utf8'));

beforeEach(() => vi.stubGlobal('document', fakeDocument()));
afterEach(() => vi.unstubAllGlobals());

const THEME = { severities: { info: '#1', warning: '#2', error: '#3' }, palette: { element: '#0' } };
const panelOn = (p) => {
  const root = new FakeElement('div');
  const panel = createPanel({
    root, projection: p, unitNames: short(p.units.map((u) => u.name)), t: translator('en'), theme: THEME,
    consistent: { ok: true }, onSelect: () => {}, onFold: () => {},
  });
  return { root, panel };
};
const cell = (root, namespace, key, col) =>
  root.withAttr('data-ns', namespace)[0]?.withAttr('data-key', key)[0]?.withAttr('data-col', col)[0]?.textContent;
const at = (list, id) => list.findIndex((x) => x.id === id);

test('values read as text: scalars as written, lists joined, objects as JSON', () => {
  expect(valueText(3)).toBe('3');
  expect(valueText(0.125)).toBe('0.125');
  expect(valueText(true)).toBe('true');
  expect(valueText(null)).toBe('null');
  expect(valueText(['a', 2])).toBe('a, 2');
  expect(valueText({ a: 1 })).toBe('{"a":1}');
});

test('rows pair each key with its own value and its roll-up, namespaces in the projection order', () => {
  const m = projection.containers[at(projection.containers, 'm-core')];
  const rows = rowsOf(m, projection.namespaces);
  expect(rows.map((r) => r.namespace)).toEqual(['acme.risk', 'acme.tags']);
  expect(rows[0]).toMatchObject({ version: '1.0.0' });
  expect(rows[0].keys).toEqual([
    { key: 'findings', own: null, rollup: '2' },
    { key: 'flagged', own: null, rollup: 'true' },
    { key: 'score', own: null, rollup: '9' },
  ]);
  expect(rows[1].keys).toContainEqual({ key: 'labels', own: 'core', rollup: 'core, db, hot' });
});

test('a node with nothing to say has no rows', () => {
  expect(rowsOf(projection.containers[at(projection.containers, 'm-app')], projection.namespaces)).toEqual([]);
  expect(rowsOf(plain.containers[0], plain.namespaces ?? [])).toEqual([]);
});

test('the panel shows a container its own values and its roll-up per namespace', () => {
  const { root, panel } = panelOn(projection);
  panel.show({ type: 'container', index: at(projection.containers, 'm-core') });
  expect(cell(root, 'acme.risk', 'score', 'rollup')).toBe('9');
  expect(cell(root, 'acme.tags', 'labels', 'own')).toBe('core');
  expect(cell(root, 'acme.tags', 'labels', 'rollup')).toBe('core, db, hot');
  expect(cell(root, 'acme.tags', 'reviewed', 'rollup')).toBe('true');
});

test('the panel shows a unit both columns and an element its own values only', () => {
  const { root, panel } = panelOn(projection);
  panel.show({ type: 'unit', index: at(projection.units, 'f-db') });
  expect(cell(root, 'acme.risk', 'score', 'own')).toBe('4');
  expect(cell(root, 'acme.risk', 'score', 'rollup')).toBe('9');
  panel.show({ type: 'element', index: at(projection.elements, 'fn-connect') });
  expect(cell(root, 'acme.risk', 'score', 'own')).toBe('9');
  expect(root.withAttr('data-col', 'rollup')).toEqual([]);
});

test('the overview lists the namespaces, the graph values and the annotation errors', () => {
  const { root, panel } = panelOn(projection);
  panel.show(null);
  const text = root.textContent;
  ['acme.risk', '1.0.0', 'probe:risk@1.0.0', 'acme.tags', 'probe-v1', 'team-core', 'timeout', 'tag pass timed out on app/main.ts'].forEach((s) =>
    expect(text).toContain(s),
  );
  expect(cell(root, 'acme.risk', 'model', 'own')).toBe('probe-v1');
});

test('a projection without annotations draws no annotation element at all', () => {
  const { root, panel } = panelOn(plain);
  [null, { type: 'container', index: 0 }, { type: 'unit', index: 0 }, { type: 'element', index: 0 }].forEach((sel) => {
    panel.show(sel);
    expect(root.withAttr('data-ns')).toEqual([]);
    expect(root.withAttr('data-egraph-annotations')).toEqual([]);
  });
});

test('the filter offers every namespace and key the projection holds, sorted, own values only', () => {
  expect(annotationKeysOf(projection)).toEqual([
    { namespace: 'acme.risk', key: 'findings' },
    { namespace: 'acme.risk', key: 'flagged' },
    { namespace: 'acme.risk', key: 'score' },
    { namespace: 'acme.tags', key: 'labels' },
    { namespace: 'acme.tags', key: 'reviewed' },
  ]);
  expect(annotationKeysOf(plain)).toEqual([]);
});

const lit = (spec) => {
  const f = compileFilter(projection, projection.containers.map((c) => c.name), spec);
  const ids = (list, mask) => list.filter((_, i) => mask[i]).map((x) => x.id);
  return { c: ids(projection.containers, f.containers), u: ids(projection.units, f.units), e: ids(projection.elements, f.elements), active: f.active };
};

test('an annotation lights the nodes whose key matches the value, and what holds them', () => {
  expect(lit({ annotation: { namespace: 'acme.risk', key: 'score', value: '9' } })).toEqual({
    active: true, c: ['m-core'], u: ['f-db'], e: ['fn-connect'],
  });
  expect(lit({ annotation: { namespace: 'acme.tags', key: 'labels', value: 'core' } }).u).toEqual(['f-db']);
});

test('a list value matches any member; a number matches its text; a missing value asks only for the key', () => {
  expect(lit({ annotation: { namespace: 'acme.tags', key: 'labels', value: 'db' } }).u).toEqual(['f-db']);
  expect(lit({ annotation: { namespace: 'acme.risk', key: 'score', value: '3' } }).e).toEqual(['fn-getUser']);
  expect(lit({ annotation: { namespace: 'acme.tags', key: 'reviewed', value: 'false' } }).u).toEqual(['f-user']);
  expect(lit({ annotation: { namespace: 'acme.tags', key: 'reviewed' } }).u).toEqual(['f-db', 'f-user']);
});

test('a node whose unit holds the annotation is lit with it, as with a label', () => {
  expect(lit({ annotation: { namespace: 'acme.risk', key: 'score', value: '4' } }).e).toEqual(['fn-connect']);
});

test('an annotation criterion combines with the others; a blank one is no criterion', () => {
  expect(lit({ annotation: { namespace: 'acme.risk', key: 'score', value: '9' }, labels: ['Module'] }).active).toBe(true);
  expect(lit({ annotation: null }).active).toBe(false);
  expect(lit({ annotation: { namespace: '', key: '' } }).active).toBe(false);
});

test('no namespace, key or value of any annotator is written in the renderer', () => {
  const files = readdirSync(SOURCE, { recursive: true }).filter((f) => f.endsWith('.js'));
  files.forEach((f) => expect(readFileSync(join(SOURCE, f), 'utf8'), f).not.toMatch(/acme|probe[:-]|\brisk\b|\btags\b/));
});
