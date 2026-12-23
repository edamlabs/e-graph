// The ontology corpus of tests/resources/domains/ontology/corpus.json: the one owner of downloading what is too large to
// commit, and of proving every file is the one its manifest pins. Usage: fetch.mjs [--check] [name …]
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const HOME = fileURLToPath(new URL('../../../../', import.meta.url));
export const CORPUS = join(HOME, 'tests/resources/domains/ontology');
export const MANIFEST = JSON.parse(readFileSync(join(CORPUS, 'corpus.json'), 'utf8'));

const sha = (bytes) => createHash('sha256').update(bytes).digest('hex');

/** Every pinned file of the manifest: the single files, each repository's files, the oracle's outputs. */
export const pinned = () => [...MANIFEST.files, ...MANIFEST.repos.flatMap((r) => r.files), ...MANIFEST.oracle.files];

/** The file at `path`, downloaded from `url` when absent, refused unless its digest is the pinned one. */
export const fetched = async ({ path, url, sha256 }) => {
  const target = join(CORPUS, path);
  if (existsSync(target) && sha(readFileSync(target)) === sha256) return target;
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
  const bytes = Buffer.from(await response.arrayBuffer());
  if (sha(bytes) !== sha256) throw new Error(`${url}: digest ${sha(bytes)} is not the pinned ${sha256}`);
  mkdirSync(dirname(target), { recursive: true });
  writeFileSync(target, bytes);
  return target;
};

/** The pinned files whose bytes on disk are missing or differ from the manifest. */
export const drifted = () => pinned().filter(({ path, sha256 }) => {
  const target = join(CORPUS, path);
  return !existsSync(target) || sha(readFileSync(target)) !== sha256;
});

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const wanted = args.filter((a) => a !== '--check');
  if (args.includes('--check')) {
    const bad = drifted().filter((f) => f.committed !== false);
    bad.forEach((f) => process.stderr.write(`drifted: ${f.path}\n`));
    process.exitCode = bad.length === 0 ? 0 : 1;
  } else {
    const missing = MANIFEST.files.filter((f) => !f.committed && (wanted.length === 0 || wanted.includes(f.name)));
    for (const f of missing) process.stdout.write(`${await fetched(f)}\n`);
  }
}
