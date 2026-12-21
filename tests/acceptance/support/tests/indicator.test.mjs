import { expect, test } from 'vitest';
import { BARS, judge, standingOfValue, wilson } from '../indicator.mjs';

test('wilson brackets the observed rate and narrows with n', () => {
  const [lo, hi] = wilson(5, 100);
  expect(lo).toBeLessThan(0.05);
  expect(hi).toBeGreaterThan(0.05);
  const [lo2, hi2] = wilson(50, 1000);
  expect(hi2 - lo2).toBeLessThan(hi - lo);
  expect(wilson(0, 0)).toEqual([0, 1]);
});

test('a zero bar is exact: one failure misses, none meets once n reaches the least', () => {
  const bar = { direction: 'upper', threshold: 0, least: 1 };
  expect(judge(bar, { failures: 0, trials: 3 })).toBe('MET');
  expect(judge(bar, { failures: 1, trials: 300 })).toBe('MISSED');
  expect(judge(bar, { failures: 0, trials: 0 })).toBe('INCONCLUSIVE');
});

test('an upper bar on a rate meets inside the interval, misses past it, else stays inconclusive', () => {
  const bar = { direction: 'upper', threshold: 0.2, least: 10 };
  expect(judge(bar, { failures: 1, trials: 200 })).toBe('MET');
  expect(judge(bar, { failures: 150, trials: 200 })).toBe('MISSED');
  expect(judge(bar, { failures: 2, trials: 10 })).toBe('INCONCLUSIVE');
});

test('a value is judged against its own bar; a reported one is only reported', () => {
  expect(standingOfValue({ direction: 'lower', threshold: 30 }, 40)).toBe('MET');
  expect(standingOfValue({ direction: 'lower', threshold: 30 }, 12)).toBe('MISSED');
  expect(standingOfValue({ direction: 'upper', threshold: 1500 }, 900)).toBe('MET');
  expect(standingOfValue({ direction: 'reported' }, 3)).toBe('REPORTED');
});

test('every indicator has a bar', () => {
  expect(Object.keys(BARS).sort()).toEqual(['fidelity', 'integrity', 'interaction', 'performance']);
});
