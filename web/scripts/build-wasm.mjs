// Builds the engine for the browser: cargo (wasm32, release) then wasm-bindgen.
// The glue and the .wasm land in src/engine/pkg, which Vite bundles.
//
//   node scripts/build-wasm.mjs            release build
//   WURLD_WASM_PROFILE=dev node ...        faster to build, slower to run
//   WURLD_WASM_NAMES=1 node ...            keep function names, for readable panics
import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, statSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const web = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const root = resolve(web, '..')
const profile = process.env.WURLD_WASM_PROFILE === 'dev' ? 'dev' : 'release'
const targetDir = process.env.CARGO_TARGET_DIR ?? join(root, 'target')
const out = join(web, 'src/engine/pkg')
// The crate pins wasm-bindgen to this version; the CLI must match exactly.
const BINDGEN = '0.2.131'

function run(command, args, options = {}) {
  console.log(`> ${command} ${args.join(' ')}`)
  const result = spawnSync(command, args, { stdio: 'inherit', cwd: root, ...options })
  if (result.error) {
    console.error(`could not run ${command}: ${result.error.message}`)
    process.exit(1)
  }
  if (result.status !== 0) process.exit(result.status ?? 1)
}

const version = spawnSync('wasm-bindgen', ['--version'], { encoding: 'utf8' })
if (version.error || !version.stdout.includes(BINDGEN)) {
  console.error(
    `wasm-bindgen ${BINDGEN} is needed (found: ${version.stdout?.trim() || 'none'}).\n` +
      `  cargo install wasm-bindgen-cli --version ${BINDGEN} --locked`,
  )
  process.exit(1)
}

const cargo = ['build', '--target', 'wasm32-unknown-unknown', '-p', 'wurld-web']
if (profile === 'release') cargo.push('--release')
run('cargo', cargo)

const wasm = join(targetDir, 'wasm32-unknown-unknown', profile === 'release' ? 'release' : 'debug', 'wurld_web.wasm')
if (!existsSync(wasm)) {
  console.error(`cargo did not write ${wasm}`)
  process.exit(1)
}
mkdirSync(out, { recursive: true })
// Function names cost about a megabyte. A release build drops them unless
// WURLD_WASM_NAMES is set (they make a panic's stack readable).
const bindgen = ['--target', 'web', '--out-dir', out, '--out-name', 'wurld']
if (profile === 'release' && !process.env.WURLD_WASM_NAMES) bindgen.push('--remove-name-section', '--remove-producers-section')
run('wasm-bindgen', [...bindgen, wasm])

// Optional: binaryen shrinks the module further when it is installed.
const packed = join(out, 'wurld_bg.wasm')
if (profile === 'release' && spawnSync('wasm-opt', ['--version']).status === 0) {
  run('wasm-opt', ['-Os', '--enable-bulk-memory', '--enable-nontrapping-float-to-int', '-o', packed, packed])
}
console.log(`engine: ${(statSync(packed).size / 1048576).toFixed(2)} MB  ${packed}`)
