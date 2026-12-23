// The annotator door on a real repository (gin): probes in Python over stdio plug into the scan, run as jobs, fail and hang.
// Every claim is about the CLI's bytes, then one case draws the annotated projection and finds a probe's value in the panel.
// The probes (tests/resources/annotators) are the only annotators there are: e-graph holds no analysis of its own.
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';
import { open } from './support.mjs';

const HOME = fileURLToPath(new URL('../../', import.meta.url));
const CLI = join(HOME, 'target/release/egraph');
const PROBES = join(HOME, 'tests/resources/annotators');
const GIN = join(process.env.EGRAPH_REPOS ?? join(HOME, 'tests/resources/domains/code/repos'), 'gin');
const DEMO = 'renderer/demo/data/annotators';
const WORK = join(HOME, DEMO);
const TAG = `acc${process.pid}`;
const NOISE = ['namespaces', 'annotations', 'annotationErrors'];

const egraph = (args, env = {}) => spawnSync(CLI, args, { encoding: 'utf8', env: { ...process.env, ...env } });
const ok = (run) => (expect(run.status, run.stderr).toBe(0), run.stdout);
const bytes = (name) => readFileSync(join(WORK, name, 'graph.json'));
const json = (...path) => JSON.parse(readFileSync(join(WORK, ...path), 'utf8'));
const stripped = (graph) => Object.fromEntries(Object.entries(graph).filter(([key]) => !NOISE.includes(key)));
const ids = (stdout) => stdout.trim().split('\n').filter(Boolean).map((line) => JSON.parse(line).id);
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** The ids of processes whose command line carries `needle`: a probe the test started and that is still there. */
const alive = (needle) =>
  readdirSync('/proc')
    .filter((entry) => /^\d+$/.test(entry))
    .filter((pid) => {
      try {
        return readFileSync(`/proc/${pid}/cmdline`, 'utf8').includes(needle) && !/^\d+ \(.*\) Z/.test(readFileSync(`/proc/${pid}/stat`, 'utf8'));
      } catch {
        return false;
      }
    });

/** An annotators.toml: each entry a probe with its extra arguments (the tag always last) and optional timeout. */
const annotators = (name, entries, tag = TAG) => {
  const text = entries
    .map(({ file, args = [], timeout }) => {
      const command = ['python3', join(PROBES, file), ...args, tag].map((part) => JSON.stringify(part)).join(', ');
      return `[[annotator]]\ncommand = [${command}]\n${timeout ? `timeout_ms = ${timeout}\n` : ''}`;
    })
    .join('\n');
  const path = join(WORK, name);
  writeFileSync(path, text);
  return path;
};

const everything = [{ file: 'chars.py' }, { file: 'crash.py' }, { file: 'hang.py', timeout: 500 }, { file: 'slow.py', args: ['1.5'] }];

const scan = (out, config, env = {}) => {
  const started = Date.now();
  const stdout = ok(egraph(['scan', GIN, '--language', 'go', '--out', join(WORK, out), '--preload', '*', ...(config ? ['--annotators', config, '--jobs', join(WORK, 'jobs')] : [])], env));
  return { stdout, ms: Date.now() - started };
};

const until = async (what, fn, ms = 20_000) => {
  const limit = Date.now() + ms;
  for (;;) {
    const value = await fn();
    if (value) return value;
    if (Date.now() > limit) throw new Error(`timed out waiting for ${what}`);
    await sleep(50);
  }
};

const status = (id, dir = join(WORK, 'jobs')) => JSON.parse(ok(egraph(['jobs', 'status', id, '--dir', dir])));

test.describe('probes plug into a real scan through the door', { tag: '@integrity' }, () => {
  test.describe.configure({ mode: 'serial' });
  test.beforeAll(() => {
    expect(existsSync(GIN), `${GIN} is missing: run make fetch`).toBe(true);
    rmSync(WORK, { recursive: true, force: true });
    mkdirSync(WORK, { recursive: true });
  });
  test.afterAll(() => rmSync(WORK, { recursive: true, force: true }));

  test('every byte outside the annotations is the plain scan, and the job came back at once', async () => {
    scan('plain');
    const { stdout, ms } = scan('annotated', annotators('all.toml', everything));
    const [plain, annotated] = [json('plain', 'graph.json'), json('annotated', 'graph.json')];
    expect(stripped(annotated)).toEqual(stripped(plain));
    expect(readFileSync(join(WORK, 'plain', 'view.json'))).toEqual(readFileSync(join(WORK, 'annotated', 'view.json')));
    expect(annotated.namespaces.map((n) => n.name)).toEqual(['probe.chars', 'probe.crash', 'probe.hang']);
    const [job] = ids(stdout);
    expect(job).toMatch(/^[0-9a-f]{64}$/);
    expect(['queued', 'running']).toContain(status(job).state);
    test.info().annotations.push({ type: 'scan', description: `${ms} ms with a 1.5 s job and a 0.5 s hang` });
    await until('the job', () => status(job).state === 'done');
  });

  test('two runs, one thread or many, and a shuffled annotators.toml give the same bytes', async () => {
    const reference = bytes('annotated');
    const shuffled = [...everything].reverse();
    const runs = [
      ['again', annotators('all.toml', everything), {}],
      ['one-thread', annotators('all.toml', everything), { RAYON_NUM_THREADS: '1' }],
      ['many-threads', annotators('all.toml', everything), { RAYON_NUM_THREADS: '16' }],
      ['shuffled', annotators('shuffled.toml', shuffled), {}],
    ];
    for (const [out, config, env] of runs) {
      scan(out, config, env);
      expect(bytes(out).equals(reference), `${out} differs`).toBe(true);
    }
    expect(alive(TAG).length, 'a probe outlived its scan').toBe(0);
  });

  test('a crashing and a hanging probe are records; the scan completed and left no process', () => {
    const graph = json('annotated', 'graph.json');
    const records = graph.annotationErrors.map((e) => [e.namespace, e.kind]);
    expect(records).toEqual([['probe.crash', 'error'], ['probe.hang', 'timeout']]);
    expect(Object.values(graph.annotations.nodes).every((layers) => 'probe.chars' in layers)).toBe(true);
    expect(Object.keys(graph.annotations.nodes).length).toBe(graph.nodes.length);
  });

  test('the job ends done, its document merges with egraph annotate, and the same job is one job', async () => {
    const [job] = ids(scan('annotated', annotators('all.toml', everything)).stdout);
    expect(status(job).state).toBe('done');
    const document = join(WORK, 'slow.json');
    writeFileSync(document, ok(egraph(['jobs', 'result', job, '--dir', join(WORK, 'jobs')])));
    ok(egraph(['annotate', '--graph', join(WORK, 'annotated/graph.json'), '--doc', document, '--out', join(WORK, 'merged.json')]));
    const merged = json('merged.json');
    expect(merged.annotations.graph['probe.slow'].nodes).toBe(merged.nodes.length);
    expect(readdirSync(join(WORK, 'jobs', 'jobs'))).toEqual([job]);
  });

  test('cancel on a sleeping job leaves it cancelled and no process alive', async () => {
    const tag = `${TAG}cancel`;
    const config = annotators('sleep.toml', [{ file: 'slow.py', args: ['58.5'] }], tag);
    const dir = join(WORK, 'cancel');
    scan('cancel');
    const [job] = ids(ok(egraph(['jobs', 'submit', '--graph', join(WORK, 'cancel/graph.json'), '--annotators', config, '--dir', dir])));
    await until('the worker', () => status(job, dir).state === 'running');
    await until('the probe', () => alive(tag).length >= 1);
    const { pid } = status(job, dir);
    const cancelled = JSON.parse(ok(egraph(['jobs', 'cancel', job, '--dir', dir])));
    expect(cancelled.state).toBe('cancelled');
    await until('nothing alive', () => alive(tag).length === 0 && alive(`work\u0000${job}`).length === 0, 5000);
    expect(alive('').includes(String(pid)), 'the worker is gone').toBe(false);
    expect(status(job, dir).state).toBe('cancelled');
  });

  test('the projection of the annotated graph rolls the probe up', () => {
    ok(egraph(['project', '--graph', join(WORK, 'annotated/graph.json'), '--view', join(WORK, 'annotated/view.json'), '--out', join(WORK, 'annotated/projection.json')]));
    const [graph, projection] = [json('annotated', 'graph.json'), json('annotated', 'projection.json')];
    expect(projection.namespaces.map((n) => n.name)).toContain('probe.chars');
    const own = (id) => graph.annotations.nodes[id]?.['probe.chars']?.chars ?? 0;
    const parent = new Map(graph.nodes.map((n) => [n.id, n.parent]));
    const below = (root) => graph.nodes.filter((n) => { for (let at = n.id; at; at = parent.get(at)) if (at === root) return true; return false; });
    const container = projection.containers.find((c) => c.rollup?.['probe.chars']);
    expect(container).toBeTruthy();
    expect(container.rollup['probe.chars'].chars).toBe(below(container.id).reduce((sum, n) => sum + own(n.id), 0));
  });

  test('the viewer shows the probe value of a container in its panel', async ({ page }) => {
    const projection = json('annotated', 'projection.json');
    const index = projection.containers.findIndex((c) => c.rollup?.['probe.chars']);
    const { errors } = await open(page, { src: `/${DEMO}/annotated/projection.json` });
    await expect(page.locator('.egraph-err[data-kind="timeout"]')).toContainText('no answer within 500 ms');
    await page.evaluate((at) => window.egraph.select({ type: 'container', index: at }), index);
    mkdirSync(join(HOME, '.ergon/reports/acceptance'), { recursive: true });
    await page.screenshot({ path: join(HOME, '.ergon/reports/acceptance/annotators-panel.png') });
    const cell = page.locator('[data-ns="probe.chars"] [data-key="chars"] [data-col="rollup"]');
    await expect(cell).toHaveText(String(projection.containers[index].rollup['probe.chars'].chars));
    expect(errors).toEqual([]);
  });
});
