import { expect, test } from 'vitest';
import { agree } from '../boundaries.mjs';

const theirs = (id, imports) => ({ id, code: 'architecture/boundary', evidence: { files: [...new Set(imports.map(([f]) => f))], imports: imports.map(([file, to], line) => ({ file, line, to })) } });
const ours = (id, pairs) => ({ id, kind: 'architecture/boundary', nodes: [...new Set(pairs.map(([f]) => `file:${f}`))], edges: pairs.map(([f, t]) => [`file:${f}`, `file:${t}`]) });

test('the same findings agree, one import per line on their side and one pair on ours', () => {
  const report = agree([ours('ARCH-1', [['a.ts', 'b.ts']])], [theirs('ARCH-1', [['a.ts', 'b.ts'], ['a.ts', 'b.ts']])]);
  expect(report).toEqual({ ok: true, ids: 1, missing: [], extra: [], differ: [] });
});

test('a finding only one side raises is named on its side', () => {
  const report = agree([ours('ARCH-1', [['a.ts', 'b.ts']])], [theirs('ARCH-2', [['a.ts', 'b.ts']])]);
  expect(report).toMatchObject({ ok: false, missing: ['ARCH-2'], extra: ['ARCH-1'] });
});

test('the same id over other files differs', () => {
  const report = agree([ours('ARCH-1', [['a.ts', 'b.ts']])], [theirs('ARCH-1', [['a.ts', 'c.ts']])]);
  expect(report).toMatchObject({ ok: false, differ: ['ARCH-1'] });
});

test('findings of other rules are left aside', () => {
  const report = agree([{ id: 'CYC-1', kind: 'architecture/cycle', nodes: [], edges: [] }], [{ id: 'CYC-1', code: 'architecture/cycle' }]);
  expect(report).toEqual({ ok: true, ids: 0, missing: [], extra: [], differ: [] });
});
