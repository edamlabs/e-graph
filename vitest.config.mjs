import { defineConfig } from 'vitest/config';

export default defineConfig({
  test: {
    include: ['tools/**/tests/**/*.test.mjs', 'renderer/tests/**/*.test.js'],
    passWithNoTests: false,
  },
});
