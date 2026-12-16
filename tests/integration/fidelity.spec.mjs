import { expect, test } from '@playwright/test';
import { open, projectionUrl } from './support.mjs';

test.describe('what is shown says what the projection says', { tag: '@fidelity' }, () => {
  test('the overview figures are the projection counts', async ({ page, request }) => {
    const p = await (await request.get(projectionUrl('aivo'))).json();
    await open(page, { src: projectionUrl('aivo') });
    const tiles = page.locator('aside .egraph-tiles').first();
    for (const n of [p.containers.length, p.units.length, p.elements.length]) await expect(tiles).toContainText(n.toLocaleString('en'));
  });

  test('container labels are short names, without the project prefix', async ({ page }) => {
    await open(page, { src: projectionUrl('aivo') });
    const labels = await page.locator('.egraph-lbl').allTextContents();
    expect(labels).toContain('api');
    expect(labels.every((l) => !l.startsWith('aivo_agents/'))).toBe(true);
  });

  test('a selected container shows its full path and its own totals', async ({ page, request }) => {
    const p = await (await request.get(projectionUrl('aivo'))).json();
    const k = p.containers.find((c) => c.name.endsWith('/logic'));
    await open(page, { src: projectionUrl('aivo') });
    await page.locator('.egraph-lbl', { hasText: /^logic$/ }).click();
    await expect(page.locator('.egraph-title')).toHaveText('logic');
    await expect(page.locator('.egraph-sub').first()).toContainText(k.path);
    await expect(page.locator('aside .egraph-tiles').first()).toContainText(String(k.totals.units));
  });

  test('the HTML labels respect their budget on a large graph', async ({ page }) => {
    await open(page, { graph: '/renderer/demo/data/synth/graph.json' });
    const visible = await page.locator('.egraph-lbl:visible').count();
    expect(visible).toBeLessThanOrEqual(24);
    expect(visible).toBeGreaterThan(0);
  });

  test('Spanish locale speaks Spanish', async ({ page }) => {
    await open(page, { src: projectionUrl('aivo'), locale: 'es' });
    await expect(page.getByRole('button', { name: 'Restablecer vista' })).toBeVisible();
  });
});
