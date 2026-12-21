import { expect, test } from '@playwright/test';
import { SYNTH, centre, open, projectionUrl, state } from './support.mjs';

const lit = async (page) => Number((await state(page)).egraphLit);

test.describe('camera', { tag: '@interaction' }, () => {
  test('wheel zooms in and out, clamped to its limits; double-click goes home', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await open(page, { src: projectionUrl('archify') });
    const c = await centre(page);
    await page.mouse.move(c.x, c.y);
    const home = (await state(page)).camera;
    await page.mouse.wheel(0, -300);
    await expect.poll(async () => (await state(page)).camera.dist).toBeLessThan(home.dist);
    for (let i = 0; i < 60; i++) await page.mouse.wheel(0, -300);
    const near = (await state(page)).camera.dist;
    expect(near).toBeGreaterThanOrEqual(home.dist * 0.28 - 1e-9);
    for (let i = 0; i < 80; i++) await page.mouse.wheel(0, 300);
    const far = (await state(page)).camera.dist;
    expect(far).toBeLessThanOrEqual(home.dist * 2.2 + 1e-9);
    await page.mouse.dblclick(c.x, c.y);
    await expect.poll(async () => (await state(page)).camera.dist).toBeCloseTo(home.dist, 6);
  });

  test('dragging turns the model', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await open(page, { src: projectionUrl('archify') });
    const c = await centre(page);
    const before = (await state(page)).camera;
    await page.mouse.move(c.x, c.y);
    await page.mouse.down();
    await page.mouse.move(c.x + 120, c.y + 40, { steps: 6 });
    await page.mouse.up();
    const after = (await state(page)).camera;
    expect(after.theta).not.toBeCloseTo(before.theta, 3);
    expect(after.phi).not.toBeCloseTo(before.phi, 3);
  });

  test('reduced motion: no idle turn', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await open(page, { src: projectionUrl('aivo') });
    const a = (await state(page)).camera.theta;
    await page.waitForTimeout(3500);
    expect((await state(page)).camera.theta).toBe(a);
  });

  test('without reduced motion the model turns when idle', async ({ page }) => {
    await open(page, { src: projectionUrl('aivo') });
    const a = (await state(page)).camera.theta;
    await expect.poll(async () => (await state(page)).camera.theta, { timeout: 10_000 }).not.toBe(a);
  });
});

test.describe('selection', { tag: '@interaction' }, () => {
  test('a label selects its container; Escape and Clear selection let go', async ({ page }) => {
    await open(page, { src: projectionUrl('aivo') });
    await page.locator('.egraph-lbl', { hasText: /^models$/ }).click();
    await expect(page.locator('[data-egraph-selection]')).toHaveAttribute('data-egraph-selection', /^container:\d+$/);
    await page.keyboard.press('Escape');
    await expect(page.locator('[data-egraph-selection]')).toHaveAttribute('data-egraph-selection', '');
    await page.locator('.egraph-lbl', { hasText: /^models$/ }).click();
    await page.getByRole('button', { name: 'Clear selection' }).click();
    await expect(page.locator('[data-egraph-selection]')).toHaveAttribute('data-egraph-selection', '');
  });

  test('a signal in the panel selects the signal', async ({ page }) => {
    await open(page, { src: projectionUrl('aivo') });
    await page.getByRole('button', { name: /Module cycle/ }).click();
    await expect(page.locator('[data-egraph-selection]')).toHaveAttribute('data-egraph-selection', /^signal:\d+$/);
  });
});

test.describe('search', { tag: '@interaction' }, () => {
  test('a name lists its matches, dims the rest, Enter selects the first', async ({ page }) => {
    await open(page, { src: projectionUrl('aivo') });
    const all = await lit(page);
    await page.getByRole('searchbox').fill('logic');
    await expect(page.locator('.egraph-hits')).toContainText('1 match');
    await expect.poll(() => lit(page)).toBeLessThan(all);
    await page.getByRole('searchbox').press('Enter');
    await expect(page.locator('.egraph-title')).toHaveText('logic');
  });

  test('a path fragment matches by path; nothing matching says so; Escape clears', async ({ page }) => {
    await open(page, { src: projectionUrl('langchain-core') });
    const all = await lit(page);
    await page.getByRole('searchbox').fill('langchain_core/');
    await expect(page.locator('.egraph-hits .egraph-rel').first()).toBeVisible();
    await page.getByRole('searchbox').fill('zzz-no-such');
    await expect(page.locator('.egraph-hits')).toContainText('No container matches');
    await page.getByRole('searchbox').press('Escape');
    await expect.poll(() => lit(page)).toBe(all);
  });

  test('on the deep code base, top-level containers come first', async ({ page }) => {
    await open(page, { graph: SYNTH });
    await page.getByRole('searchbox').fill('core');
    const first = page.locator('.egraph-hits .egraph-rel').first();
    await expect(first).toBeVisible();
    const path = await first.locator('em').textContent();
    expect(path.split('/').length).toBeLessThanOrEqual(2);
  });
});

test.describe('filters', { tag: '@interaction' }, () => {
  test('a severity chip dims everything that is not that severity; hide mode hides it', async ({ page }) => {
    await open(page, { src: projectionUrl('aivo') });
    const all = await lit(page);
    await page.locator('.egraph-chip[data-value="warning"]').click();
    await expect.poll(() => lit(page)).toBeLessThan(all);
    const dimmed = await lit(page);
    expect(dimmed).toBeGreaterThan(0);
    await page.getByRole('button', { name: 'Hide the rest' }).click();
    await expect.poll(() => lit(page)).toBe(dimmed);
    await page.locator('.egraph-chip[data-value="warning"]').click();
    await expect.poll(() => lit(page)).toBe(all);
  });

  test('a kind chip on the code base keeps only that kind lit', async ({ page }) => {
    await open(page, { graph: SYNTH });
    const all = await lit(page);
    await page.locator('.egraph-chip[data-value="Class"]').click();
    await expect.poll(() => lit(page)).toBeLessThan(all);
  });

  test('search and filter combine', async ({ page }) => {
    await open(page, { src: projectionUrl('aivo') });
    await page.locator('.egraph-chip[data-value="warning"]').click();
    await expect.poll(() => lit(page)).toBeGreaterThan(0);
    const severityOnly = await lit(page);
    await page.getByRole('searchbox').fill('models');
    await expect.poll(() => lit(page)).toBeLessThan(severityOnly);
  });
});

test.describe('fold', { tag: '@interaction' }, () => {
  const count = async (page) => Number((await page.locator('nav span').last().textContent()).match(/^(\d+) containers/)[1]);

  test('unfolding a container shows its children, keeps its totals and its selection; folding returns', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await open(page, { graph: SYNTH, depth: 2 });
    const before = await count(page);
    await page.locator('.egraph-lbl.folded:visible').first().click();
    const name = await page.locator('.egraph-title').textContent();
    const totals = await page.locator('aside .egraph-tiles').first().textContent();
    await page.getByRole('button', { name: 'Unfold contents' }).click();
    await expect.poll(() => count(page)).toBeGreaterThan(before);
    await expect(page.locator('.egraph-title')).toHaveText(name);
    expect(await page.locator('aside .egraph-tiles').first().textContent()).toBe(totals);
    await expect(page.locator('nav span').last()).toContainText('open 1');
    await page.getByRole('button', { name: 'Fold contents' }).click();
    await expect.poll(() => count(page)).toBe(before);
    await expect(page.locator('nav span').last()).toContainText('open 0');
  });

  test('a deeper cut shows more containers', async ({ page }) => {
    await open(page, { graph: SYNTH, depth: 1 });
    const shallow = await count(page);
    await open(page, { graph: SYNTH, depth: 3 });
    expect(await count(page)).toBeGreaterThan(shallow);
  });
});

test.describe('strategy', { tag: '@interaction' }, () => {
  test('the selector re-projects through the core and keeps the cut; a bare projection has none', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await open(page, { graph: SYNTH, depth: 2 });
    const picker = page.locator('select.egraph-strategy');
    await expect(picker).toHaveValue('dependency-layers');
    await page.locator('.egraph-lbl.folded:visible').first().click();
    await page.getByRole('button', { name: 'Unfold contents' }).click();
    await expect(page.locator('nav span').last()).toContainText('open 1');
    await page.getByRole('button', { name: 'Clear selection' }).click();
    await picker.selectOption('flow');
    await expect(picker).toHaveValue('flow');
    await expect(page.locator('nav span').last()).toContainText('open 1');
    await open(page, { src: projectionUrl('archify') });
    await expect(page.locator('select.egraph-strategy')).toHaveCount(0);
  });
});
