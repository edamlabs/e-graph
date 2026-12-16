// The demo serves the repository root so the page can fetch tests/resources/**/projection.json beside renderer/demo.
import { defineConfig } from 'vite';

export default defineConfig({
  root: '.',
  server: { port: 45173, strictPort: true, host: '127.0.0.1' },
  build: { rollupOptions: { input: 'renderer/demo/index.html' }, outDir: 'dist/demo', emptyOutDir: true },
});
