// Checks that the wasm build computes the same results as the native build.
//
//   cargo build --target wasm32-unknown-unknown -p wurld-web
//   node tools/check-wasm.mjs
//
// It loads the raw module (this one plain export needs no wasm-bindgen glue)
// and calls `wurld_digest_matches`, which hashes noise, random numbers,
// expression maths and a cooked graph, and compares the hash with the
// constant that `cargo test -p wurld-web` pins natively.
import { readFile } from 'node:fs/promises'

const path = process.argv[2] ?? new URL('../target/wasm32-unknown-unknown/debug/wurld_web.wasm', import.meta.url)
const module = await WebAssembly.compile(await readFile(path))
// The digest never calls the bindgen imports; stub them all.
const imports = {}
for (const { module: from, name, kind } of WebAssembly.Module.imports(module)) {
  if (kind !== 'function') throw new Error(`unexpected ${kind} import ${from}.${name}`)
  ;(imports[from] ??= {})[name] = () => {
    throw new Error(`the digest called the import ${from}.${name}`)
  }
}
const { exports } = await WebAssembly.instantiate(module, imports)
if (exports.wurld_digest_matches() !== 1) {
  console.error('FAILED: the wasm build does not reproduce the native results')
  process.exit(1)
}
console.log('ok: wasm results are identical to native')
