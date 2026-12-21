import { describe, expect, it } from 'vitest';
import { EMPTY_CUT, explore, foldable, toggle } from '../src/collapse/index.js';

const projection = {
  containers: [
    { id: 'a', containmentParent: -1, collapsed: false },
    { id: 'a/b', containmentParent: 0, collapsed: true },
    { id: 'c', containmentParent: -1, collapsed: false },
  ],
};

describe('collapse', () => {
  it('knows which containers open and which close', () => {
    expect(projection.containers.map((_, i) => foldable(projection, i))).toEqual(['close', 'open', null]);
  });

  it('opens a folded container by listing it as expanded', () => {
    expect(toggle(EMPTY_CUT, projection, 1)).toEqual({ expanded: ['a/b'], collapsed: [] });
  });

  it('closes an open container by listing it as collapsed and dropping it from expanded', () => {
    expect(toggle({ expanded: ['a'], collapsed: [] }, projection, 0)).toEqual({ expanded: [], collapsed: ['a'] });
  });

  it('leaves the cut alone for a container with nothing to fold', () => {
    expect(toggle(EMPTY_CUT, projection, 2)).toBe(EMPTY_CUT);
  });

  it('keeps the lists sorted so the same state is the same cut', () => {
    const cut = toggle({ expanded: ['z'], collapsed: [] }, projection, 1);
    expect(cut.expanded).toEqual(['a/b', 'z']);
  });

  it('re-projects on expand, redraws and re-selects the toggled container', () => {
    const opened = { containers: [projection.containers[0], { ...projection.containers[1], collapsed: false }, { id: 'a/b/x', containmentParent: 1, collapsed: false }, projection.containers[2]] };
    const calls = [];
    const core = { project: (_g, _v, cut) => (calls.push(cut), cut.expanded.length ? opened : projection) };
    let expand;
    const drawn = [];
    const picked = [];
    const renderer = { setProjection: (p) => drawn.push(p), select: (s) => picked.push(s), on: (t, fn) => (t === 'expand' && (expand = fn), () => {}) };
    const session = explore({ renderer, core, graph: {}, view: {} });
    expand({ index: 1 });
    expect(calls).toEqual([EMPTY_CUT, { expanded: ['a/b'], collapsed: [] }]);
    expect(drawn).toEqual([projection, opened]);
    expect(picked).toEqual([{ type: 'container', index: 1 }]);
    expect(session.cut()).toEqual({ expanded: ['a/b'], collapsed: [] });
    expand({ index: 3 });
    expect(calls).toHaveLength(2);
  });
});
