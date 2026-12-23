// Regenerates oracle.json and digest.json for every dataset under tests/resources/domains/code/archify.
import { readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { bytes, digest, load, particles, run, structure } from './oracle.mjs';

export const ROOT = fileURLToPath(new URL('../../resources/domains/code/archify/', import.meta.url));
export const DATASETS = readdirSync(ROOT, { withFileTypes: true })
  .filter((d) => d.isDirectory())
  .map((d) => d.name)
  .sort();

/** Oracle documents of one dataset directory, as canonical bytes. */
export const documents = (name) => {
  const { key, atlas } = load(join(ROOT, name, 'dataset.js'));
  const state = run(atlas);
  return { 'oracle.json': bytes(structure(key, state)), 'digest.json': bytes(digest(particles(state))) };
};

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  DATASETS.forEach((name) =>
    Object.entries(documents(name)).forEach(([file, text]) => writeFileSync(join(ROOT, name, file), text)),
  );
}
