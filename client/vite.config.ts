/// <reference types="vitest/config" />
import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import pkg from './package.json' with { type: 'json' };

const host = 'http://127.0.0.1:7420';

export default defineConfig({
  plugins: [svelte()],
  define: { __APP_VERSION__: JSON.stringify(pkg.version) },
  server: {
    host: true,
    proxy: {
      '/api': host,
      '/media': host,
      '/ws': { target: host, ws: true },
    },
  },
  // The full Lucide set is one lazy chunk (~120 kB gzip) so any config icon name works offline.
  build: { outDir: 'dist', emptyOutDir: true, target: 'es2022', chunkSizeWarningLimit: 600 },
  test: { environment: 'node', include: ['src/**/*.test.ts'] },
});
