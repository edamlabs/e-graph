import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  test: {
    // The repository root, wherever vitest runs from: the tool tests live under tests/, never in the checkouts of tests/resources/domains/code/repos.
    root: fileURLToPath(new URL('..', import.meta.url)),
    include: ['tests/acceptance/**/tests/**/*.test.mjs', 'tests/resources/{domains/code/convert,synth}/tests/**/*.test.mjs', 'renderer/tests/**/*.test.js', 'tests/vocabulary/tests/**/*.test.mjs'],
    passWithNoTests: false,
  },
});
