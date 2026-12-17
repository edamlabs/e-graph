import { expect, test } from 'vitest';
import { createLazy } from '../src/interaction/lazy.js';

const DOOR = 'http://127.0.0.1:45176';

/** m ⊃ (n ⊃ b.py ⊃ h, a.py ⊃ g): a container under another, two units, two elements. */
const projection = () => ({
  containers: [
    { id: 'm', containmentParent: -1 },
    { id: 'n', containmentParent: 0 },
  ],
  units: [
    { id: 'a', container: 0 },
    { id: 'b', container: 1 },
  ],
  elements: [
    { id: 'g', unit: 0 },
    { id: 'h', unit: 1, annotations: { 'acme.tags': { tag: 'old' } } },
  ],
});

const SLICES = {
  'node:g': { node: 'g', layers: { g: { 'acme.risk': { score: 2 } } } },
  'node:n': { node: 'n', rollups: { n: { 'acme.risk': { score: 3 } } } },
  'subtree:n': {
    node: 'n',
    layers: { h: { 'acme.risk': { score: 3 } } },
    rollups: { n: { 'acme.risk': { score: 3 } }, b: { 'acme.risk': { score: 3 } } },
  },
};

/** A door that answers from SLICES and counts what it was asked. */
const door = () => {
  const asked = [];
  const fetch = async (url) => {
    const query = new URL(url).searchParams;
    asked.push(url);
    const slice = SLICES[`${query.get('depth')}:${query.get('node')}`];
    return slice ? { ok: true, status: 200, json: async () => slice } : { ok: false, status: 404, json: async () => ({ code: 'unknown-node' }) };
  };
  return { asked, fetch };
};

test('a node asks the door once and its layers land on the item', async () => {
  const p = projection();
  const { asked, fetch } = door();
  const lazy = createLazy({ door: DOOR, projection: p, fetch });
  await Promise.all([lazy.load('g'), lazy.load('g')]);
  await lazy.load('g');
  expect(asked).toEqual([`${DOOR}/annotations?node=g&depth=node`]);
  expect(p.elements[0].annotations).toEqual({ 'acme.risk': { score: 2 } });
  expect(lazy.loaded('g')).toBe(true);
});

test('a roll-up lands on the node it belongs to', async () => {
  const p = projection();
  await createLazy({ door: DOOR, projection: p, fetch: door().fetch }).load('n');
  expect(p.containers[1].rollup).toEqual({ 'acme.risk': { score: 3 } });
});

test('a subtree fills every node under it and none of them asks again', async () => {
  const p = projection();
  const { asked, fetch } = door();
  const lazy = createLazy({ door: DOOR, projection: p, fetch });
  await lazy.load('n', 'subtree');
  expect(p.elements[1].annotations).toEqual({ 'acme.tags': { tag: 'old' }, 'acme.risk': { score: 3 } });
  expect(p.units[1].rollup).toEqual({ 'acme.risk': { score: 3 } });
  expect(['n', 'b', 'h'].every(lazy.loaded)).toBe(true);
  expect(['m', 'a', 'g'].some(lazy.loaded)).toBe(false);
  await Promise.all(['n', 'b', 'h'].map((id) => lazy.load(id)));
  expect(asked).toHaveLength(1);
});

test('a refusal rejects with the door code and may be asked again', async () => {
  const { asked, fetch } = door();
  const lazy = createLazy({ door: DOOR, projection: projection(), fetch });
  await expect(lazy.load('m')).rejects.toThrow('404');
  await expect(lazy.load('m')).rejects.toThrow('404');
  expect(asked).toHaveLength(2);
  expect(lazy.loaded('m')).toBe(false);
});

test('an id the projection does not draw is still asked, and its answer lands on what it does draw', async () => {
  const p = projection();
  const fetch = async () => ({ ok: true, status: 200, json: async () => ({ node: 'x', layers: { x: { k: { v: 1 } }, g: { k: { v: 2 } } } }) });
  await createLazy({ door: DOOR, projection: p, fetch }).load('x');
  expect(p.elements[0].annotations).toEqual({ k: { v: 2 } });
});

test('ids with reserved characters are escaped in the query', async () => {
  const { asked, fetch } = door();
  await createLazy({ door: DOOR, projection: projection(), fetch }).load('file:a b&c.py').catch(() => {});
  expect(asked[0]).toBe(`${DOOR}/annotations?node=file%3Aa%20b%26c.py&depth=node`);
});

const TEXT = { uri: 'a.py', start: 0, end: 9, text: 'def g(): 0' };

/** A door that answers `/content` for `g` with its text and for `h` with nothing (no locator), and counts the asks. */
const texts = () => {
  const asked = [];
  const fetch = async (url) => {
    const node = new URL(url).searchParams.get('node');
    asked.push(url);
    return node === 'x'
      ? { ok: false, status: 404, json: async () => ({ code: 'unknown-node' }) }
      : { ok: true, status: 200, json: async () => ({ node, content: node === 'g' ? { g: TEXT } : {} }) };
  };
  return { asked, fetch };
};

test('the content of a node is asked once and lands on the item', async () => {
  const p = projection();
  const { asked, fetch } = texts();
  const lazy = createLazy({ door: DOOR, projection: p, fetch });
  await Promise.all([lazy.content('g'), lazy.content('g')]);
  await lazy.content('g');
  expect(asked).toEqual([`${DOOR}/content?node=g&depth=node`]);
  expect(p.elements[0].content).toEqual(TEXT);
  expect(lazy.contentLoaded('g')).toBe(true);
});

test('a node the door has no content for is not asked again', async () => {
  const p = projection();
  const { asked, fetch } = texts();
  const lazy = createLazy({ door: DOOR, projection: p, fetch });
  await lazy.content('h');
  await lazy.content('h');
  expect(asked).toHaveLength(1);
  expect(p.elements[1].content).toBeUndefined();
  expect(lazy.contentLoaded('h')).toBe(true);
});

test('a content refusal rejects and may be asked again, and content is no annotation layer', async () => {
  const { asked, fetch } = texts();
  const lazy = createLazy({ door: DOOR, projection: projection(), fetch });
  await expect(lazy.content('x')).rejects.toThrow('404');
  await expect(lazy.content('x')).rejects.toThrow('404');
  expect(asked).toHaveLength(2);
  expect(lazy.contentLoaded('x')).toBe(false);
  expect(lazy.loaded('x')).toBe(false);
});
