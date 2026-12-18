import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { createLazy } from '../src/interaction/lazy.js';
import { translator } from '../src/i18n/index.js';
import { createPanel } from '../src/interaction/panel.js';
import { createWork } from '../src/interaction/work.js';
import { FakeElement, fakeDocument } from './helpers/dom.js';

const DOOR = 'http://127.0.0.1:45177';
const OFFER = { annotators: [{ name: 'acme.tally', scope: 'node', cascade: 'up', content: 'none' }], jobs: true };
const DOCUMENT = { schema: 'annotation/0.1', namespace: { name: 'acme.tally', version: '1' }, nodes: { n: { size: 3 }, h: { size: 1 }, ghost: { size: 9 } } };

/** m ⊃ n ⊃ b.py ⊃ h: the subtree of n is three drawn nodes. */
const projection = () => ({
  containers: [
    { id: 'm', path: 'm', label: 'Module', treeParent: -1, containmentParent: -1, totals: { units: 1, elements: 1, size: 1 } },
    { id: 'n', path: 'm/n', label: 'Module', treeParent: 0, containmentParent: 0, totals: { units: 1, elements: 1, size: 1 } },
  ],
  units: [{ id: 'b', name: 'b.py', label: 'File', container: 1, size: 1 }],
  elements: [{ id: 'h', name: 'h', label: 'Function', unit: 0, size: 1, signal: -1 }],
  signals: [],
  links: [],
  threads: [],
});

const answer = (status, body) => ({ ok: status < 400, status, json: async () => body });

/**
 * A door that scripts one job: `statuses` are what `/jobs/<id>` says in turn (the last repeats), `refuse` maps a
 * `METHOD /path` to a refusal. Every ask is kept as `METHOD /path?query`.
 */
const door = ({ statuses = [{ state: 'done', progress: 1 }], refuse = {} } = {}) => {
  const asked = [];
  let polled = 0;
  let cancelled = false;
  const fetch = async (url, init = {}) => {
    const { pathname, search } = new URL(url);
    const key = `${init.method ?? 'GET'} ${pathname}`;
    asked.push(`${key}${search}`);
    if (refuse[key]) return answer(...refuse[key]);
    if (key === 'GET /annotators') return answer(200, OFFER);
    if (key === 'GET /load') return answer(200, { nodes: 3 });
    if (key === 'POST /annotate') return answer(202, { job: 'j1', status: { state: 'queued', progress: 0 } });
    if (key === 'GET /jobs/j1') return answer(200, cancelled ? { state: 'cancelled', progress: 0.5 } : statuses[Math.min(polled++, statuses.length - 1)]);
    if (key === 'GET /jobs/j1/result') return answer(200, DOCUMENT);
    if (key === 'DELETE /jobs/j1') return answer(200, { state: (cancelled = true) && 'cancelled', progress: 0.5 });
    return answer(404, { code: 'not-found', message: key });
  };
  return { asked, fetch };
};

const wait = async () => {};
const never = async () => new Promise(() => {});
/** A work over a fresh projection, its door and what it landed. */
const make = (options, nap = wait) => {
  const p = projection();
  const { asked, fetch } = door(options);
  const lazy = createLazy({ door: DOOR, projection: p, fetch });
  const seen = [];
  const work = createWork({ door: DOOR, fetch, land: lazy.land, wait: (...args) => nap(work, ...args) });
  work.on((ns, id, entry) => seen.push(entry.state === 'done' && !p.containers[1].annotations ? 'done-before-landing' : entry.state));
  return { p, asked, work, seen };
};

test('the door says which annotators it offers, once', async () => {
  const { asked, work } = make();
  expect(work.offered()).toBeNull();
  await Promise.all([work.offer(), work.offer()]);
  expect(work.offered()).toEqual(OFFER);
  expect(asked).toEqual(['GET /annotators']);
});

test('a door that cannot say offers nothing', async () => {
  const p = projection();
  const fetch = async () => answer(404, { code: 'x' });
  const work = createWork({ door: DOOR, fetch, land: createLazy({ door: DOOR, projection: p, fetch }).land, wait });
  await work.offer();
  expect(work.offered()).toEqual({ annotators: [], jobs: false });
});

test('a run sizes the subtree, submits it async, follows its progress and lands the layers it left', async () => {
  const { p, asked, work, seen } = make({
    statuses: [{ state: 'queued', progress: 0 }, { state: 'running', progress: 0.5 }, { state: 'done', progress: 1 }],
  });
  await work.run('acme.tally', 'n');
  expect(asked).toEqual([
    'GET /load?node=n&depth=subtree',
    'POST /annotate?node=n&depth=subtree&ns=acme.tally&async=true',
    'GET /jobs/j1',
    'GET /jobs/j1',
    'GET /jobs/j1',
    'GET /jobs/j1/result',
  ]);
  expect(seen).toContain('running');
  expect(seen.at(-1)).toBe('done');
  expect(work.entry('acme.tally', 'n')).toMatchObject({ state: 'done', progress: 1, nodes: 3, job: 'j1' });
  expect(p.containers[1].annotations).toEqual({ 'acme.tally': { size: 3 } });
  expect(p.elements[0].annotations).toEqual({ 'acme.tally': { size: 1 } });
});

test('a job that fails says why, and lands nothing', async () => {
  const { p, asked, work } = make({ statuses: [{ state: 'running', progress: 0.2 }, { state: 'failed', progress: 0.2, message: 'the annotator exited 1' }] });
  await work.run('acme.tally', 'n');
  expect(work.entry('acme.tally', 'n')).toMatchObject({ state: 'failed', message: 'the annotator exited 1' });
  expect(asked.some((a) => a.includes('/result'))).toBe(false);
  expect(p.containers[1].annotations).toBeUndefined();
});

test('a refusal of the door is said in its own words', async () => {
  const { work } = make({ refuse: { 'POST /annotate': [404, { code: 'no-jobs', message: 'the door keeps no jobs' }] } });
  await work.run('acme.tally', 'n');
  expect(work.entry('acme.tally', 'n')).toMatchObject({ state: 'failed', message: 'the door keeps no jobs' });
});

test('a door that does not answer fails the run in words', async () => {
  const work = createWork({ door: DOOR, fetch: async () => { throw new TypeError('fetch failed'); }, land: () => {}, wait });
  await work.run('acme.tally', 'n');
  expect(work.entry('acme.tally', 'n')).toMatchObject({ state: 'failed', message: 'fetch failed' });
});

test('cancel asks the door to delete the job and the run ends cancelled, landing nothing', async () => {
  const { p, asked, work } = make({ statuses: [{ state: 'running', progress: 0.5 }] }, (self) => self.cancel('acme.tally', 'n'));
  await work.run('acme.tally', 'n');
  expect(asked).toContain('DELETE /jobs/j1');
  expect(work.entry('acme.tally', 'n')).toMatchObject({ state: 'cancelled', progress: 0.5 });
  expect(asked.some((a) => a.includes('/result'))).toBe(false);
  expect(p.containers[1].annotations).toBeUndefined();
});

test('a run that is already running is not started twice', async () => {
  const { asked, work } = make({}, never);
  work.run('acme.tally', 'n');
  work.run('acme.tally', 'n');
  await Promise.resolve();
  expect(asked.filter((a) => a.startsWith('GET /load'))).toHaveLength(1);
});

test('stop ends the polling of a run', async () => {
  const { asked, work } = make({ statuses: [{ state: 'running', progress: 0.1 }] }, (self) => self.stop());
  await work.run('acme.tally', 'n');
  expect(asked.filter((a) => a === 'GET /jobs/j1')).toHaveLength(1);
});

test('a document lands on the drawn nodes it names and leaves the namespace of another run alone', async () => {
  const p = projection();
  p.elements[0].annotations = { 'acme.other': { k: 1 } };
  const lazy = createLazy({ door: DOOR, projection: p, fetch: door().fetch });
  lazy.land(DOCUMENT);
  expect(p.elements[0].annotations).toEqual({ 'acme.other': { k: 1 }, 'acme.tally': { size: 1 } });
  expect(p.containers[0].annotations).toBeUndefined();
});

beforeEach(() => vi.stubGlobal('document', fakeDocument()));
afterEach(() => vi.unstubAllGlobals());

const THEME = { severities: {}, palette: { element: '#0' } };
const panelOver = (work) => {
  const root = new FakeElement('div');
  const panel = createPanel({ root, projection: projection(), unitNames: ['b.py'], t: translator('en'), theme: THEME, consistent: { ok: true }, work, onSelect: () => {}, onFold: () => {} });
  return { root, panel };
};
const stub = (entry) => ({ offered: () => OFFER, entry: () => entry, run: vi.fn(), cancel: vi.fn() });
const rows = (root) => root.withAttr('data-egraph-annotator');

test('a selected node offers each annotator, and the action runs it on the subtree', () => {
  const work = stub(undefined);
  const { root, panel } = panelOver(work);
  panel.show({ type: 'container', index: 1 });
  expect(rows(root).map((r) => r.attrs['data-egraph-annotator'])).toEqual(['acme.tally']);
  const [button] = root.all((e) => e.tag === 'button' && e.attrs['data-egraph-action'] === 'run');
  button.listeners.click[0]();
  expect(work.run).toHaveBeenCalledWith('acme.tally', 'n');
});

test('a run in progress shows its node count, a progress bar and a cancel', () => {
  const work = stub({ state: 'running', progress: 0.4, nodes: 3 });
  const { root, panel } = panelOver(work);
  panel.show({ type: 'container', index: 1 });
  const [row] = rows(root);
  expect(row.attrs['data-state']).toBe('running');
  expect(row.textContent).toContain('3 nodes');
  expect(row.all((e) => e.tag === 'progress')[0].attrs.value).toBe('0.4');
  const cancel = row.all((e) => e.attrs['data-egraph-action'] === 'cancel')[0];
  cancel.listeners.click[0]();
  expect(work.cancel).toHaveBeenCalledWith('acme.tally', 'n');
});

test('a failed run says why, as text', () => {
  const { root, panel } = panelOver(stub({ state: 'failed', progress: 0, nodes: 3, message: '<b>boom</b>' }));
  panel.show({ type: 'container', index: 1 });
  expect(rows(root)[0].textContent).toContain('<b>boom</b>');
  expect(rows(root)[0].all((e) => e.tag === 'b')).toHaveLength(1);
});

test('refreshing redraws the work of the shown node without redrawing the panel', () => {
  const work = stub({ state: 'running', progress: 0.1, nodes: 3 });
  const { root, panel } = panelOver(work);
  panel.show({ type: 'container', index: 1 });
  root.scrollTop = 50;
  work.entry = () => ({ state: 'done', progress: 1, nodes: 3 });
  panel.refresh();
  expect(rows(root)[0].attrs['data-state']).toBe('done');
  expect(root.scrollTop).toBe(50);
});

test('without annotators the panel offers no work', () => {
  const { root, panel } = panelOver({ ...stub(undefined), offered: () => ({ annotators: [], jobs: false }) });
  panel.show({ type: 'container', index: 1 });
  expect(rows(root)).toEqual([]);
});
