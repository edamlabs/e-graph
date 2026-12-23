// What every spec needs: open a dataset in the demo and wait until it is drawn, read the renderer's state, record a measure.
import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';

/** The real repositories under regression (tests/resources/domains/code/repos.json). */
export const REPOS = JSON.parse(readFileSync(new URL('../resources/domains/code/repos.json', import.meta.url), 'utf8')).repos.filter((r) => r.dataset !== false);
export const SYNTH = '/renderer/demo/data/synth/graph.json';

export const projectionUrl = (name) => `/tests/resources/domains/code/archify/${name}/projection.json`;

/** Open the demo on a projection (`src`) or a graph through the wasm core (`graph`, its `view` beside it unless given), and wait for the first draw. */
export const open = async (page, { src, graph, view, depth, locale } = {}) => {
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('console', (m) => m.type() === 'error' && !/favicon/.test(m.text()) && errors.push(m.text()));
  const q = new URLSearchParams({ ...(src && { src }), ...(graph && { graph }), ...(view && { view }), ...(depth && { depth: String(depth) }), ...(locale && { locale }) });
  await page.goto(`/renderer/demo/index.html?${q}`);
  await expect(page.locator('[data-egraph-consistent]')).toHaveAttribute('data-egraph-consistent', /true|false/, { timeout: 45_000 });
  return { errors };
};

/** The renderer's root dataset and camera, read in one evaluate. */
export const state = (page) =>
  page.evaluate(() => {
    const root = document.querySelector('[data-egraph-consistent]');
    return { ...root.dataset, camera: window.egraph?.camera?.() ?? null };
  });

/** Record a measured value with its bar, for the acceptance report. */
export const measure = (name, value, unit, bar) => test.info().annotations.push({ type: 'measure', description: JSON.stringify({ name, value, unit, bar }) });

/** The canvas centre, for pointer gestures. */
export const centre = async (page) => {
  const box = await page.locator('canvas').boundingBox();
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
};
