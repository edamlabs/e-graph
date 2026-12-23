// The whole path on real code: `egraph scan` reads a downloaded repository, `egraph project` projects its graph, and
// the viewer draws both the projection and the graph itself (through the wasm core). The scan's view cuts at depth 1,
// so the projection is Archify's module level; the same graph with no limit is the deep one, every directory drawn.
// The documents live under the demo's git-ignored data directory for the length of the run and are removed by it.
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';
import { measure, open, state } from './support.mjs';

const HOME = fileURLToPath(new URL('../../', import.meta.url));
const CLI = join(HOME, 'target/release/egraph');
const OUT = 'renderer/demo/data/engine';
const SCANNED = JSON.parse(readFileSync(new URL('../resources/domains/code/repos.json', import.meta.url), 'utf8')).repos.filter((r) => r.engine);
const FIRST_DRAW = { direction: 'upper', threshold: 3000 };

const egraph = (...args) => {
  const run = spawnSync(CLI, args, { encoding: 'utf8' });
  expect(run.status, `egraph ${args[0]}: ${run.stderr}`).toBe(0);
};

test.describe('a repository scanned by our engine is projected and drawn', { tag: '@integrity' }, () => {
  test.describe.configure({ mode: 'serial' });
  test.afterAll(() => rmSync(join(HOME, OUT), { recursive: true, force: true }));

  for (const repo of SCANNED) {
    const dir = join(OUT, repo.name);
    const url = (file) => `/${dir}/${file}`;
    const read = (file) => JSON.parse(readFileSync(join(HOME, dir, file), 'utf8'));

    test(`${repo.name} @ ${repo.commit.slice(0, 7)}: scan and project`, () => {
      const src = join(HOME, 'tests/resources/domains/code/repos', repo.name, repo.scope ?? '');
      expect(existsSync(src), `${src} is missing: run make fetch`).toBe(true);
      mkdirSync(join(HOME, dir), { recursive: true });
      egraph('scan', src, '--language', repo.extensions ?? repo.language, '--out', join(HOME, dir));
      egraph('project', '--graph', join(HOME, dir, 'graph.json'), '--view', join(HOME, dir, 'view.json'), '--out', join(HOME, dir, 'projection.json'));
      const [graph, projection] = [read('graph.json'), read('projection.json')];
      expect(graph.nodes.length).toBeGreaterThan(0);
      expect(projection.elements.length).toBe(graph.nodes.filter((n) => n.label === 'Function').length);
      expect(projection.units.length).toBe(graph.nodes.filter((n) => n.label === 'File').length);
      expect(projection.signals.length).toBe(graph.signals.length);
    });

    test(`${repo.name}: what Archify draws, ours draws`, () => {
      const fixture = join(HOME, 'tests/resources/domains/code/archify', repo.name);
      test.skip(!existsSync(join(fixture, 'projection.json')), 'no Archify reference for this repository');
      const theirs = JSON.parse(readFileSync(join(fixture, 'projection.json'), 'utf8'));
      const ours = read('projection.json');
      const count = (p) => Object.fromEntries(['containers', 'units', 'elements', 'links', 'threads', 'signals'].map((k) => [k, p[k]?.length ?? 0]));
      expect(read('view.json').limits).toEqual({ maxDepth: 1 });
      expect(count(ours)).toEqual(count(theirs));
      const ids = (graph) => graph.signals.map((s) => `${s.id}|${s.kind}|${s.severity}`).sort();
      expect(ids(read('graph.json'))).toEqual(ids(JSON.parse(readFileSync(join(fixture, 'graph.json'), 'utf8'))));
    });

    test(`${repo.name}: the viewer draws the projection`, async ({ page }) => {
      const projection = read('projection.json');
      const t0 = Date.now();
      const { errors } = await open(page, { src: url('projection.json') });
      const ms = Date.now() - t0;
      const s = await state(page);
      expect(errors).toEqual([]);
      expect(s.egraphConsistent).toBe('true');
      expect(Number(s.egraphDrawn)).toBe(projection.elements.length);
      measure(`first draw · ${repo.name} (our engine)`, ms, 'ms', FIRST_DRAW);
      expect(ms).toBeLessThanOrEqual(FIRST_DRAW.threshold);
    });

    test(`${repo.name}: the panel lists the signals and a signal selects`, async ({ page }) => {
      const { signals } = read('projection.json');
      test.skip(signals.length === 0, 'no signals');
      await open(page, { src: url('projection.json') });
      await expect(page.locator('h5.egraph-h', { hasText: /signals/i }).locator('small')).toHaveText(String(Math.min(12, signals.length)));
      await page.locator('button.egraph-rel').first().click();
      await expect(page.locator('[data-egraph-selection]')).toHaveAttribute('data-egraph-selection', /^signal:\d+$/);
    });

    test(`${repo.name}: the graph projected with no limit is drawn consistently, directories included`, async ({ page }) => {
      const { limits, ...view } = read('view.json');
      writeFileSync(join(HOME, dir, 'view.deep.json'), JSON.stringify(view));
      egraph('project', '--graph', join(HOME, dir, 'graph.json'), '--view', join(HOME, dir, 'view.deep.json'), '--out', join(HOME, dir, 'deep.json'));
      const [graph, deep, shallow] = [read('graph.json'), read('deep.json'), read('projection.json')];
      const count = (label) => graph.nodes.filter((n) => n.label === label).length;
      test.info().annotations.push({ type: 'deep', description: `${deep.containers.length} containers (${count('Module')} modules, ${count('Directory')} directories) against ${shallow.containers.length} at depth 1` });
      expect(deep.units.length).toBe(shallow.units.length);
      expect(deep.elements.length).toBe(shallow.elements.length);
      expect(deep.containers.length).toBeLessThanOrEqual(count('Module') + count('Directory'));
      const { errors } = await open(page, { src: url('deep.json') });
      const s = await state(page);
      expect(errors).toEqual([]);
      expect(s.egraphConsistent).toBe('true');
      expect(Number(s.egraphDrawn)).toBe(deep.elements.length);
    });

    test(`${repo.name}: the viewer parses the graph and projects it in the wasm core`, async ({ page }) => {
      const { errors } = await open(page, { graph: url('graph.json'), depth: 64 });
      const s = await state(page);
      expect(errors).toEqual([]);
      expect(s.egraphConsistent).toBe('true');
      expect(Number(s.egraphDrawn)).toBeGreaterThan(0);
      await expect(page.locator('nav span').last()).toContainText('containers');
    });
  }
});
