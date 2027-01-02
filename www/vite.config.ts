import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import wasm from 'vite-plugin-wasm';
import topLevelAwait from 'vite-plugin-top-level-await';
import { readFileSync } from 'node:fs';
import { fileURLToPath, URL } from 'node:url';

const { version } = JSON.parse(
  readFileSync(new URL('../pkg/package.json', import.meta.url), 'utf8'),
);

// https://vite.dev/config/
export default defineConfig({
  define: { __SVGTIDY_VERSION__: JSON.stringify(version) },
  resolve: {
    alias: {
      svgtidy: fileURLToPath(new URL('../pkg/svgtidy.js', import.meta.url)),
    },
  },
  plugins: [
    react(),
    wasm(),
    topLevelAwait()
  ]
})
