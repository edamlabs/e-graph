// The annotated contract example in the real viewer: the panel shows each namespace's own values and its roll-up,
// the overview lists the namespaces, the graph's values and the failed annotators, and the filter lights by annotation.
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';
import { open, state } from './support.mjs';

const SRC = '/tests/resources/contracts/annotated/projection.json';
const PROJECTION = JSON.parse(readFileSync(fileURLToPath(new URL('../resources/contracts/annotated/projection.json', import.meta.url)), 'utf8'));
const MODULE = PROJECTION.containers.findIndex((c) => c.id === 'm-core');
const cell = (page, namespace, key, col) => page.locator(`[data-ns="${namespace}"] [data-key="${key}"] [data-col="${col}"]`);

test.describe('annotations', { tag: '@interaction' }, () => {
  test('the panel shows a container its roll-up, and the overview the namespaces, graph values and errors', async ({ page }) => {
    const { errors } = await open(page, { src: SRC });
    const body = page.locator('.egraph-body');
    await expect(body).toContainText('probe:risk@1.0.0');
    await expect(body).toContainText('team-core');
    await expect(page.locator('.egraph-err[data-kind="timeout"]')).toContainText('tag pass timed out on app/main.ts');
    await page.evaluate((index) => window.egraph.select({ type: 'container', index }), MODULE);
    await expect(cell(page, 'acme.risk', 'score', 'rollup')).toHaveText('9');
    await expect(cell(page, 'acme.tags', 'labels', 'rollup')).toHaveText('core, db, hot');
    await expect(cell(page, 'acme.tags', 'labels', 'own')).toHaveText('core');
    expect(errors).toEqual([]);
  });

  test('the filter lights the nodes whose annotation matches, from the API and from its controls', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await open(page, { src: SRC });
    const all = Number((await state(page)).egraphLit);
    await page.evaluate(() => window.egraph.setFilter({ annotation: { namespace: 'acme.risk', key: 'score', value: '9' } }));
    await expect.poll(async () => Number((await state(page)).egraphLit)).toBeLessThan(all);
    await page.evaluate(() => window.egraph.setFilter({ annotation: null }));
    await expect.poll(async () => Number((await state(page)).egraphLit)).toBe(all);
    await page.locator('.egraph-ann-key').selectOption({ label: 'acme.tags · labels' });
    await page.locator('.egraph-ann-value').fill('hot');
    await expect.poll(async () => Number((await state(page)).egraphLit)).toBeLessThan(all);
  });
});
