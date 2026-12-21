import { expect, test } from 'vitest';
import { agree } from '../duplicates.mjs';

const where = (file, line, endLine) => ({ file, line, endLine });
const theirs = (id, locations, tokens = 60, lines = 7, kind = 'exact') => ({ id, code: 'redundancy/duplicate-block', subject: { locations }, evidence: { tokens, lines, kind } });
const ours = (id, locations, tokens = 60, lines = 7, kind = 'exact') => ({ id, kind: 'redundancy/duplicate-block', props: { locations, tokens, lines, kind } });

const pair = [where('a.py', 1, 7), where('b.py', 3, 9)];

test('the same findings agree whatever the order of their occurrences', () => {
  const report = agree([ours('REDU-1', [...pair].reverse())], [theirs('REDU-1', pair)]);
  expect(report).toEqual({ ok: true, ids: 1, ours: 1, missing: [], extra: [], differ: [] });
});

test('a finding only one side raises is named on its side', () => {
  const report = agree([ours('REDU-1', pair)], [theirs('REDU-2', pair)]);
  expect(report).toMatchObject({ ok: false, missing: ['REDU-2'], extra: ['REDU-1'] });
});

test('the same id over other lines, tokens or kind differs', () => {
  const moved = [where('a.py', 1, 7), where('b.py', 4, 10)];
  expect(agree([ours('REDU-1', moved)], [theirs('REDU-1', pair)])).toMatchObject({ ok: false, differ: ['REDU-1'] });
  expect(agree([ours('REDU-1', pair, 61)], [theirs('REDU-1', pair)])).toMatchObject({ ok: false, differ: ['REDU-1'] });
  expect(agree([ours('REDU-1', pair, 60, 7, 'renamed')], [theirs('REDU-1', pair)])).toMatchObject({ ok: false, differ: ['REDU-1'] });
});

test('findings of other rules are left aside', () => {
  const report = agree([{ id: 'CYC-1', kind: 'coupling/cycle', nodes: [], edges: [] }], [{ id: 'CYC-1', code: 'coupling/cycle' }]);
  expect(report).toEqual({ ok: true, ids: 0, ours: 0, missing: [], extra: [], differ: [] });
});
