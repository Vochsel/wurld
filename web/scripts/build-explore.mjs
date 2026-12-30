// Build the Three.js landscapes as an isolated site. The source tree stays
// read-only, and opening Studio or the Rust viewer never loads Three.js.
import { copyFileSync, mkdirSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { build } from 'vite'

const web = fileURLToPath(new URL('../', import.meta.url))
const source = resolve(web, '../legacy')
const outDir = join(web, 'public/explore')
await build({
  root: join(web, 'src/explore'),
  configFile: false,
  base: './',
  publicDir: join(source, 'public'),
  // Imports from outside web/ must resolve to the packages in web/package-lock.json.
  resolve: { dedupe: ['three', 'n8ao', 'postprocessing'] },
  build: {
    outDir,
    emptyOutDir: true,
    target: 'es2022',
    chunkSizeWarningLimit: 1500,
    rollupOptions: {
      output: {
        manualChunks(id) {
          if (id.endsWith('/players/captures.json')) return 'mocap'
          if (id.includes('/three/build/')) return 'three'
        },
      },
    },
  },
})
const stills = join(outDir, 'stills')
mkdirSync(stills)
for (const name of ['teven', 'fernwater', 'warrenview', 'canopy', 'terrace']) {
  copyFileSync(join(source, 'docs', name + '.jpg'), join(stills, name + '.jpg'))
}
