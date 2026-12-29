import { defineConfig } from 'vite'

export default defineConfig({
  base: './',
  // Two pages: the studio (index.html) and the viewer (viewer.html).
  build: { target: 'es2022', chunkSizeWarningLimit: 4096, rollupOptions: { input: ['index.html', 'viewer.html'] } },
  worker: { format: 'es' },
  // The script library lives in crates/wurld-script/js, outside this folder.
  server: { host: true, fs: { allow: ['..'] } },
})
