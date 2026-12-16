import { expect, test } from 'vitest';
import { matchContainers } from '../src/interaction/search.js';

const containers = [
  { path: 'app', treeParent: -1 },
  { path: 'app/logic', treeParent: 0 },
  { path: 'app/logic/runners', treeParent: 1 },
  { path: 'app/engines', treeParent: 0 },
  { path: 'logic', treeParent: -1 },
  { path: 'app/api/Logical', treeParent: 3 },
];
const names = ['app', 'logic', 'runners', 'engines', 'logic2', 'Logical'];

test('an empty or blank query is inactive (null), not "match everything"', () => {
  expect(matchContainers(containers, names, '')).toBeNull();
  expect(matchContainers(containers, names, '   ')).toBeNull();
  expect(matchContainers(containers, names, undefined)).toBeNull();
});

test('matches the short name or the full path, case-insensitively', () => {
  expect(matchContainers(containers, names, 'ENGINES')).toEqual([3]);
  expect(matchContainers(containers, names, 'logic/run')).toEqual([2]);
});

test('results start from the top-level containers, then deeper ones; name hits before path-only hits', () => {
  expect(matchContainers(containers, names, 'logic')).toEqual([4, 1, 5, 2]);
});

test('no match is an empty list, distinct from inactive', () => {
  expect(matchContainers(containers, names, 'zzz')).toEqual([]);
});
