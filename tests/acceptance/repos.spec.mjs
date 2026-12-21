import { expect, test } from '@playwright/test';
import { REPOS, measure, open, projectionUrl, state } from './support.mjs';

const FIRST_DRAW = { direction: 'upper', threshold: 3000 };

test.describe('every real repository of the registry draws, and its first draw is timed', { tag: '@integrity' }, () => {
  for (const repo of REPOS) {
    test(`${repo.name} @ ${repo.commit.slice(0, 7)}`, async ({ page, request }) => {
      const projection = await (await request.get(projectionUrl(repo.name))).json();
      const t0 = Date.now();
      const { errors } = await open(page, { src: projectionUrl(repo.name) });
      const ms = Date.now() - t0;
      const s = await state(page);
      expect(errors).toEqual([]);
      expect(s.egraphConsistent).toBe('true');
      expect(Number(s.egraphDrawn)).toBe(projection.elements.length);
      measure(`first draw · ${repo.name}`, ms, 'ms', FIRST_DRAW);
      expect(ms).toBeLessThanOrEqual(FIRST_DRAW.threshold);
    });
  }
});
