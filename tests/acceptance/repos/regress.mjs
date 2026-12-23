// Regression over the real repositories of tests/resources/domains/code/repos.json: rerun the pinned analyser where the
// fixture can be regenerated, check every committed file still comes out byte for byte, and time each stage.
// Records land in .ergon/reports/repos/<stamp>/ (report.md, ledger.jsonl). Usage: regress.mjs [name …]
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { documents, ROOT } from '../../resources/domains/code/convert/archify.mjs';
import { load } from '../oracle/oracle.mjs';
import { CHECKOUTS, HOME, REGISTRY, checkout, git } from '../../resources/domains/code/fetch.mjs';
import { parity } from './parity.mjs';
import { resolveConfig } from '../../../renderer/src/config.js';
import { layout } from '../../../renderer/src/layout/index.js';
import { buildParticles } from '../../../renderer/src/particles/index.js';
import { resolveTheme } from '../../../renderer/src/themes/index.js';

const REPORTS = join(HOME, '.ergon/reports/repos');
const CLI = join(HOME, 'target/release/egraph');

const timed = (fn) => {
  const t = performance.now();
  const value = fn();
  return [value, performance.now() - t];
};
const best = (n, fn) => Math.min(...Array.from({ length: n }, () => timed(fn)[1]));

/** The analyser at its pin: ARCHIFY_DIR when it sits on the pinned commit, else a checkout of its own. */
const analyser = () => {
  const { url, commit } = REGISTRY.analyser;
  const local = process.env.ARCHIFY_DIR;
  if (local && git(local, 'rev-parse', 'HEAD') === commit) return local;
  return checkout('_archify', url, commit);
};

/** Rerun the analyser on `repo` and rebuild its Atlas payload; returns the payload text and the stage times. */
const regenerate = (repo, archify) => {
  const src = checkout(repo.name, repo.url, repo.commit);
  const root = repo.scope ? join(src, repo.scope) : src;
  const work = mkdtempSync(join(tmpdir(), `egraph-${repo.name}-`));
  try {
    const [, analyse] = timed(() =>
      execFileSync('node', [join(archify, 'archify/bin/archify.mjs'), 'code-analysis', 'prepare', root, '--out', join(work, 'run'), '--locale', 'en', '--language', repo.language], { stdio: 'ignore', env: { ...process.env, NODE_OPTIONS: '--max-old-space-size=16384' } }),
    );
    const builder = readFileSync(join(archify, 'experiments/atlas-3d/build-data.mjs'), 'utf8').replace("'../../archify/modules/code-analysis/overlay/atlas.mjs'", JSON.stringify(join(archify, 'archify/modules/code-analysis/overlay/atlas.mjs')));
    writeFileSync(join(work, 'build-data.mjs'), builder);
    const [, build] = timed(() => execFileSync('node', [join(work, 'build-data.mjs'), join(work, 'run/analysis'), repo.name, repo.label ?? repo.name], { cwd: work, stdio: 'ignore' }));
    const text = readFileSync(join(work, `data-${repo.name}.js`), 'utf8');
    return { text, payload: load(join(work, `data-${repo.name}.js`)).atlas, analyse, build };
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
};

/** Our engine on the repository's checkout: its graph against the committed one, and its time. */
const scan = (repo) => {
  const src = checkout(repo.name, repo.url, repo.commit);
  const out = mkdtempSync(join(tmpdir(), `egraph-scan-${repo.name}-`));
  try {
    const args = ['scan', repo.scope ? join(src, repo.scope) : src, '--language', repo.extensions ?? repo.language, '--out', out, '--timing'];
    const ms = Math.min(...Array.from({ length: 3 }, () => Number(spawnSync(CLI, args).stderr.toString().match(/scan\s+([\d.]+)/)[1])));
    return { ms, ...parity(JSON.parse(readFileSync(join(out, 'graph.json'), 'utf8')), JSON.parse(readFileSync(join(ROOT, repo.name, 'graph.json'), 'utf8'))) };
  } finally {
    rmSync(out, { recursive: true, force: true });
  }
};

/** A new repository enters the fixtures: its Atlas payload and notice; `make oracle convert project` complete it. */
const adopt = (repo, archify) => {
  const dir = join(ROOT, repo.name);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'dataset.js'), regenerate(repo, archify).text);
  writeFileSync(join(dir, 'NOTICE'), `Test data: Archify's analysis (${REGISTRY.analyser.url} @ ${REGISTRY.analyser.commit},\ncode-analysis prepare --language ${repo.language}, experiments/atlas-3d/build-data.mjs) of ${repo.url.replace('https://github.com/', '')}${repo.scope ? ` (${repo.scope})` : ''} at\n${repo.commit} (${repo.licence}). Names, sizes, imports and findings only, no source text.\nSee THIRD_PARTY_NOTICES.md.\n`);
  return dir;
};

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

/** One repository: regenerated when it can be, then convert, core and renderer checked and timed. */
const run = (repo, archify) => {
  const dir = join(ROOT, repo.name);
  const committed = load(join(dir, 'dataset.js')).atlas;
  const row = { name: repo.name, commit: repo.commit, files: committed.files.length, modules: committed.modules.length, functions: committed.functions.length, checks: {} };
  if (repo.regenerate) {
    const fresh = regenerate(repo, archify);
    row.analyseMs = Math.round(fresh.analyse);
    row.buildMs = Math.round(fresh.build);
    row.checks.dataset = same(fresh.payload, committed);
  }
  if (repo.engine) {
    const ours = scan(repo);
    row.scanMs = Math.round(ours.ms);
    row.parity = ours.score;
    row.checks.engine = ours.ok;
    row.checks.tenfold = row.analyseMs === undefined || ours.ms * 10 <= row.analyseMs;
  }
  const docs = documents(repo.name);
  row.checks.graph = docs['graph.json'] === readFileSync(join(dir, 'graph.json'), 'utf8');
  row.checks.view = docs['view.json'] === readFileSync(join(dir, 'view.json'), 'utf8');
  row.convertMs = Math.round(best(3, () => documents(repo.name)));
  const out = join(mkdtempSync(join(tmpdir(), 'egraph-p-')), 'projection.json');
  const timing = Array.from({ length: 3 }, () =>
    Object.fromEntries(
      spawnSync(CLI, ['project', '--graph', join(dir, 'graph.json'), '--view', join(dir, 'view.json'), '--out', out, '--timing'])
        .stderr.toString()
        .trim()
        .split('\n')
        .map((l) => l.trim().split(/\s+/))
        .map(([k, v]) => [k, Number(v)]),
    ),
  );
  row.checks.projection = readFileSync(out, 'utf8') === readFileSync(join(dir, 'projection.json'), 'utf8');
  rmSync(dirname(out), { recursive: true, force: true });
  row.parseMs = Math.min(...timing.map((t) => t.parse));
  row.coreMs = Math.min(...timing.map((t) => t.core));
  const projection = JSON.parse(readFileSync(join(dir, 'projection.json'), 'utf8'));
  const config = resolveConfig();
  const theme = resolveTheme({ name: 'blossom' });
  row.layoutMs = Math.round(best(3, () => layout(projection, config)) * 10) / 10;
  const placed = layout(projection, config);
  row.particlesMs = Math.round(best(3, () => buildParticles(projection, placed, theme, config)));
  row.ok = Object.values(row.checks).every(Boolean);
  return row;
};

const report = (rows) => {
  const stamp = new Date().toISOString().replace(/[:.]/g, '-');
  const out = join(REPORTS, stamp);
  mkdirSync(out, { recursive: true });
  const cell = (v) => (v === undefined ? '—' : v);
  const md = [
    `# Real repositories — ${stamp}`,
    '',
    `Analyser ${REGISTRY.analyser.name} @ ${REGISTRY.analyser.commit.slice(0, 7)}. Times in ms, best of 3 for ours.`,
    '',
    '| Repo | Commit | Files | Modules | Functions | Analyse | Scan (ours) | Parity m·f·fn·imp·sig·nodes | Build | Convert | Parse | Core | Layout | Particles | Checks |',
    '|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|',
    ...rows.map((r) => `| ${r.name} | ${r.commit.slice(0, 7)} | ${r.files} | ${r.modules} | ${r.functions} | ${cell(r.analyseMs)} | ${cell(r.scanMs)} | ${r.parity ? Object.values(r.parity).map((v) => v.toFixed(3)).join(' · ') : '—'} | ${cell(r.buildMs)} | ${r.convertMs} | ${r.parseMs} | ${r.coreMs} | ${r.layoutMs} | ${r.particlesMs} | ${Object.entries(r.checks).map(([k, v]) => `${k} ${v ? '✓' : '✗'}`).join(', ')} |`),
    '',
  ].join('\n');
  writeFileSync(join(out, 'report.md'), md);
  writeFileSync(join(out, 'ledger.jsonl'), `${rows.map((r) => JSON.stringify({ stamp, ...r })).join('\n')}\n`);
  return join(out, 'report.md');
};

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const adopting = process.argv[2] === '--adopt';
  const wanted = process.argv.slice(adopting ? 3 : 2);
  const repos = REGISTRY.repos.filter((r) => r.dataset !== false && (wanted.length === 0 || wanted.includes(r.name)));
  if (adopting) {
    repos.filter((r) => r.regenerate).forEach((r) => process.stdout.write(`${adopt(r, analyser())}\n`));
    process.exit(0);
  }
  const archify = repos.some((r) => r.regenerate) ? analyser() : null;
  const rows = repos.map((r) => run(r, archify));
  process.stdout.write(`${readFileSync(report(rows), 'utf8')}\n`);
  process.exitCode = rows.every((r) => r.ok) ? 0 : 1;
}
