// The pinned checkouts of tests/resources/domains/code/repos.json, under tests/resources/domains/code/repos/ (git-ignored): the one owner of
// downloading a registry repository. Usage: fetch.mjs [name …]
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const HOME = fileURLToPath(new URL('../../../../', import.meta.url));
export const REGISTRY = JSON.parse(readFileSync(join(HOME, 'tests/resources/domains/code/repos.json'), 'utf8'));
export const CHECKOUTS = join(HOME, 'tests/resources/domains/code/repos');

export const git = (cwd, ...args) => execFileSync('git', args, { cwd, stdio: ['ignore', 'pipe', 'pipe'] }).toString().trim();

/** A shallow checkout of `url` at `commit` under the checkouts root, reused when already there. */
export const checkout = (name, url, commit) => {
  const dir = join(CHECKOUTS, name);
  if (existsSync(join(dir, '.git')) && git(dir, 'rev-parse', 'HEAD') === commit) return dir;
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  git(dir, 'init', '-q');
  git(dir, 'fetch', '-q', '--depth', '1', url, commit);
  git(dir, 'checkout', '-q', 'FETCH_HEAD');
  return dir;
};

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const wanted = process.argv.slice(2);
  REGISTRY.repos
    .filter((r) => r.url && (wanted.length === 0 || wanted.includes(r.name)))
    .forEach((r) => process.stdout.write(`${checkout(r.name, r.url, r.commit)}\n`));
}
