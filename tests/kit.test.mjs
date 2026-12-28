import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readdirSync } from 'node:fs'
import { resolve } from 'node:path'
import { build } from 'vite'

test('every extracted 3D module and worker bundles without the original repo', async () => {
  const files = readdirSync('src/kit', { recursive: true }).filter(
    (p) => p.endsWith('.js') && !p.endsWith('.worker.js'),
  )
  const result = await build({
    configFile: false,
    logLevel: 'warn',
    publicDir: false,
    build: {
      target: 'esnext',
      write: false,
      minify: false,
      rolldownOptions: {
        input: files.map((p) => resolve('src/kit', p)),
        preserveEntrySignatures: 'strict',
        onwarn(warning, report) {
          if (['UNRESOLVED_IMPORT', 'MISSING_EXPORT'].includes(warning.code)) throw new Error(warning.message)
          report(warning)
        },
      },
    },
  })
  const chunks = [result].flat().flatMap((o) => o.output)
  assert.equal(chunks.filter((o) => o.isEntry).length, files.length)
  const code = chunks
    .filter((o) => o.type === 'chunk')
    .map((o) => o.code)
    .join('\n')
  assert.doesNotMatch(code, /\/Users\/[^/]+\/dev\/mustard-music/)
})
