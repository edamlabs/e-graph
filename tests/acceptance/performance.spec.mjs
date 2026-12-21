import { expect, test } from '@playwright/test';
import { SYNTH, measure, open } from './support.mjs';

// 24 fps: the floor for motion read as smooth; measured on whatever GPU the run has, named in the report.
const FPS = { direction: 'lower', threshold: 24 };
const REPROJECT = { direction: 'upper', threshold: 2000 };

test.describe('performance on the deep code base', { tag: '@performance' }, () => {
  test.describe.configure({ mode: 'serial' });

  test('frame rate while turning', async ({ page }) => {
    await open(page, { graph: SYNTH });
    await page.waitForTimeout(3000);
    const fps = await page.evaluate(
      () =>
        new Promise((done) => {
          let n = 0;
          const t0 = performance.now();
          const tick = () => (++n, performance.now() - t0 < 3000 ? requestAnimationFrame(tick) : done((n * 1000) / (performance.now() - t0)));
          requestAnimationFrame(tick);
        }),
    );
    const gpu = await page.evaluate(() => {
      const gl = document.createElement('canvas').getContext('webgl2');
      const info = gl?.getExtension('WEBGL_debug_renderer_info');
      return info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : 'unknown';
    });
    test.info().annotations.push({ type: 'gpu', description: gpu });
    // A software rasteriser (CI without a GPU) measures the CPU, not the renderer: reported, not judged.
    const software = /swiftshader|llvmpipe|software/i.test(gpu);
    measure('fps', Math.round(fps), 'fps', software ? { direction: 'reported' } : FPS);
    if (!software) expect(fps).toBeGreaterThanOrEqual(FPS.threshold);
  });

  test('unfold: click to redrawn', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await open(page, { graph: SYNTH, depth: 2 });
    await page.locator('.egraph-lbl.folded:visible').first().click();
    const t0 = Date.now();
    await page.getByRole('button', { name: 'Unfold contents' }).click();
    await expect(page.locator('nav span').last()).toContainText('open 1');
    const ms = Date.now() - t0;
    measure('reproject', ms, 'ms', REPROJECT);
    expect(ms).toBeLessThanOrEqual(REPROJECT.threshold);
  });
});
