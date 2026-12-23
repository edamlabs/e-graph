// The demo serves the repository root so the page can fetch tests/resources/**/projection.json beside renderer/demo.
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';

export default defineConfig({
  root: fileURLToPath(new URL('..', import.meta.url)),
  // Downloaded repositories, build output and work files are never watched: they hold tens of thousands of files.
  server: { port: 45173, strictPort: true, host: '127.0.0.1', watch: { ignored: ['**/tests/resources/domains/code/repos/**', '**/.ergon/**', '**/target/**', '**/.serena/**'] } },
  build: { rollupOptions: { input: 'renderer/demo/index.html' }, outDir: 'dist/demo', emptyOutDir: true },
});
