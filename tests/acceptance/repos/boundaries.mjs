// The boundary rule against Archify's: each tests/acceptance/repos/boundaries/<repo>.json run through both with the same
// config, the architecture/boundary findings compared by id, files and crossing pairs. Usage: boundaries.mjs [repo …]
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { HOME, REGISTRY, checkout, git } from '../../resources/domains/code/fetch.mjs';

const RULE = 'architecture/boundary';
const CONFIGS = join(HOME, 'tests/acceptance/repos/boundaries');
const CLI = join(HOME, 'target/release/egraph');
const FILE = 'file:';

const key = (files, pairs) => JSON.stringify([[...new Set(files)].sort(), [...new Set(pairs.map((p) => p.join(' -> ')))].sort()]);

/** Our signals against Archify's diagnostics, boundary findings only: ids on one side alone, and ids over other files. */
export const agree = (signals, diagnostics) => {
  const strip = (id) => id.slice(FILE.length);
  const ours = new Map(signals.filter((s) => s.kind === RULE).map((s) => [s.id, key(s.nodes.map(strip), s.edges.map((e) => e.map(strip)))]));
  const theirs = new Map(diagnostics.filter((d) => d.code === RULE).map((d) => [d.id, key(d.evidence.files, d.evidence.imports.map((i) => [i.file, i.to]))]));
  const missing = [...theirs.keys()].filter((id) => !ours.has(id)).sort();
  const extra = [...ours.keys()].filter((id) => !theirs.has(id)).sort();
  const differ = [...theirs.keys()].filter((id) => ours.has(id) && ours.get(id) !== theirs.get(id)).sort();
  return { ok: missing.length + extra.length + differ.length === 0, ids: theirs.size, missing, extra, differ };
};

/** The analyser at its pin: ARCHIFY_DIR when it sits on the pinned commit, else a checkout of its own. */
const analyser = () => {
  const { url, commit } = REGISTRY.analyser;
  const local = process.env.ARCHIFY_DIR;
  return local && git(local, 'rev-parse', 'HEAD') === commit ? local : checkout('_archify', url, commit);
};

/** One repository through both with its config; the work directory is gone when this returns. */
const run = (repo, archify) => {
  const config = join(CONFIGS, `${repo.name}.json`);
  const src = checkout(repo.name, repo.url, repo.commit);
  const root = repo.scope ? join(src, repo.scope) : src;
  const work = mkdtempSync(join(tmpdir(), `egraph-boundaries-${repo.name}-`));
  try {
    execFileSync('node', [join(archify, 'archify/bin/archify.mjs'), 'code-analysis', 'prepare', root, '--out', join(work, 'run'), '--locale', 'en', '--language', repo.language, '--config', config], { stdio: 'ignore' });
    execFileSync(CLI, ['scan', root, '--language', repo.extensions ?? repo.language, '--config', config, '--out', join(work, 'ours')], { stdio: 'ignore' });
    const { diagnostics } = JSON.parse(readFileSync(join(work, 'run/analysis/findings.json'), 'utf8'));
    const { signals = [] } = JSON.parse(readFileSync(join(work, 'ours/graph.json'), 'utf8'));
    return agree(signals, diagnostics);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
};

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const configured = readdirSync(CONFIGS).map((f) => f.replace(/\.json$/, ''));
  const wanted = process.argv.slice(2);
  const repos = REGISTRY.repos.filter((r) => configured.includes(r.name) && (wanted.length === 0 || wanted.includes(r.name)));
  const archify = analyser();
  const reports = repos.map((repo) => ({ name: repo.name, ...run(repo, archify) }));
  reports.forEach((r) => console.log(`${r.ok ? '✓' : '✗'} ${r.name}: ${r.ids} boundary findings${r.ok ? '' : ` — missing ${r.missing} · extra ${r.extra} · differ ${r.differ}`}`));
  process.exitCode = reports.every((r) => r.ok) && reports.length > 0 ? 0 : 1;
}
