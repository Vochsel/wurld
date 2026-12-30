// Run the site's procedural builders off-screen, in Node. Only the survey
// compiler needs Three. The cooked files travel with the Rust place.
import { createServer } from 'vite'
import { readFileSync, writeFileSync, existsSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { resolve, join } from 'node:path'
import { forestPass } from './forest.mjs'
import { stoneExtraction } from './stone-extraction.mjs'
import { syncGraph } from './teven-views.mjs'
import { generateStructures } from './teven-structures.mjs'
import { generateChannels, generateGrade, generatePlanting } from './teven-land.mjs'
import { closeRoots } from './teven-roots.mjs'
import { stonePass } from './stone.mjs'
import { landscapePass } from './landscape.mjs'
import { swardPass } from './sward.mjs'

const web = fileURLToPath(new URL('../', import.meta.url))
const source = resolve(web, '../legacy')
const path = resolve(web, '../library/places/teven/survey')
const server = await createServer({
  configFile: false,
  root: join(web, 'src/explore'),
  publicDir: false,
  resolve: { dedupe: ['three'] },
  optimizeDeps: { noDiscovery: true },
  plugins: [forestPass(), stonePass(source), landscapePass(source), swardPass(), stoneExtraction(source)],
  server: { middlewareMode: true, watch: null, hmr: false, fs: { allow: [resolve(web, '..')] } },
})
try {
  const { compile } = await server.ssrLoadModule(join(web, 'scripts/teven-world.mjs'))
  const { generateTemplates } = await server.ssrLoadModule(join(web, 'scripts/teven-templates.mjs'))
  const { W, views, layers, forms } = await compile(JSON.parse(readFileSync(join(path, 'geo.json'))), Uint8Array.from(readFileSync(join(path, 'geo.bin'))).buffer)
  const graph = readFileSync(join(path, '../place.json'), 'utf8')
  const rims = new Map()
  const trees = generateTemplates(forms, rims)
  layers.roots = closeRoots(W.trees.list, forms, rims, W.ground.height)
  const files = {
    '../place.json': Buffer.from(syncGraph(graph, views, W.plan.ponds[0], forms, layers, W.actorSites)),
    'trees.bin': trees,
    'stands.bin': generatePlanting(W.trees.list, forms),
    'terrain.bin': generateGrade(W.ground),
    'channels.bin': generateChannels(W.ground.creeks),
    'structures.bin': generateStructures(layers),
  }
  console.log(W.trees.list.length, 'trees and shrubs')
  for (const [file, data] of Object.entries(files)) {
    const to = join(path, file)
    const matches = existsSync(to) && readFileSync(to).equals(data)
    if (!matches) {
      if (process.argv.includes('--check')) throw new Error('Run npm run sync:teven to update ' + file)
      writeFileSync(to, data)
    }
    console.log(file, data.length, matches ? 'verified' : 'written')
  }
} finally {
  await server.close()
}
