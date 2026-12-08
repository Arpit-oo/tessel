/// <reference types="vitest/config" />
import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import pkg from './package.json' with { type: 'json' };

const host = 'http://127.0.0.1:7420';

/**
 * Bountiful Lyrics (git submodule, `git submodule update --init`) is consumed from source, unchanged.
 * Its font imports (`@fontsource/...`) resolve from this package's node_modules: the submodule has
 * none of its own.
 */
/** A file URL next to this config as a file system path (`/C:/x` → `C:/x` on Windows). */
const local = (rel: string) => decodeURIComponent(new URL(rel, import.meta.url).pathname).replace(/^\/([A-Za-z]:)/, '$1');
const bountiful = local('../vendor/bountiful-lyrics/packages/core/src');
const modules = local('./node_modules');

export default defineConfig({
  plugins: [svelte()],
  define: { __APP_VERSION__: JSON.stringify(pkg.version) },
  resolve: {
    alias: [
      { find: /^@bountiful\/core$/, replacement: `${bountiful}/index.ts` },
      { find: /^@bountiful\/core\/(.*)$/, replacement: `${bountiful}/$1` },
      { find: /^(@fontsource(?:-variable)?\/.*)$/, replacement: `${modules}/$1` },
    ],
  },
  server: {
    host: true,
    fs: { allow: ['.', '../vendor/bountiful-lyrics'] },
    proxy: {
      '/api': host,
      '/media': host,
      '/art': host,
      '/ws': { target: host, ws: true },
    },
  },
  // The full Lucide set is one lazy chunk (~120 kB gzip) so any config icon name works offline.
  build: { outDir: 'dist', emptyOutDir: true, target: 'es2022', chunkSizeWarningLimit: 600 },
  test: { environment: 'node', include: ['src/**/*.test.ts'] },
});
