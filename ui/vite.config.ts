import { fileURLToPath } from 'node:url';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vitest/config';

const here = fileURLToPath(new URL('.', import.meta.url));

export default defineConfig({
  root: here,
  // Relative asset paths, so the same build works from the app's local protocol and from a file server.
  base: './',
  plugins: [svelte()],
  clearScreen: false,
  server: { host: '127.0.0.1', port: 1420, strictPort: true },
  preview: { host: '127.0.0.1', port: 1421, strictPort: true },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    // WebView2 is evergreen and Windows 11 only, so there is no old engine to cater for.
    target: 'chrome130',
    sourcemap: false,
  },
  test: {
    environment: 'node',
    include: ['src/**/*.test.ts'],
    // Some tests load a page, which is compiled first: on a busy computer that alone can take longer than the usual 5 seconds.
    testTimeout: 20_000,
  },
});
