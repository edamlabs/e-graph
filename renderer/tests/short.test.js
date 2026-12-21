import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { DATASETS, ROOT } from '../../tests/acceptance/oracle/all.mjs';
import { load } from '../../tests/acceptance/oracle/oracle.mjs';
import { short } from '../src/interaction/short.js';

describe('short', () => {
  it('drops the shared project prefix', () => {
    expect(short(['aivo_agents', 'aivo_agents/api', 'aivo_agents/logic'])).toEqual(['aivo_agents', 'api', 'logic']);
  });

  it('keeps as many trailing segments as it takes to stay unique', () => {
    expect(short(['a/cache/decorators', 'b/cache/decorators', 'a/x/decorators', 'a/executor']))
      .toEqual(['a/cache/decorators', 'b/cache/decorators', 'x/decorators', 'executor']);
  });

  it('names an empty path with a dot', () => {
    expect(short(['', 'src'])).toEqual(['.', 'src']);
  });

  it('matches Archify labels on every dataset, bar the module of a root file: its path is empty, so it reads `.`', () => {
    for (const name of DATASETS) {
      const { atlas } = load(join(ROOT, name, 'dataset.js'));
      const projection = JSON.parse(readFileSync(join(ROOT, name, 'projection.json'), 'utf8'));
      const want = new Map(atlas.modules.map((m) => [m.path, m.label]));
      const paths = projection.containers.map((c) => c.path);
      expect(short(paths)).toEqual(paths.map((p) => (p === '' ? '.' : want.get(p))));
    }
  });
});
