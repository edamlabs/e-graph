import { expect, test } from 'vitest';
import { parity } from '../parity.mjs';

const graph = (functions, edges = [['a.py', 'b.py']]) => ({
  nodes: [
    { id: 'module:m', label: 'Module', name: 'm', props: { label: 'm' } },
    ...['a.py', 'b.py'].map((f) => ({ id: `file:${f}`, label: 'File', name: f, parent: 'module:m', metrics: { loc: 3 } })),
    ...functions.map(([name, complexity], i) => ({ id: `function:${i}`, label: 'Function', name, parent: 'file:a.py', metrics: { order: i, complexity, nesting: 0, length: 1 } })),
  ],
  edges: edges.map(([from, to]) => ({ from: `file:${from}`, to: `file:${to}` })),
});

test('equal graphs agree fully, whatever ids they use', () => {
  const theirs = graph([['f', 1]]);
  const ours = structuredClone(theirs);
  ours.nodes.at(-1).id = 'function:other';
  expect(parity(ours, theirs)).toEqual({ score: { modules: 1, files: 1, functions: 1, imports: 1, signals: 1, signalNodes: 1 }, ok: true });
});

test('a file nested under directories keeps the module it is read through', () => {
  const theirs = graph([['f', 1]]);
  const ours = structuredClone(theirs);
  ours.nodes.splice(1, 0, { id: 'dir:m/x/y', label: 'Directory', name: 'x/y', parent: 'module:m', props: { label: 'x/y' } });
  ours.nodes.filter((n) => n.label === 'File').forEach((n) => (n.parent = 'dir:m/x/y'));
  expect(parity(ours, theirs).ok).toBe(true);
});

test('a different measure is a different function, and a missing edge breaks its bar', () => {
  const got = parity(graph([['f', 2]], []), graph([['f', 1]]));
  expect(got.score.functions).toBe(0);
  expect(got.score.imports).toBe(0);
  expect(got.ok).toBe(false);
});

const signed = (named) => ({
  ...graph([['f', 1]]),
  signals: [{ id: 'COMP-1', kind: 'complexity/function', severity: 'info', message: 'f()', nodes: [named], edges: [] }],
});

test('a signal is held to its id and to the nodes it names, by stable key', () => {
  const same = parity(signed('function:0'), signed('function:0'));
  expect(same.ok).toBe(true);
  const other = signed('file:a.py');
  expect(parity(other, signed('function:0')).score.signalNodes).toBe(0);
  expect(parity(other, signed('function:0')).ok).toBe(false);
  const lost = parity(graph([['f', 1]]), signed('function:0'));
  expect(lost.score.signals).toBe(0);
  expect(lost.ok).toBe(false);
});
