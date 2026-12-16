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

const sized = (sizes) => ({ ...chain(sizes.length), containers: chain(sizes.length).containers.map((c, i) => ({ ...c, totals: { ...c.totals, size: sizes[i] } })) });

test("a blob keeps Archify's square-root law up to the knee, then grows by the logarithm", () => {
  const { blobBase, blobPerRoot, blobKnee } = config.layout;
  const sizes = [0, 20_101, blobKnee, blobKnee * 10, 3_106_278];
  const { blob } = layout(sized(sizes), config);
  expect(blob[1]).toBeCloseTo(blobBase + blobPerRoot * Math.sqrt(20_101), 12);
  expect(blob[2]).toBeCloseTo(blobBase + blobPerRoot * Math.sqrt(blobKnee), 12);
  expect(blob[3]).toBeGreaterThan(blob[2]);
  expect(blob[4]).toBeGreaterThan(blob[3]);
  expect(blob[4]).toBeLessThan(blob[2] + 1);
});
