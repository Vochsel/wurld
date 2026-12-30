// Build the Three.js landscapes as an isolated site. The source tree stays
// read-only, and opening Studio or the Rust viewer never loads Three.js.
import { copyFileSync, mkdirSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { build } from 'vite'
import { landscapePass } from './landscape.mjs'
import { forestPass } from './forest.mjs'
import { stonePass } from './stone.mjs'
import { swardPass } from './sward.mjs'

const web = fileURLToPath(new URL('../', import.meta.url))
const source = resolve(web, '../legacy')
const outDir = join(web, 'public/explore')

// The archived renderers have separate final passes. Install the shared
// transform in those passes only. Refuse to build if a hook moves, since
// applying two contrast curves would alter every material on the site.
function displayPass() {
  const settings = join(source, 'src/engine/world.js')
  const landscape = join(source, 'src/engine/post.js')
  const venue = join(source, 'src/kit/look.js')
  return {
    name: 'wurld-display',
    transform(code, id) {
      if (id !== landscape && id !== venue && id !== settings) return
      const replace = (match, next) => {
        if (code.split(match).length !== 2) this.error('Expected exactly one ' + match + ' in ' + id)
        code = code.replace(match, next)
      }
      if (id === settings) {
        // Retain the pinhole in smooth mode, and all explicit aperture settings.
        replace('settings.fstop ?? (smooth ? 0 : 2.1)', 'settings.fstop ?? (smooth ? 0 : 4)')
        return code
      }
      const useDisplay = "import { display, displayUniforms } from '/display.js'"
      if (id === landscape) {
        replace("import { display } from '../kit/world/display.js'", useDisplay)
        replace('uExposure: { value: 1 }', '...displayUniforms, uExposure: { value: 1 }')
        // Keep sharpening, bloom, vignetting and grain. Drop the S-curve
        // and saturation pass the landscape applied to encoded sRGB.
        const start = 'c=displayColour(c,vec3(0.),0.,uExposure);'
        const end = 'float n=h12(gl_FragCoord'
        const first = code.indexOf(start)
        const last = code.indexOf(end, first)
        if (first < 0 || last < 0) this.error('Missing landscape display pass')
        return "import '/stone.js'\n" + code.slice(0, first + start.length) + '\n      ' + code.slice(last)
      }
      replace("import { display } from './world/display.js'", useDisplay)
      replace('const U = { exposure:', 'const U = { ...displayUniforms, exposure:')
      return code
    },
  }
}

await build({
  root: join(web, 'src/explore'),
  configFile: false,
  plugins: [displayPass(), landscapePass(source), stonePass(source), swardPass(), forestPass()],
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
  copyFileSync(join(web, 'src/explore/stills', name + '.jpg'), join(stills, name + '.jpg'))
}
