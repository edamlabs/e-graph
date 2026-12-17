// The whole path on real code: `egraph scan` reads a downloaded repository, `egraph project` projects its graph, and
// the viewer draws both the projection and the graph itself (through the wasm core). The documents live under the
// demo's git-ignored data directory for the length of the run and are removed by it.
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';
import { measure, open, state } from './support.mjs';

const HOME = fileURLToPath(new URL('../../', import.meta.url));
const CLI = join(HOME, 'target/release/egraph');
const OUT = 'renderer/demo/data/engine';
const SCANNED = JSON.parse(readFileSync(new URL('./repos.json', import.meta.url), 'utf8')).repos.filter((r) => r.engine);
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
      const src = join(HOME, 'tests/resources/repos', repo.name, repo.scope ?? '');
      expect(existsSync(src), `${src} is missing: run make fetch`).toBe(true);
      mkdirSync(join(HOME, dir), { recursive: true });
      egraph('scan', src, '--language', repo.extensions ?? repo.language, '--out', join(HOME, dir));
      egraph('project', '--graph', join(HOME, dir, 'graph.json'), '--view', join(HOME, dir, 'view.json'), '--out', join(HOME, dir, 'projection.json'));
      const [graph, projection] = [read('graph.json'), read('projection.json')];
      expect(graph.nodes.length).toBeGreaterThan(0);
      expect(projection.elements.length).toBe(graph.nodes.filter((n) => n.label === 'Function').length);
      expect(projection.units.length).toBe(graph.nodes.filter((n) => n.label === 'File').length);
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
