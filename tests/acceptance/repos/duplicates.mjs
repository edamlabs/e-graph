// The duplicate-block rule against Archify's: each tests/acceptance/repos/duplicates/<repo>.json run through both with the same
// config, the redundancy/duplicate-block findings compared by id, occurrences (file and line range) and measures.
// Archify runs jscpd 5.4.3 beside it: JSCPD names that executable (default: `jscpd` on the PATH).
// Usage: duplicates.mjs [repo …]
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { HOME, REGISTRY, checkout, git } from '../../resources/domains/code/fetch.mjs';

const RULE = 'redundancy/duplicate-block';
const CONFIGS = join(HOME, 'tests/acceptance/repos/duplicates');
const CLI = join(HOME, 'target/release/egraph');

const place = ({ file, line, endLine }) => `${file}:${line}-${endLine}`;
const key = (locations, tokens, lines, kind) => JSON.stringify([locations.map(place).sort(), tokens, lines, kind]);

/** Our signals against Archify's diagnostics, duplicate findings only: ids on one side alone, and ids over other
 * occurrences, tokens, lines or kind. */
export const agree = (signals, diagnostics) => {
  const ours = new Map(signals.filter((s) => s.kind === RULE).map((s) => [s.id, key(s.props.locations, s.props.tokens, s.props.lines, s.props.kind)]));
  const theirs = new Map(diagnostics.filter((d) => d.code === RULE).map((d) => [d.id, key(d.subject.locations, d.evidence.tokens, d.evidence.lines, d.evidence.kind)]));
  const missing = [...theirs.keys()].filter((id) => !ours.has(id)).sort();
  const extra = [...ours.keys()].filter((id) => !theirs.has(id)).sort();
  const differ = [...theirs.keys()].filter((id) => ours.has(id) && ours.get(id) !== theirs.get(id)).sort();
  return { ok: missing.length + extra.length + differ.length === 0, ids: theirs.size, ours: ours.size, missing, extra, differ };
};

/** The analyser at its pin: ARCHIFY_DIR when it sits on the pinned commit, else a checkout of its own. */
const analyser = () => {
  const { url, commit } = REGISTRY.analyser;
  const local = process.env.ARCHIFY_DIR;
  return local && git(local, 'rev-parse', 'HEAD') === commit ? local : checkout('_archify', url, commit);
};

const seconds = (since) => ((performance.now() - since) / 1000).toFixed(1);

/** One repository through both with its config; the work directory is gone when this returns. */
const run = (repo, archify) => {
  const src = checkout(repo.name, repo.url, repo.commit);
  const root = repo.scope ? join(src, repo.scope) : src;
  const work = mkdtempSync(join(tmpdir(), `egraph-duplicates-${repo.name}-`));
  try {
    const written = JSON.parse(readFileSync(join(CONFIGS, `${repo.name}.json`), 'utf8'));
    written.duplicates.executable = process.env.JSCPD ?? 'jscpd';
    const config = join(work, 'config.json');
    writeFileSync(config, JSON.stringify(written));
    const theirs = performance.now();
    execFileSync('node', [join(archify, 'archify/bin/archify.mjs'), 'code-analysis', 'prepare', root, '--out', join(work, 'run'), '--locale', 'en', '--language', repo.language, '--config', config], { stdio: 'ignore' });
    const archifySeconds = seconds(theirs);
    const mine = performance.now();
    execFileSync(CLI, ['scan', root, '--language', repo.extensions ?? repo.language, '--config', config, '--out', join(work, 'ours')], { stdio: 'ignore' });
    const egraphSeconds = seconds(mine);
    const { diagnostics } = JSON.parse(readFileSync(join(work, 'run/analysis/findings.json'), 'utf8'));
    const { signals = [] } = JSON.parse(readFileSync(join(work, 'ours/graph.json'), 'utf8'));
    return { ...agree(signals, diagnostics), archifySeconds, egraphSeconds };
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
  reports.forEach((r) => console.log(`${r.ok ? '✓' : '✗'} ${r.name}: ${r.ids} duplicate findings (ours ${r.ours}) · archify ${r.archifySeconds}s, ours ${r.egraphSeconds}s${r.ok ? '' : ` — missing ${r.missing.length} · extra ${r.extra.length} · differ ${r.differ.length}`}`));
  reports.filter((r) => !r.ok).forEach((r) => console.log(JSON.stringify({ repo: r.name, missing: r.missing.slice(0, 5), extra: r.extra.slice(0, 5), differ: r.differ.slice(0, 5) })));
  process.exitCode = reports.every((r) => r.ok) && reports.length > 0 ? 0 : 1;
}
