// Copies library/ into public/library and writes public/library/index.json,
// the list the studio's library browser and loader work from.
//
// The index holds each asset's and place's header and parameters, the stories
// shot in each place, and every data file (surveys, characters, motions) with
// its size, so the app can fetch exactly what a graph needs.
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join, relative, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'

const web = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const library = resolve(web, '../library')
const out = join(web, 'public/library')

function walk(dir) {
  const files = []
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.name.startsWith('.')) continue
    const path = join(dir, entry.name)
    if (entry.isDirectory()) files.push(...walk(path))
    else files.push(path)
  }
  return files.sort()
}

const rel = (path) => relative(library, path).split(sep).join('/')
const index = { wurld: 1, assets: [], places: [], stories: [], scripts: [], data: [], problems: [] }

for (const path of existsSync(library) ? walk(library) : []) {
  const name = rel(path)
  if (name.endsWith('.js')) {
    // A graph written as code. The `.json` beside it is its compiled form, and
    // is what the engine loads; the studio opens the script.
    index.scripts.push(name)
    continue
  }
  if (!name.endsWith('.json')) {
    index.data.push({ path: name, bytes: statSync(path).size })
    continue
  }
  let doc
  try {
    doc = JSON.parse(readFileSync(path, 'utf8'))
  } catch (error) {
    index.problems.push({ path: name, message: String(error.message ?? error) })
    continue
  }
  if (doc?.kind === 'asset' || doc?.kind === 'place') {
    const entry = {
      id: doc.meta?.id ?? name,
      name: doc.meta?.name || doc.meta?.id || name,
      path: name,
      category: doc.meta?.category ?? '',
      tags: doc.meta?.tags ?? [],
      description: doc.meta?.description ?? '',
      licence: doc.meta?.licence ?? '',
      author: doc.meta?.author ?? '',
      source: doc.meta?.source ?? '',
      params: doc.params ?? [],
      inputs: doc.inputs ?? [],
      nodes: Object.keys(doc.nodes ?? {}).length,
    }
    if (doc.kind === 'asset') {
      entry.bounds = doc.meta?.bounds ?? null
      index.assets.push(entry)
    } else {
      const folder = dirname(name)
      entry.stories = (doc.place?.stories ?? []).map((s) => `${folder}/${s}`)
      entry.survey = doc.place?.survey ?? null
      index.places.push(entry)
    }
  } else if (Array.isArray(doc?.beats)) {
    const shots = doc.beats.flatMap((b) => b.shots ?? [])
    index.stories.push({
      id: doc.id ?? name,
      title: doc.title ?? doc.id ?? name,
      path: name,
      fps: doc.fps ?? 24,
      shots: shots.length,
      duration: shots.reduce((sum, s) => sum + (s.duration ?? 0), 0),
      places: [...new Set(shots.map((s) => s.place).filter(Boolean))],
    })
  } else {
    // Plain JSON that a node reads, such as a survey's geo.json.
    index.data.push({ path: name, bytes: statSync(path).size })
  }
}

for (const entry of [...index.assets, ...index.places]) {
  const script = entry.path.replace(/\.json$/, '.js')
  if (index.scripts.includes(script)) entry.script = script
}

rmSync(out, { recursive: true, force: true })
mkdirSync(out, { recursive: true })
if (existsSync(library)) cpSync(library, out, { recursive: true })
writeFileSync(join(out, 'index.json'), JSON.stringify(index))
// The types of the script library, for editors outside the studio.
cpSync(resolve(web, '../crates/wurld-script/js/wurld.d.ts'), join(web, 'public/wurld.d.ts'))
const bytes = index.data.reduce((sum, d) => sum + d.bytes, 0)
console.log(
  `library: ${index.assets.length} assets, ${index.places.length} places, ${index.stories.length} stories, ${index.scripts.length} scripts, ` +
    `${index.data.length} data files (${(bytes / 1048576).toFixed(1)} MB)`,
)
for (const problem of index.problems) console.warn(`  skipped ${problem.path}: ${problem.message}`)
