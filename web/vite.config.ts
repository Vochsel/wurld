import { defineConfig } from 'vite'

export default defineConfig({
  base: './',
  // Three pages: the landing page (index.html), the studio (studio.html) and the viewer (viewer.html).
  build: { target: 'es2022', chunkSizeWarningLimit: 4096, rollupOptions: { input: ['index.html', 'studio.html', 'viewer.html'] } },
  worker: { format: 'es' },
  // The script library lives in crates/wurld-script/js, outside this folder.
  server: { host: true, fs: { allow: ['..'] } },
})
