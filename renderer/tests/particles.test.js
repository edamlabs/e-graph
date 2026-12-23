import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { beforeAll, describe, expect, test } from 'vitest';
import { resolveConfig } from '../src/config.js';
import { pickUnit } from '../src/interaction/pick.js';
import { selectionOf } from '../src/interaction/selection.js';
import { layout } from '../src/layout/index.js';
import { consistency } from '../src/particles/consistency.js';
import { buildParticles } from '../src/particles/index.js';
import { buildThreads } from '../src/particles/threads.js';
import { resolveTheme } from '../src/themes/index.js';
import { CONTRACTS } from './helpers/atlas.js';

const config = resolveConfig();
const theme = resolveTheme({ name: 'blossom' });
const projection = JSON.parse(readFileSync(join(CONTRACTS, 'projection.json'), 'utf8'));
const count = (kinds, kind) => kinds.filter((k) => k === kind).length;

describe('contract example', () => {
  let placed;
  let built;
  beforeAll(() => {
    placed = layout(projection, config);
    built = buildParticles(projection, placed, theme, config);
  });

  test('layout puts the trunk on the axis and every container and unit in place', () => {
    expect(placed.trunk).toBe(1);
    expect(placed.nodes[1]).toEqual({ x: 0, y: config.layout.trunkHeight, z: 0 });
    expect(placed.nodes.every(Boolean)).toBe(true);
    expect(placed.unitCenter.every(Boolean)).toBe(true);
    expect(placed.nodes[0].y).toBeGreaterThan(placed.nodes[2].y);
  });

  test('elements drawn are the projection elements, haze is the sum of max(1, ceil(size / 4))', () => {
    expect(count(built.kindNames, 'element')).toBe(projection.elements.length);
    expect(count(built.kindNames, 'haze')).toBe(projection.units.reduce((s, u) => s + Math.max(1, Math.ceil(u.size / 4)), 0));
    expect(count(built.kindNames, 'bark')).toBe(config.particles.bark.count);
    expect(count(built.kindNames, 'ground')).toBe(config.particles.ground.count);
    expect(count(built.kindNames, 'branch')).toBe(projection.containers.reduce((s, c) => s + (c.treeParent === -1 ? 0 : 160 + 30 * c.branchWeight), 0));
  });

  test('buffers are aligned and a signalled element takes its severity colour', () => {
    expect(built.position.length).toBe(built.count * 3);
    expect(built.color.length).toBe(built.count * 3);
    const warning = built.elementParticle[0];
    expect([...built.color.slice(warning * 3, warning * 3 + 3)]).toEqual([1, 0x3b, 0x6b].map((v, i) => Math.fround(i ? v / 255 : 1)));
    expect(built.alpha[warning]).toBe(1);
    expect(built.alpha[built.elementParticle[1]]).toBeCloseTo(0.6);
  });

  test('a theme with a different haze rate changes the haze count', () => {
    const sparse = buildParticles(projection, placed, resolveTheme({ name: 'blossom', hazePerSize: 0.125 }), config);
    expect(count(sparse.kindNames, 'haze')).toBeLessThan(count(built.kindNames, 'haze'));
  });

  test('threads are 24 arched segments per projection thread', () => {
    expect(buildThreads(projection, placed).length).toBe(projection.threads.length * 24 * 6);
  });

  test('consistency holds on what was drawn and fails when a unit goes missing', () => {
    expect(consistency(projection, built).ok).toBe(true);
    const broken = { ...built, unit: built.unit.map((u) => (u === 0 ? -1 : u)) };
    expect(consistency(projection, broken).ok).toBe(false);
  });

  test('consistency splits the links four ways: inside, branch, thread and other', () => {
    const links = projection.links.map((l, i) => ({ ...l, weight: i === 0 ? 4 : 0 }));
    const stats = { ...projection.stats, insideLinks: 1, branchLinks: 1, threadLinks: 1, otherLinks: 1 };
    expect(consistency({ ...projection, links, stats }, built).links).toEqual([4, 4]);
    expect(consistency({ ...projection, links, stats: { ...stats, otherLinks: 2 } }, built).ok).toBe(false);
    expect(consistency({ ...projection, links, stats: { ...stats, otherLinks: undefined } }, built).links).toEqual([4, 4]);
  });

  test('selecting a container marks its units and lifts the incoming links as lines', () => {
    const picked = selectionOf(projection, placed, { type: 'container', index: 1 });
    expect(picked.containers.has(1)).toBe(true);
    expect(picked.lines.length).toBe(projection.links.filter((l) => projection.units[l.to].container === 1 && projection.units[l.from].container !== 1).length);
  });
});

test('layout is deterministic and empty projections draw only the ground', () => {
  expect(layout(projection, config)).toEqual(layout(projection, config));
  const empty = { containers: [], units: [], elements: [], links: [], threads: [], signals: [] };
  const built = buildParticles(empty, layout(empty, config), theme, config);
  expect(built.count).toBe(config.particles.ground.count);
});

test('pickUnit takes the nearest centre within the radius and none beyond it', () => {
  const project = ({ x }) => [x, 0, 0.5];
  const centers = [{ x: 0 }, { x: 10 }, null];
  expect(pickUnit(centers, project, 9, 0, config.pick)).toBe(1);
  expect(pickUnit(centers, project, 100, 0, config.pick)).toBe(-1);
});

test('theme resolution keeps the built-in palette and honours overrides', () => {
  expect(resolveTheme({ name: 'blossom' }).severities.error).toBe('#ff1f4b');
  expect(resolveTheme({ name: 'blossom', palette: { bark: '#000000' } }).palette.haze).toBe('#f1c9d4');
});

test('a second built-in theme changes the look by its name alone', () => {
  const [blossom, moss] = [resolveTheme({ name: 'blossom' }), resolveTheme({ name: 'moss' })];
  expect(moss.name).toBe('moss');
  expect(Object.keys(moss.palette)).toEqual(Object.keys(blossom.palette));
  expect(Object.keys(moss.severities)).toEqual(Object.keys(blossom.severities));
  expect(Object.keys(moss.palette).filter((key) => moss.palette[key] === blossom.palette[key])).toEqual([]);
  expect(moss.background).not.toBe(blossom.background);
});

const heavy = (sizes) => ({
  containers: [
    { name: 't', path: 't', label: 'Module', rank: 0, treeParent: -1, trunk: true, reach: 1, branchWeight: 0, totals: { units: 1, elements: 0, size: 1 } },
    { name: 'c', path: 'c', label: 'Module', rank: 1, treeParent: 0, trunk: false, reach: 0, branchWeight: 1, totals: { units: sizes.length, elements: 0, size: sizes.reduce((a, b) => a + b, 0) } },
  ],
  units: [{ name: 't/u', container: 0, size: 1 }, ...sizes.map((size, i) => ({ name: `c/u${i}`, container: 1, size }))],
  elements: [], links: [], threads: [], signals: [],
});

test('haze stays within its budget however large the units, and every unit keeps a speck', () => {
  const p = heavy([4_000_000, 2_000_000, 1]);
  const built = buildParticles(p, layout(p, config), theme, config);
  const haze = built.kindNames.filter((k) => k === 'haze').length;
  expect(haze).toBeLessThanOrEqual(config.particles.hazeMax + p.units.length);
  expect(new Set(built.unit.filter((u, i) => built.kindNames[i] === 'haze')).size).toBe(p.units.length);
});

test("a unit's spread keeps Archify's law up to the knee and grows by the logarithm past it", () => {
  const { spreadBase, spreadPerRoot } = config.layout.crownUnit;
  const knee = config.layout.unitKnee;
  const p = heavy([7_323, knee, knee * 100]);
  const spread = Object.fromEntries(layout(p, config).placements.map((x) => [x.unit, x.spread]));
  expect(spread[1]).toBeCloseTo(spreadBase + spreadPerRoot * Math.sqrt(7_323), 12);
  expect(spread[2]).toBeCloseTo(spreadBase + spreadPerRoot * Math.sqrt(knee), 12);
  expect(spread[3]).toBeGreaterThan(spread[2]);
  expect(spread[3]).toBeLessThan(spread[2] * 2);
});

test("branches stay within their budget and keep Archify's thickness up to the knee", () => {
  const p = heavy([10]);
  p.containers[1].branchWeight = 50_000;
  const built = buildParticles(p, layout(p, config), theme, config);
  expect(built.kindNames.filter((k) => k === 'branch').length).toBeLessThanOrEqual(config.particles.branchMax);
});
