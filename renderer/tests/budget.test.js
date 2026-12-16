import { expect, test } from 'vitest';
import { chooseLabels } from '../src/interaction/budget.js';

const item = (i, x, o = {}) => ({ i, box: [x, 0, x + 10, 10], depth: 0.5, tier: 3, ...o });

test('at most `max` labels survive, nearest to the camera first among equals', () => {
  const items = [item(0, 0, { depth: 0.9 }), item(1, 20, { depth: 0.2 }), item(2, 40, { depth: 0.5 })];
  expect(chooseLabels(items, 2)).toEqual(new Set([1, 2]));
});

test('priority tiers beat distance: selection, trunk, search matches, then the rest', () => {
  const items = [item(0, 0, { tier: 3, depth: 0.1 }), item(1, 20, { tier: 2, depth: 0.9 }), item(2, 40, { tier: 1, depth: 0.9 }), item(3, 60, { tier: 0, depth: 0.9 })];
  expect(chooseLabels(items, 3)).toEqual(new Set([1, 2, 3]));
});

test('an overlapping label is hidden, except the selection which is always shown', () => {
  const items = [item(0, 0, { tier: 1 }), item(1, 5, { tier: 3 }), item(2, 6, { tier: 0 }), item(3, 100)];
  expect(chooseLabels(items, 10)).toEqual(new Set([2, 3]));
});

test('a hidden candidate does not spend the budget', () => {
  const items = [item(0, 0, { hidden: true, tier: 0 }), item(1, 20), item(2, 40)];
  expect(chooseLabels(items, 2)).toEqual(new Set([1, 2]));
});

test('a zero budget shows nothing but the selection', () => {
  expect(chooseLabels([item(0, 0), item(1, 20, { tier: 0 })], 0)).toEqual(new Set([1]));
});
