// Script parity: Node evaluates the pinned scripts with the same `wurld.js`
// the `wurld` command embeds, and WURLD's maths from the wasm engine, and must
// get the graph hashes the native build pinned in
// crates/wurld-script/tests/hashes.json.
//
//   npm run wasm && node test/parity.mjs
import { readFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import init, { graphHash, scriptMath, scriptMathNames } from '../src/engine/pkg/wurld.js'
import { ScriptHost } from '../../crates/wurld-script/js/host.js'

const here = dirname(fileURLToPath(import.meta.url))
const root = resolve(here, '../..')
const crate = resolve(root, 'crates/wurld-script')
const text = (path) => readFileSync(path, 'utf8')

await init({ module_or_path: readFileSync(resolve(here, '../src/engine/pkg/wurld_bg.wasm')) })
const math = {}
scriptMathNames().split(' ').forEach((name, op) => (math[name] = (a, b) => scriptMath(op, a, b ?? 0)))
const host = new ScriptHost({ wurld: text(resolve(crate, 'js/wurld.js')), harden: text(resolve(crate, 'js/harden.js')), math })
await host.init()

const pinned = JSON.parse(text(resolve(crate, 'tests/hashes.json')))
let failed = 0
for (const [name, want] of Object.entries(pinned)) {
  // Scripts see paths under their root: the library, or the folder of the test script.
  const base = name.startsWith('library/') ? resolve(root, 'library') : resolve(crate, dirname(name))
  const entry = name.startsWith('library/') ? name.slice('library/'.length) : name.split('/').pop()
  const result = await host.run(entry, (path) => {
    try {
      return text(resolve(base, path))
    } catch {
      return undefined
    }
  })
  const got = result.ok ? graphHash(JSON.stringify(result.graph)) : `${result.error.file}:${result.error.line}: ${result.error.message}`
  console.log(`${got === want ? '  ok  ' : ' FAIL '} ${name}  ${got}${got === want ? '' : `  (native: ${want})`}`)
  if (got !== want) failed++
}

// Mistakes are reported with the script's line here as they are natively.
const bad = await host.run('bad.js', () => 'import { grid, graph } from "wurld"\nconst g = grid({\n  sizee: 1 })\nexport default graph({ output: g })\n')
const where = bad.ok ? 'no error' : `${bad.error.file}:${bad.error.line}: ${bad.error.message}`
const expected = 'bad.js:2: grid: unknown parameter `sizee`; did you mean `size`?'
console.log(`${where === expected ? '  ok  ' : ' FAIL '} errors name the script line (${where})`)
if (where !== expected) failed++

console.log(failed ? `\n${failed} script(s) differ from the native build.` : '\nScripts make the same graphs here as natively.')
process.exit(failed ? 1 : 0)
