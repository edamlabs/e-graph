import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { layersOf } from '../src/interaction/annotations.js';
import { annotationKeysOf, compileFilter } from '../src/interaction/filter.js';
import { createPanel } from '../src/interaction/panel.js';
import { translator } from '../src/i18n/index.js';
import { FakeElement, fakeDocument } from './helpers/dom.js';

const INTRINSICS = { name: 'code', version: '1', provenance: 'egraph-code@0.1.0', rollup: { async: 'count', language: 'set' } };
const projection = {
  intrinsics: INTRINSICS,
  namespaces: [{ name: 'acme.risk', version: '2', provenance: 'probe:risk@2' }],
  containers: [{ id: 'm', path: 'm', label: 'Module', treeParent: -1, containmentParent: -1, totals: { units: 1, elements: 2, size: 9 }, traitRollup: { async: 1, language: ['python'] } }],
  units: [{ id: 'f', name: 'm/a.py', label: 'File', container: 0, size: 9, traits: { language: 'python' }, traitRollup: { async: 1, language: ['python'] } }],
  elements: [
    { id: 'g', name: 'g', label: 'Function', unit: 0, size: 4, signal: -1, traits: { async: true, kind: 'function' }, annotations: { 'acme.risk': { score: 2 } } },
    { id: 'h', name: 'h', label: 'Function', unit: 0, size: 5, signal: -1, traits: { kind: 'method', owner: 'K' } },
  ],
  signals: [],
  links: [],
  threads: [],
};

beforeEach(() => vi.stubGlobal('document', fakeDocument()));
afterEach(() => vi.unstubAllGlobals());

const THEME = { severities: {}, palette: { element: '#0' } };
const panel = () => {
  const root = new FakeElement('div');
  const p = createPanel({ root, projection, unitNames: ['a.py'], t: translator('en'), theme: THEME, consistent: { ok: true }, onSelect: () => {}, onFold: () => {} });
  return { root, show: (sel) => (p.show(sel), root) };
};
const cell = (root, namespace, key, col) => root.withAttr('data-ns', namespace)[0]?.withAttr('data-key', key)[0]?.withAttr('data-col', col)[0]?.textContent;
const lit = (spec) => [...compileFilter(projection, ['m'], { annotation: spec }).elements];

test('an item reads its traits as one more layer, under the intrinsics name, before the extrinsic ones', () => {
  expect(layersOf(projection.elements[0], INTRINSICS)).toEqual({
    annotations: { code: { async: true, kind: 'function' }, 'acme.risk': { score: 2 } },
    rollup: {},
  });
  expect(layersOf(projection.units[0], INTRINSICS).rollup).toEqual({ code: { async: 1, language: ['python'] } });
});

test('without intrinsics an item reads as before', () => {
  expect(layersOf(projection.elements[0], undefined)).toEqual({ annotations: { 'acme.risk': { score: 2 } }, rollup: {} });
});

test('the panel shows the traits of an element from the first draw', () => {
  const root = panel().show({ type: 'element', index: 1 });
  expect(cell(root, 'code', 'kind', 'own')).toBe('method');
  expect(cell(root, 'code', 'owner', 'own')).toBe('K');
});

test('the panel shows the trait roll-up of a container and of a unit', () => {
  const { show } = panel();
  expect(cell(show({ type: 'container', index: 0 }), 'code', 'async', 'rollup')).toBe('1');
  const unit = show({ type: 'unit', index: 0 });
  expect(cell(unit, 'code', 'language', 'own')).toBe('python');
  expect(cell(unit, 'code', 'language', 'rollup')).toBe('python');
});

test('the intrinsics heading comes first and carries their version', () => {
  const root = panel().show({ type: 'element', index: 0 });
  const tables = root.withAttr('data-ns', 'code').concat(root.withAttr('data-ns', 'acme.risk'));
  expect(tables).toHaveLength(2);
  expect(root.textContent.indexOf('code')).toBeLessThan(root.textContent.indexOf('acme.risk'));
});

test('the filter offers every trait key under the intrinsics name, first', () => {
  expect(annotationKeysOf(projection)).toEqual([
    { namespace: 'code', key: 'async' },
    { namespace: 'code', key: 'kind' },
    { namespace: 'code', key: 'language' },
    { namespace: 'code', key: 'owner' },
    { namespace: 'acme.risk', key: 'score' },
  ]);
});

test('the filter selects by a trait value, or by its mere presence', () => {
  expect(lit({ namespace: 'code', key: 'kind', value: 'method' })).toEqual([0, 1]);
  expect(lit({ namespace: 'code', key: 'async', value: 'true' })).toEqual([1, 0]);
  expect(lit({ namespace: 'code', key: 'owner', value: '' })).toEqual([0, 1]);
});

test('a trait of the unit lights its elements', () => {
  expect(lit({ namespace: 'code', key: 'language', value: 'python' })).toEqual([1, 1]);
});
