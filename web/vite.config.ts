import { defineConfig } from 'vite'

export default defineConfig({
  base: './',
  build: { target: 'es2022', chunkSizeWarningLimit: 4096 },
  worker: { format: 'es' },
  // The script library lives in crates/wurld-script/js, outside this folder.
  server: { host: true, fs: { allow: ['..'] } },
})
