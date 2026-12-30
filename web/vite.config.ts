import { defineConfig } from 'vite'

export default defineConfig({
  base: './',
  // Vite's HTML fallback normally sends a directory inside public/ to
  // the homepage. Follow the same relative links as the static host.
  plugins: [
    {
      name: 'explore-index',
      configureServer(server) {
        server.middlewares.use((req, _res, next) => {
          req.url = req.url?.replace(/^\/explore\/(?=\?|$)/, '/explore/index.html')
          next()
        })
      },
    },
  ],
  // Three pages: the landing page (index.html), the studio (studio.html) and the viewer (viewer.html).
  build: { target: 'es2022', chunkSizeWarningLimit: 4096, rollupOptions: { input: ['index.html', 'studio.html', 'viewer.html'] } },
  worker: { format: 'es' },
  // The script library lives in crates/wurld-script/js, outside this folder.
  server: { host: true, fs: { allow: ['..'] } },
})
