// Intrinsics draw with the projection; extrinsic layers come later, from a live `egraph serve`: on selection, or ahead of
// time under a configured parent. Two doors: our own core crate scanned (traits, no annotations), and the annotated
// contract seen through the plain view (annotations, none preloaded).
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, rmSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';
import { state } from './support.mjs';

const HOME = fileURLToPath(new URL('../../', import.meta.url));
const CLI = join(HOME, 'target/release/egraph');
const CONTRACTS = join(HOME, 'tests/resources/contracts');
const WORK = join(HOME, 'renderer/demo/data/lazy');
const doors = [];

/** A live door over `graph` through `view`: its URL once it prints where it listens. Killed by its own handle after all. */
const serve = async (graph, view) => {
  const child = spawn(CLI, ['serve', '--graph', graph, '--view', view, '--port', '0'], { stdio: ['ignore', 'pipe', 'inherit'] });
  doors.push(child);
  const [line] = await createInterface({ input: child.stdout })[Symbol.asyncIterator]().next().then(({ value }) => [value]);
  return line.replace('listening ', '');
};

/** The demo on a door, with subtrees preloaded under `under`; the page errors it collects. */
const through = async (page, door, under = []) => {
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto(`/renderer/demo/index.html?${new URLSearchParams({ door, ...(under.length && { under: under.join(',') }) })}`);
  await expect(page.locator('[data-egraph-consistent]')).toHaveAttribute('data-egraph-consistent', /true|false/, { timeout: 45_000 });
  return { errors };
};

const projection = (page) => page.evaluate(async () => (await fetch(new URLSearchParams(location.search).get('door') + '/projection')).json());
const cell = (page, ns, key, col = 'own') => page.locator(`.egraph-side table[data-ns="${ns}"] tr[data-key="${key}"] td[data-col="${col}"]`);
const lazy = (page) => page.locator('[data-egraph-lazy]');

let coreDoor;
let annotatedDoor;
let deadDoor;

test.describe('intrinsics at once, extrinsics on demand', { tag: '@interaction' }, () => {
  test.beforeAll(async () => {
    rmSync(WORK, { recursive: true, force: true });
    mkdirSync(WORK, { recursive: true });
    const scanned = spawnSync(CLI, ['scan', join(HOME, 'crates/core'), '--language', 'rs', '--out', join(WORK, 'core')], { encoding: 'utf8' });
    expect(scanned.status, scanned.stderr).toBe(0);
    [coreDoor, annotatedDoor, deadDoor] = await Promise.all([
      serve(join(WORK, 'core/graph.json'), join(WORK, 'core/view.json')),
      serve(join(CONTRACTS, 'annotated/graph.json'), join(CONTRACTS, 'view.json')),
      serve(join(CONTRACTS, 'annotated/graph.json'), join(CONTRACTS, 'view.json')),
    ]);
    doors.at(-1).kill();
  });
  test.afterAll(() => {
    doors.forEach((child) => child.kill());
    rmSync(WORK, { recursive: true, force: true });
  });

  test('a function shows its traits in the panel without asking anyone', async ({ page }) => {
    const { errors } = await through(page, coreDoor);
    const p = await projection(page);
    const index = p.elements.findIndex((e) => e.traits?.kind === 'method');
    expect(index).toBeGreaterThanOrEqual(0);
    await page.evaluate((i) => window.egraph.select({ type: 'element', index: i }), index);
    await expect(cell(page, 'code', 'kind')).toHaveText('method');
    await expect(cell(page, 'code', 'owner')).toHaveText(p.elements[index].traits.owner);
    await page.screenshot({ path: join(HOME, '.ergon/reports/acceptance/lazy-traits.png') });
    expect(errors).toEqual([]);
  });

  test('a container shows the roll-up of its traits', async ({ page }) => {
    await through(page, coreDoor);
    const p = await projection(page);
    const index = p.containers.findIndex((c) => c.traitRollup?.visibility);
    await page.evaluate((i) => window.egraph.select({ type: 'container', index: i }), index);
    await expect(cell(page, 'code', 'visibility', 'rollup')).toHaveText(p.containers[index].traitRollup.visibility.join(', '));
  });

  test('the filter selects by a trait from the first draw', async ({ page }) => {
    await through(page, coreDoor);
    await expect(page.locator('.egraph-ann-key option', { hasText: 'code · kind' })).toHaveCount(1);
    const all = Number((await state(page)).egraphLit);
    await page.evaluate(() => window.egraph.setFilter({ annotation: { namespace: 'code', key: 'visibility', value: 'public' }, mode: 'hide' }));
    const lit = Number((await state(page)).egraphLit);
    expect(lit).toBeGreaterThan(0);
    expect(lit).toBeLessThan(all);
  });

  test('a click asks the door for the node and its layers appear in the panel', async ({ page }) => {
    const asked = [];
    page.on('request', (r) => r.url().includes('/annotations?') && asked.push(r.url()));
    await through(page, annotatedDoor);
    const p = await projection(page);
    expect(p.namespaces ?? []).toEqual([]);
    const index = p.elements.findIndex((e) => e.id === 'fn-connect');
    await page.evaluate((i) => window.egraph.select({ type: 'element', index: i }), index);
    await expect(lazy(page)).toHaveAttribute('data-egraph-lazy', 'ready');
    await expect(cell(page, 'acme.risk', 'score')).toHaveText('9');
    await page.evaluate(() => window.egraph.select(null));
    await page.evaluate((i) => window.egraph.select({ type: 'element', index: i }), index);
    await expect(cell(page, 'acme.risk', 'score')).toHaveText('9');
    expect(asked).toHaveLength(1);
    await page.screenshot({ path: join(HOME, '.ergon/reports/acceptance/lazy-click.png') });
  });

  test('a container brings its roll-up on click', async ({ page }) => {
    await through(page, annotatedDoor);
    const p = await projection(page);
    const index = p.containers.findIndex((c) => c.id === 'm-core');
    await page.evaluate((i) => window.egraph.select({ type: 'container', index: i }), index);
    await expect(cell(page, 'acme.risk', 'score', 'rollup')).toHaveText('9');
  });

  test('under a configured parent everything is there before any click, and the filter offers it', async ({ page }) => {
    const asked = [];
    page.on('request', (r) => r.url().includes('/annotations?') && asked.push(r.url()));
    await through(page, annotatedDoor, ['m-core']);
    await expect(lazy(page)).toHaveAttribute('data-egraph-lazy', 'ready');
    await expect(page.locator('.egraph-ann-key option', { hasText: 'acme.risk · score' })).toHaveCount(1);
    const p = await projection(page);
    const index = p.units.findIndex((u) => u.id === 'f-db');
    await page.evaluate((i) => window.egraph.select({ type: 'unit', index: i }), index);
    await expect(cell(page, 'acme.tags', 'labels')).toHaveText('db, core');
    expect(asked).toEqual([expect.stringContaining('node=m-core&depth=subtree')]);
  });

  test('a door that does not answer leaves the drawing whole and says so', async ({ page }) => {
    await through(page, annotatedDoor);
    const p = await projection(page);
    await page.evaluate(() => window.egraph.dispose());
    await page.evaluate(
      async ([projection, door]) => {
        const { createRenderer } = await import('/renderer/src/index.js');
        window.egraph = createRenderer(document.getElementById('egraph-host'), projection, { door });
      },
      [p, deadDoor],
    );
    await page.evaluate(() => window.egraph.select({ type: 'element', index: 0 }));
    await expect(lazy(page)).toHaveAttribute('data-egraph-lazy', 'failed');
    expect(Number((await state(page)).egraphDrawn)).toBeGreaterThan(0);
  });
});
