import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';
import { fileURLToPath, URL } from 'node:url';

export default defineConfig({
  base: process.env.GITHUB_PAGES === 'true' ? '/remotif/' : '/',
  root: fileURLToPath(new URL('.', import.meta.url)),
  publicDir: fileURLToPath(new URL('./public', import.meta.url)),
  // Separate dep cache so the landing and the phone app dev servers can run side by side.
  cacheDir: fileURLToPath(new URL('../node_modules/.vite-landing', import.meta.url)),
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('../src', import.meta.url)),
    },
  },
  server: {
    host: true,
    port: 5174,
    fs: {
      allow: [
        fileURLToPath(new URL('..', import.meta.url)),
        fileURLToPath(new URL('../..', import.meta.url)),
      ],
    },
  },
  preview: {
    host: true,
    port: 4174,
  },
  build: {
    target: 'es2022',
    outDir: fileURLToPath(new URL('../dist-landing', import.meta.url)),
    emptyOutDir: true,
    sourcemap: false,
  },
});
