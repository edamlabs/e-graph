import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, test } from 'vitest';
import { DATASETS, documents, ROOT } from '../all.mjs';

const VENDOR = fileURLToPath(new URL('../vendor/atlas3d.js', import.meta.url));
const ARCHIFY_SHA256 = '3abca42bde93e917c4751ad8d98418d52ad577b79ede0c353ac125855f44bc23';
const SEPARATOR = '// ---- vendored ----\n';
const committed = (name, file) => readFileSync(join(ROOT, name, file), 'utf8');
const oracle = (name) => JSON.parse(committed(name, 'oracle.json'));

test('vendored atlas3d.js is byte-identical to Archify @694919b', () => {
  const text = readFileSync(VENDOR, 'utf8');
  const original = text.slice(text.indexOf(SEPARATOR) + SEPARATOR.length);
  expect(createHash('sha256').update(original).digest('hex')).toBe(ARCHIFY_SHA256);
});

test('minimal example: trunk core, parents [1,-1,1], layers [2,0,1]', () => {
  const o = oracle('minimal');
  expect(o.modules[o.trunk].path).toBe('core');
  expect(o.parent).toEqual([1, -1, 1]);
  expect(o.layer).toEqual([2, 0, 1]);
});

test.each([
  ['archify', { modules: 20, files: 138, functions: 2841, findings: 318 }, 'renderers/shared', 0],
  ['langchain-core', { modules: 21, files: 185, functions: 2305, findings: 125 }, 'langchain_core', 17],
])('%s: counts, trunk and cycle as Archify declares them', (name, counts, trunk, cycle) => {
  const o = oracle(name);
  expect(o.counts).toMatchObject(counts);
  expect(o.modules[o.trunk].path).toBe(trunk);
  expect(o.inCycle.filter(Boolean).length).toBe(cycle);
});

describe.each(DATASETS)('%s', (name) => {
  test('committed oracle output is what the oracle produces now', () => {
    Object.entries(documents(name)).forEach(([file, text]) => expect(text).toBe(committed(name, file)));
  });

  test('two runs give the same bytes', () => {
    expect(documents(name)).toEqual(documents(name));
  });
});
