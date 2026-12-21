import { expect, test } from '@playwright/test';
import { SYNTH, open, projectionUrl, state } from './support.mjs';

// The real repositories are drawn by repos.spec.mjs, from the registry; here, what is not a repository.
test.describe('every dataset loads and draws what its projection holds', { tag: '@integrity' }, () => {
  for (const name of ['minimal']) {
    test(name, async ({ page, request }) => {
      const projection = await (await request.get(projectionUrl(name))).json();
      const { errors } = await open(page, { src: projectionUrl(name) });
      const s = await state(page);
      expect(errors).toEqual([]);
      expect(s.egraphConsistent).toBe('true');
      expect(Number(s.egraphDrawn)).toBe(projection.elements.length);
    });
  }

  test('contract example', async ({ page }) => {
    const { errors } = await open(page);
    expect(errors).toEqual([]);
    expect((await state(page)).egraphConsistent).toBe('true');
  });

  test('deep synthetic code base through the wasm core', async ({ page }) => {
    const { errors } = await open(page, { graph: SYNTH });
    expect(errors).toEqual([]);
    expect((await state(page)).egraphConsistent).toBe('true');
    await expect(page.locator('nav span').last()).toContainText('containers');
  });
});
