// Phase 4, decoupling proven: a tree of folders, read by the filesystem domain, is drawn by the same renderer under its
// own theme — the root folder the trunk, height the depth, a flower per file — and a synthetic nested case with
// relations draws under `dependency-layers` and under `containment` alike.
import { spawnSync } from 'node:child_process';
import { mkdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';
import { open, state } from './support.mjs';

const HOME = fileURLToPath(new URL('../../', import.meta.url));
const CLI = join(HOME, 'target/release/egraph');
const FIXTURE = 'tests/resources/domains/filesystem';
const OUT = 'renderer/demo/data/filesystem';
const NESTED = '/tests/resources/nested';
const FILES = 7;
const MOSS_ELEMENT = 'rgb(227, 242, 223)';

const egraph = (...args) => {
  const run = spawnSync(CLI, args, { cwd: HOME, encoding: 'utf8' });
  expect(run.status, `egraph ${args[0]}: ${run.stderr}`).toBe(0);
};

/** The projection at `url` laid out by the renderer's own layout: the trunk, each container's depth, rank and height. */
const placed = (page, url) =>
  page.evaluate(async (src) => {
    const { layout } = await import('/renderer/src/layout/index.js');
    const { DEFAULT_CONFIG } = await import('/renderer/src/config.js');
    const projection = await (await fetch(src)).json();
    const laid = layout(projection, DEFAULT_CONFIG);
    return {
      trunk: projection.containers[laid.trunk]?.id ?? null,
      rows: projection.containers.map((c, i) => ({ id: c.id, depth: c.depth, rank: c.rank, y: laid.nodes[i]?.y ?? null })),
      units: projection.units.length,
      flowers: laid.unitCenter.filter(Boolean).length,
      theme: projection.theme?.name ?? null,
    };
  }, url);

test.describe('a folder tree is drawn as a tree', { tag: '@integrity' }, () => {
  test.describe.configure({ mode: 'serial' });

  test.beforeAll(() => {
    [['plain'], ['hidden', '--hidden']].forEach(([name, ...flags]) => {
      const dir = join(OUT, name);
      mkdirSync(join(HOME, dir), { recursive: true });
      egraph('scan', FIXTURE, '--domain', 'filesystem', ...flags, '--out', dir);
      egraph('project', '--graph', join(dir, 'graph.json'), '--view', join(dir, 'view.json'), '--out', join(dir, 'projection.json'));
    });
  });
  test.afterAll(() => rmSync(join(HOME, OUT), { recursive: true, force: true }));

  test('the root folder is the trunk, height is depth and each file is a flower', async ({ page }) => {
    const src = `/${OUT}/plain/projection.json`;
    await page.emulateMedia({ reducedMotion: 'reduce' });
    const { errors } = await open(page, { src });
    expect(errors).toEqual([]);
    const s = await state(page);
    expect(s.egraphConsistent).toBe('true');
    const laid = await placed(page, src);
    expect(laid.trunk).toBe('dir:');
    expect(laid.rows.every((row) => row.rank === row.depth)).toBe(true);
    const higher = laid.rows.flatMap((a) => laid.rows.filter((b) => a.rank < b.rank).map((b) => a.y < b.y));
    expect(higher.length).toBeGreaterThan(0);
    expect(higher.every(Boolean)).toBe(true);
    expect([laid.units, laid.flowers]).toEqual([FILES, FILES]);
    expect(laid.theme).toBe('moss');
    await expect(page.locator('.egraph-legend i').first()).toHaveCSS('background-color', MOSS_ELEMENT);
    await page.screenshot({ path: join(HOME, '.ergon/reports/acceptance/filesystem.png') });
  });

  test('hidden entries are drawn only when the scan asked for them', async ({ page }) => {
    const src = `/${OUT}/hidden/projection.json`;
    const { errors } = await open(page, { src });
    expect(errors).toEqual([]);
    expect((await state(page)).egraphConsistent).toBe('true');
    const laid = await placed(page, src);
    expect([laid.units, laid.flowers]).toEqual([FILES + 1, FILES + 1]);
    expect(laid.rows.map((row) => row.id)).toContain('dir:.config');
  });

  test('the graph itself is drawn through the wasm core', async ({ page }) => {
    const { errors } = await open(page, { graph: `/${OUT}/plain/graph.json`, depth: 8 });
    expect(errors).toEqual([]);
    expect((await state(page)).egraphConsistent).toBe('true');
  });
});

test.describe('a synthetic nested case draws under both strategies', { tag: '@integrity' }, () => {
  for (const strategy of ['layers', 'containment']) {
    test(strategy, async ({ page }) => {
      const { errors } = await open(page, { graph: `${NESTED}/graph.json`, view: `${NESTED}/${strategy}.json`, depth: 8 });
      expect(errors).toEqual([]);
      expect((await state(page)).egraphConsistent).toBe('true');
    });
  }
});
