import { defineConfig } from 'vite'

export default defineConfig({
  // Keep links portable under a subdirectory, including lazy Earth and actor assets.
  base: './',
  // Frame captures, reconstruction data and the in-progress MP4 can
  // change many times per second. Only reload when source files change.
  server: { watch: { ignored: ['**/.cache/**', '**/shots/**'] } },
  build: {
    rolldownOptions: {
      output: {
        codeSplitting: {
          groups: [
            { name: 'mocap', test: /[\\/]players[\\/]captures\.json$/ },
            { name: 'geometry', test: /node_modules[\\/]three[\\/]build[\\/]three\.core\.js/ },
            { name: 'webgl', test: /node_modules[\\/]three[\\/]build[\\/]three\.module\.js/ },
          ],
        },
      },
    },
  },
})
