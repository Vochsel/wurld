// Runs a WURLD script in this JavaScript engine: the browser's, or Node's.
// The `wurld` command does the same with its embedded engine (src/js.rs);
// both load the same `wurld.js`, so both make the same graph.
//
//   const host = new ScriptHost({ wurld, harden, math })   // source texts; math: { sin, cos, ... }
//   await host.init()
//   const result = await host.run('place.js', (path) => files[path])
//   result.ok ? result.graph, result.lines : result.error   // { file, line, column, message }
//
// Modules are loaded from blob URLs (data URLs in Node), with the specifiers of their imports
// rewritten in place (on the same line, so line numbers stand).

const IMPORT = /(\bfrom\s*|\bimport\s*)(["'])([^"'\n]+)\2/g

function resolve(from, specifier) {
  if (!specifier.startsWith('./') && !specifier.startsWith('../')) {
    throw new Error(`cannot import \`${specifier}\`: scripts import "wurld" and files beside them, like "./parts.js"`)
  }
  const parts = from.split('/')
  parts.pop()
  for (const part of specifier.split('/')) {
    if (part === '.' || part === '') continue
    if (part === '..') {
      if (!parts.length) throw new Error(`cannot import \`${specifier}\`: it is outside the library`)
      parts.pop()
    } else parts.push(part)
  }
  return parts.join('/')
}

// Node cannot import blob: URLs; it gets data: URLs, which need no revoking.
const NODE = typeof process !== 'undefined' && !!process.versions?.node && typeof window === 'undefined'
function moduleUrl(text) {
  if (NODE) return `data:text/javascript;base64,${Buffer.from(text, 'utf8').toString('base64')}`
  return URL.createObjectURL(new Blob([text], { type: 'text/javascript' }))
}
function release(url) {
  if (!NODE) URL.revokeObjectURL(url)
}

export class ScriptHost {
  constructor({ wurld, harden = '', math = null }) {
    this.sources = { wurld, harden }
    this.math = math
  }

  async init() {
    if (this.math) globalThis.__wurld_math = this.math
    Error.stackTraceLimit = 60
    this.libraryUrl = moduleUrl(this.sources.wurld)
    this.library = await import(/* @vite-ignore */ this.libraryUrl)
    // Indirect eval: the hardening runs in the global scope.
    if (this.sources.harden) (0, eval)(this.sources.harden)
  }

  /** Evaluates the script `entry`. `read(path)` gives a script's text (or a promise of it), or undefined. */
  async run(entry, read) {
    const names = new Map()
    const urls = new Map()
    const made = []
    const named = (where) => ({ ...where, file: names.get(where.file) ?? (where.file === this.libraryUrl ? 'wurld' : where.file) })
    const load = async (path, trail) => {
      if (urls.has(path)) return urls.get(path)
      if (trail.includes(path)) throw new Error(`${path} imports itself, through ${trail.join(' and ')}`)
      const source = await read(path)
      if (typeof source !== 'string') throw new Error(`there is no script ${path}`)
      const lint = this.library.__lint(source)
      if (lint) throw Object.assign(new Error('lint'), { where: { file: path, ...JSON.parse(lint) } })
      const wanted = [...source.matchAll(IMPORT)].map((m) => m[3])
      const targets = new Map()
      for (const specifier of wanted) {
        if (specifier === 'wurld') targets.set(specifier, this.libraryUrl)
        else {
          let target
          try {
            target = resolve(path, specifier)
          } catch (error) {
            throw Object.assign(error, { where: { file: path, line: source.slice(0, source.indexOf(specifier)).split('\n').length, column: 1, message: error.message } })
          }
          targets.set(specifier, await load(target, [...trail, path]))
        }
      }
      const text = source.replace(IMPORT, (_, lead, quote, specifier) => `${lead}${quote}${targets.get(specifier)}${quote}`)
      const url = moduleUrl(text)
      made.push(url)
      urls.set(path, url)
      names.set(url, path)
      return url
    }
    try {
      const url = await load(entry, [])
      const exported = await import(/* @vite-ignore */ url)
      const { graph, lines } = JSON.parse(this.library.__compile(exported))
      for (const name of Object.keys(lines)) lines[name] = named(lines[name])
      return { ok: true, graph, lines, files: [...urls.keys()].reverse() }
    } catch (error) {
      if (error?.where?.message) return { ok: false, error: error.where }
      const where = named(JSON.parse(this.library.__where(error)))
      // An engine's own syntax error has no position a script can read.
      if (!where.file || where.file.startsWith('blob:') || where.file.startsWith('data:')) Object.assign(where, { file: entry, line: 0, column: 0 })
      return { ok: false, error: where }
    } finally {
      for (const url of made) release(url)
    }
  }
}
