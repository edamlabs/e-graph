import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, test } from 'vitest';
import { resolveConfig } from '../src/config.js';
import { layout } from '../src/layout/index.js';
import { buildParticles } from '../src/particles/index.js';
import { resolveTheme } from '../src/themes/index.js';
import { ARCHIFY, DATASETS, hasProjection, oracleOf } from './helpers/atlas.js';

const TOLERANCE = 1e-5;
const KINDS = ['element', 'haze', 'bark', 'branch', 'ground'];
const config = resolveConfig();
const theme = resolveTheme({ name: 'blossom' });

const worst = (mine, theirs) => theirs.reduce((m, v, i) => Math.max(m, Math.abs(mine[i] - Math.fround(v))), 0);
const count = (kinds) => Object.fromEntries(KINDS.map((k) => [k, kinds.filter((x) => x === k).length]));

const check = (projection, dump) => {
  const built = buildParticles(projection, layout(projection, config), theme, config);
  expect(built.count).toBe(dump.kind.length);
  expect(count(built.kindNames)).toEqual(count(dump.kind));
  expect(built.kindNames).toEqual(dump.kind);
  expect([...built.unit]).toEqual(dump.unit);
  expect([...built.container]).toEqual(dump.container);
  expect([...built.element]).toEqual(dump.element);
  ['position', 'color', 'size', 'alpha', 'delay'].forEach((key) => expect(worst(built[key], dump[key]), key).toBeLessThan(TOLERANCE));
};

describe.each(DATASETS)('parity with Archify: %s', (name) => {
  test('particles built from Archify structure match its own buffers', () => {
    const { projection, dump } = oracleOf(name);
    check(projection, dump);
  });

  test.skipIf(!hasProjection(name))('particles built from the core projection match Archify buffers', () => {
    const { dump } = oracleOf(name);
    check(JSON.parse(readFileSync(join(ARCHIFY, name, 'projection.json'), 'utf8')), dump);
  });
});
