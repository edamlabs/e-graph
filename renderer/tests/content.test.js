import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { DEFAULT_CONFIG } from '../src/config.js';
import { createPanel } from '../src/interaction/panel.js';
import { translator } from '../src/i18n/index.js';
import { FakeElement, fakeDocument } from './helpers/dom.js';

const projection = (content) => ({
  containers: [{ id: 'm', path: 'm', label: 'Module', treeParent: -1, containmentParent: -1, totals: { units: 1, elements: 1, size: 9 } }],
  units: [{ id: 'f', name: 'a.py', label: 'File', container: 0, size: 9, source: { uri: 'a.py' }, content }],
  elements: [{ id: 'g', name: 'g', label: 'Function', unit: 0, size: 4, signal: -1, source: { uri: 'a.py' }, content }],
  signals: [],
  links: [],
  threads: [],
});

beforeEach(() => vi.stubGlobal('document', fakeDocument()));
afterEach(() => vi.unstubAllGlobals());

const THEME = { severities: {}, palette: { element: '#0' } };
const show = (content, sel, limit = DEFAULT_CONFIG.content.maxChars) => {
  const root = new FakeElement('div');
  createPanel({ root, projection: projection(content), unitNames: ['a.py'], t: translator('en'), theme: THEME, consistent: { ok: true }, limit, onSelect: () => {}, onFold: () => {} }).show(sel);
  return root;
};
const pre = (root) => root.all((e) => e.tag === 'pre');

test('the text of an element is a pre block, and markup in it stays text', () => {
  const text = '<img src=x onerror=alert(1)> && "q"';
  const blocks = pre(show({ uri: 'a.py', start: 0, end: 9, text }, { type: 'element', index: 0 }));
  expect(blocks).toHaveLength(1);
  expect(blocks[0].textContent).toBe(text);
  expect(blocks[0].children).toEqual([]);
});

test('a unit shows its text too', () => {
  expect(pre(show({ uri: 'a.py', start: 0, end: 3, text: 'abc' }, { type: 'unit', index: 0 }))[0].textContent).toBe('abc');
});

test('the displayed text is cut at the configured length and says how much it holds', () => {
  const root = show({ uri: 'a.py', start: 0, end: 20, text: 'x'.repeat(20) }, { type: 'element', index: 0 }, 8);
  expect(pre(root)[0].textContent).toBe('x'.repeat(8));
  expect(root.textContent).toContain('8 of 20');
});

test('a text within the limit is shown whole and says nothing of a cut', () => {
  const root = show({ uri: 'a.py', start: 0, end: 4, text: 'abcd' }, { type: 'element', index: 0 }, 4);
  expect(pre(root)[0].textContent).toBe('abcd');
  expect(root.textContent).not.toContain(' of ');
});

test.each([
  ['stale', 'changed since it was scanned'],
  ['missing', 'cannot be read'],
])('a %s node says so and shows no text', (state, words) => {
  const root = show({ uri: 'a.py', state }, { type: 'element', index: 0 });
  expect(pre(root)).toHaveLength(0);
  expect(root.textContent).toContain(words);
});

test('a node with no content shows no content block', () => {
  const root = show(undefined, { type: 'element', index: 0 });
  expect(pre(root)).toHaveLength(0);
  expect(root.textContent).not.toContain('Content');
});
