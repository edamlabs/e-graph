import { expect, test } from 'vitest';
import { compileFilter, labelsOf, particleMask, severitiesOf } from '../src/interaction/filter.js';

const projection = {
  containers: [
    { path: 'a', label: 'Module', treeParent: -1 },
    { path: 'a/b', label: 'Package', treeParent: 0 },
  ],
  units: [
    { name: 'a/x.py', label: 'File', container: 0 },
    { name: 'a/b/y.py', label: 'File', container: 1 },
    { name: 'a/b/z.py', label: 'Script', container: 1 },
  ],
  elements: [
    { name: 'f', label: 'Function', unit: 0, signal: 0 },
    { name: 'g', label: 'Function', unit: 1, signal: -1 },
    { name: 'C', label: 'Class', unit: 2, signal: 1 },
  ],
  signals: [
    { severity: 'warning', containers: [], units: [], elements: [0] },
    { severity: 'info', containers: [], units: [], elements: [2] },
  ],
};
const names = ['a', 'b'];
const run = (spec) => {
  const f = compileFilter(projection, names, spec);
  return { active: f.active, c: [...f.containers], u: [...f.units], e: [...f.elements] };
};

test('no criteria is inactive and keeps everything', () => {
  expect(run({})).toEqual({ active: false, c: [1, 1], u: [1, 1, 1], e: [1, 1, 1] });
  expect(run({ labels: [], severities: [] }).active).toBe(false);
});

test('a label keeps the elements bearing it and rolls up to their unit and container', () => {
  expect(run({ labels: ['Class'] })).toEqual({ active: true, c: [0, 1], u: [0, 0, 1], e: [0, 0, 1] });
});

test('a label can name a unit or a container: it keeps what is below it too', () => {
  expect(run({ labels: ['Script'] }).u).toEqual([0, 0, 1]);
  expect(run({ labels: ['Script'] }).e).toEqual([0, 0, 1]);
  expect(run({ labels: ['Package'] }).c).toEqual([0, 1]);
  expect(run({ labels: ['Package'] }).e).toEqual([0, 1, 1]);
});

test('a severity keeps signalled elements of that severity; unsignalled ones fail', () => {
  expect(run({ severities: ['warning'] })).toEqual({ active: true, c: [1, 0], u: [1, 0, 0], e: [1, 0, 0] });
  expect(run({ severities: ['warning', 'info'] }).e).toEqual([1, 0, 1]);
});

test('labels and severities combine with AND', () => {
  expect(run({ labels: ['Function'], severities: ['warning'] }).e).toEqual([1, 0, 0]);
  expect(run({ labels: ['Class'], severities: ['warning'] }).e).toEqual([0, 0, 0]);
});

test('a query keeps the matched containers and everything inside them', () => {
  expect(run({ query: 'b' })).toEqual({ active: true, c: [0, 1], u: [0, 1, 1], e: [0, 1, 1] });
  expect(run({ query: 'nothing' }).c).toEqual([0, 0]);
});

test('the particle mask follows each particle back-reference; decoration stays on', () => {
  const f = compileFilter(projection, names, { labels: ['Class'] });
  const built = { count: 5, element: Int32Array.of(2, 0, -1, -1, -1), unit: Int32Array.of(2, 0, 2, -1, -1), container: Int32Array.of(1, 0, 1, 1, -1) };
  expect([...particleMask(built, f)]).toEqual([1, 0, 1, 1, 1]);
  expect([...particleMask(built, compileFilter(projection, names, {}))]).toEqual([1, 1, 1, 1, 1]);
});

test('the chips come from what the projection holds, sorted, without repeats', () => {
  expect(labelsOf(projection)).toEqual(['Class', 'File', 'Function', 'Module', 'Package', 'Script']);
  expect(severitiesOf(projection)).toEqual(['warning', 'info']);
});
