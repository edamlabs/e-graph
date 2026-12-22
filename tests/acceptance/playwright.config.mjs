import { defineConfig, devices } from '@playwright/test';

const PORT = 45175;

export default defineConfig({
  testDir: '.',
  testMatch: '*.spec.mjs',
  outputDir: 'results',
  fullyParallel: true,
  // Two browsers at most: each holds a GPU context, and the machine is shared.
  workers: 2,
  timeout: 60_000,
  expect: { timeout: 15_000 },
  reporter: [['list'], ['./support/reporter.mjs']],
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    viewport: { width: 1400, height: 850 },
    screenshot: 'only-on-failure',
    ...devices['Desktop Chrome'],
    launchOptions: { args: ['--enable-gpu', '--ignore-gpu-blocklist', '--use-angle=default'] },
  },
  projects: [
    { name: 'cases', testIgnore: 'performance.spec.mjs' },
    // Measured alone, after the cases, so no other browser shares the GPU.
    { name: 'performance', testMatch: 'performance.spec.mjs', dependencies: ['cases'], fullyParallel: false },
  ],
  webServer: {
    command: `npx vite -c renderer/vite.config.mjs --port ${PORT} --strictPort --bypass-lock`,
    cwd: '../..',
    url: `http://127.0.0.1:${PORT}/renderer/demo/index.html`,
    reuseExistingServer: !process.env.CI,
    timeout: 60_000,
  },
});
