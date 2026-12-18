// The viewer asks for work over a subtree: from a selected node's panel an annotator runs as a job on a live
// `egraph serve --annotators --jobs`, progress shows, and what it leaves is drawn where the lazy layers are. The probe is
// the cascade tally (`size` = 1 + the sizes of the node's children), so the top of a subtree holds the node count of it.
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';

const HOME = fileURLToPath(new URL('../../', import.meta.url));
const CLI = join(HOME, 'target/release/egraph');
const TALLY = join(HOME, 'tests/resources/annotators/tally.py');
const WORK = join(HOME, 'renderer/demo/data/work', String(process.pid));
const TOP = 'module:pkg';
const NS = 'probe.tally';
const doors = [];

/** A live door over the scanned tree with the tally probe asleep `nap` seconds per call; its URL once it says where it listens. */
const serve = async (name, nap) => {
  writeFileSync(join(WORK, `${name}.toml`), `[[annotator]]\ncommand = ["python3", ${JSON.stringify(TALLY)}, "${nap}"]\n\n[tuning]\nbatch = 1\n`);
  const args = ['serve', '--port', '0', '--graph', join(WORK, 'out/graph.json'), '--view', join(WORK, 'out/view.json'), '--root', join(WORK, 'tree'), '--annotators', join(WORK, `${name}.toml`), '--jobs', join(WORK, `${name}-jobs`)];
  const child = spawn(CLI, args, { stdio: ['ignore', 'pipe', 'inherit'] });
  doors.push(child);
  const { value } = await createInterface({ input: child.stdout })[Symbol.asyncIterator]().next();
  return value.replace('listening ', '');
};

const through = async (page, door) => {
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto(`/renderer/demo/index.html?${new URLSearchParams({ door })}`);
  await expect(page.locator('[data-egraph-consistent]')).toHaveAttribute('data-egraph-consistent', /true|false/, { timeout: 45_000 });
  return { errors };
};

const selectTop = async (page, door) => {
  const p = await page.evaluate(async () => (await fetch(new URLSearchParams(location.search).get('door') + '/projection')).json());
  const index = p.containers.findIndex((c) => c.id === TOP);
  expect(index).toBeGreaterThanOrEqual(0);
  await page.evaluate((i) => window.egraph.select({ type: 'container', index: i }), index);
  return index;
};

const job = (page) => page.locator('[data-egraph-job]');
const action = (page, name) => page.locator(`.egraph-side [data-egraph-annotator="${NS}"] [data-egraph-action="${name}"]`);
const cell = (page, col) => page.locator(`.egraph-side table[data-ns="${NS}"] tr[data-key="size"] td[data-col="${col}"]`);

let fast;
let slow;

test.describe('work over a subtree, asked from the panel', { tag: '@interaction' }, () => {
  test.beforeAll(async () => {
    rmSync(WORK, { recursive: true, force: true });
    mkdirSync(join(WORK, 'tree/pkg'), { recursive: true });
    writeFileSync(join(WORK, 'tree/pkg/a.py'), 'import pkg.b\n\ndef one():\n    return 1\n');
    writeFileSync(join(WORK, 'tree/pkg/b.py'), 'def two():\n    return 2\n\ndef three():\n    return 3\n');
    const scanned = spawnSync(CLI, ['scan', join(WORK, 'tree'), '--language', 'py', '--out', join(WORK, 'out')], { encoding: 'utf8' });
    expect(scanned.status, scanned.stderr).toBe(0);
    [fast, slow] = await Promise.all([serve('fast', '0'), serve('slow', '1')]);
  });
  test.afterAll(() => {
    doors.forEach((child) => child.kill());
    rmSync(WORK, { recursive: true, force: true });
  });

  test('a subtree runs as a job, shows its progress, and its value is the node count /load gave', async ({ page }) => {
    const asked = [];
    page.on('request', (r) => /\/(load|annotate|jobs)/.test(r.url()) && asked.push(`${r.method()} ${new URL(r.url()).pathname}`));
    const { errors } = await through(page, fast);
    await selectTop(page, fast);
    await expect(action(page, 'run')).toHaveCount(1);
    await action(page, 'run').click();
    await expect(job(page)).toHaveAttribute('data-egraph-job', 'done');
    const { nodes } = await page.evaluate(async (door) => (await fetch(`${door}/load?node=module:pkg&depth=subtree`)).json(), fast);
    await expect(page.locator(`.egraph-side [data-egraph-annotator="${NS}"]`)).toContainText(`${nodes} nodes`);
    await expect(cell(page, 'own')).toHaveText(String(nodes));
    expect(asked.slice(0, 3).map((a) => a.replace(/\/jobs\/.*/, '/jobs'))).toEqual(['GET /load', 'POST /annotate', 'GET /jobs']);
    await expect(page.locator('.egraph-ann-key option', { hasText: `${NS} · size` })).toHaveCount(1);
    await page.screenshot({ path: join(HOME, '.ergon/reports/acceptance/work-done.png') });
    expect(errors).toEqual([]);
  });

  test('a slow job shows a bar while it runs and cancel ends it cancelled', async ({ page }) => {
    await through(page, slow);
    await selectTop(page, slow);
    await action(page, 'run').click();
    await expect(job(page)).toHaveAttribute('data-egraph-job', 'running');
    await expect(page.locator(`.egraph-side [data-egraph-annotator="${NS}"] progress`)).toHaveCount(1);
    await page.screenshot({ path: join(HOME, '.ergon/reports/acceptance/work-running.png') });
    await action(page, 'cancel').click();
    await expect(job(page)).toHaveAttribute('data-egraph-job', 'cancelled');
    await expect(cell(page, 'own')).toHaveCount(0);
    await expect(action(page, 'run')).toBeEnabled();
  });

  test('a door that keeps no jobs says so in the panel', async ({ page }) => {
    const bare = await (async () => {
      const child = spawn(CLI, ['serve', '--port', '0', '--graph', join(WORK, 'out/graph.json'), '--view', join(WORK, 'out/view.json'), '--annotators', join(WORK, 'fast.toml')], { stdio: ['ignore', 'pipe', 'inherit'] });
      doors.push(child);
      const { value } = await createInterface({ input: child.stdout })[Symbol.asyncIterator]().next();
      return value.replace('listening ', '');
    })();
    await through(page, bare);
    await selectTop(page, bare);
    await action(page, 'run').click();
    await expect(job(page)).toHaveAttribute('data-egraph-job', 'failed');
    await expect(page.locator(`.egraph-side [data-egraph-annotator="${NS}"] .egraph-err`)).not.toBeEmpty();
  });
});
