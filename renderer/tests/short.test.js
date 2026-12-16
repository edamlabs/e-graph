import { describe, expect, it } from 'vitest';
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

  it('matches Archify labels on every dataset', async () => {
    const { readFile } = await import('node:fs/promises');
    for (const name of ['archify', 'langchain-core', 'e-law', 'aivo']) {
      const root = new URL(`../../tests/resources/archify/${name}/`, import.meta.url);
      const src = await readFile(new URL('dataset.js', root), 'utf8');
      const atlas = JSON.parse(src.slice(src.indexOf('= {') + 2, src.lastIndexOf('}') + 1));
      const projection = JSON.parse(await readFile(new URL('projection.json', root), 'utf8'));
      const want = new Map(atlas.modules.map((m) => [m.path, m.label]));
      const paths = projection.containers.map((c) => c.path);
      expect(short(paths)).toEqual(paths.map((p) => want.get(p)));
    }
  });
});
