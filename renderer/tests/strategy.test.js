import { describe, expect, it } from 'vitest';
import { EMPTY_CUT, explore } from '../src/collapse/index.js';
import { STRATEGIES, nextView } from '../src/collapse/strategy.js';

const graph = { edges: [{ from: 'a', to: 'b', label: 'imports' }, { from: 'b', to: 'c', label: 'calls' }, { from: 'a', to: 'c', label: 'calls' }] };
const layers = { schema: 'view/0.1', roles: { m: 'unit' }, strategy: { type: 'dependency-layers', relations: ['imports'], emitCycleSignals: true, tiebreak: 'weight' } };
const contained = { ...layers, strategy: { type: 'containment' } };

describe('strategy', () => {
  it('lists the four strategies of the core', () => {
    expect(STRATEGIES).toEqual(['dependency-layers', 'containment', 'flow', 'communities']);
  });

  it.each([
    ['dependency-layers', layers, { type: 'dependency-layers', relations: ['imports'], emitCycleSignals: true, tiebreak: 'weight' }],
    ['dependency-layers', contained, { type: 'dependency-layers', relations: ['calls', 'imports'] }],
    ['flow', layers, { type: 'flow', relations: ['imports'] }],
    ['flow', contained, { type: 'flow', relations: ['calls', 'imports'] }],
    ['communities', layers, { type: 'communities', relations: ['imports'] }],
    ['containment', layers, { type: 'containment' }],
  ])('builds %s from an original view of %o', (type, view, strategy) => {
    expect(nextView(view, graph, type)).toEqual({ ...view, strategy });
  });

  it('drops tiebreak and cycle signals when the original is not dependency-layers', () => {
    const flowing = { ...layers, strategy: { type: 'flow', relations: ['imports'], tiebreak: 'weight' } };
    expect(nextView(flowing, graph, 'dependency-layers').strategy).toEqual({ type: 'dependency-layers', relations: ['imports'] });
  });

  it('refuses an unknown strategy', () => {
    expect(() => nextView(layers, graph, 'radial')).toThrow();
  });

  it('re-projects on a strategy pick with the same cut, keeping the view limits', () => {
    const limited = { ...layers, limits: { maxDepth: 2 } };
    const cut = { expanded: ['a'], collapsed: [] };
    const calls = [];
    const core = { project: (_g, v, c) => (calls.push([v.strategy.type, v.limits, c]), { containers: [], strategy: v.strategy.type }) };
    const handlers = {};
    const drawn = [];
    const renderer = { setProjection: (p) => drawn.push(p.strategy), select: () => {}, on: (t, fn) => ((handlers[t] = fn), () => {}) };
    explore({ renderer, core, graph, view: limited, cut });
    handlers.strategy({ type: 'flow' });
    handlers.strategy({ type: 'dependency-layers' });
    const limits = { maxDepth: 2 };
    expect(calls).toEqual([['dependency-layers', limits, cut], ['flow', limits, cut], ['dependency-layers', limits, cut]]);
    expect(drawn).toEqual(['dependency-layers', 'flow', 'dependency-layers']);
    expect(EMPTY_CUT.expanded).toEqual([]);
  });
});
