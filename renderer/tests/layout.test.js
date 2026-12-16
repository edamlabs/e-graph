import { expect, test } from 'vitest';
import { resolveConfig } from '../src/config.js';
import { layout } from '../src/layout/index.js';

const config = resolveConfig();

const chain = (n) => ({
  containers: Array.from({ length: n }, (_, i) => ({
    name: `c${i}`, path: `c${i}`, label: 'Module', rank: Math.min(i, 5), treeParent: i - 1, trunk: i === 0, reach: n - i, branchWeight: 1,
    totals: { units: 0, elements: 0, size: i % 7 },
  })),
  units: [], elements: [], links: [], threads: [], signals: [],
});

test('a 10k-deep container chain lays out without overflowing the stack', () => {
  const placed = layout(chain(10_000), config);
  expect(placed.nodes).toHaveLength(10_000);
  expect(placed.nodes.every(Boolean)).toBe(true);
});

test('a chain layout is deterministic', () => {
  expect(layout(chain(50), config)).toEqual(layout(chain(50), config));
});
