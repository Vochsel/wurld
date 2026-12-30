// Run after npm run explore, with Playwright and a WebGL2 browser.
// node test/explore.mjs [--url https://…/] [--stills <directory>] [--only <name>] [--survey]
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parseArgs } from 'node:util'
import { preview } from 'vite'
import { compareSurvey } from './teven-survey.mjs'

const { values: { url, stills, only, survey } } = parseArgs({
  options: { survey: { type: 'boolean' }, url: { type: 'string' }, stills: { type: 'string' }, only: { type: 'string' } },
})
const { chromium } = await import('playwright').catch(() => createRequire(import.meta.url)('playwright'))
const views = {
  teven: 'world=teven',
  fernwater: 'world=fernwater',
  warrenview: 'world=warrenview&view=corner&hour=20.4',
  canopy: 'world=teven&view=canopy&hour=9.65',
  terrace: 'world=teven&view=terrace&hour=12.56&weather=passing&at=42',
}
if (only) assert.ok(Object.hasOwn(views, only), 'Unknown scene ' + only)
const browser = await chromium.launch({
  executablePath: process.env.CHROME,
  args: process.platform === 'darwin' ? ['--use-angle=metal', '--enable-gpu'] : [],
})
let server
try {
  if (!url) {
    server = await preview({
      configFile: false,
      root: fileURLToPath(new URL('../', import.meta.url)),
      build: { outDir: 'public' },
      preview: { host: '127.0.0.1', port: 0 },
    })
  }
  const base = new URL('explore/index.html', url || server.resolvedUrls.local[0])
  if (stills) mkdirSync(stills, { recursive: true })
  for (const [name, query] of Object.entries(views)) {
    if (only ? name !== only : !stills && (name === 'canopy' || name === 'terrace')) continue
    const width = stills ? (name === 'teven' ? 1920 : 1536) : 960
    const page = await browser.newPage({ viewport: { width, height: width * 9 / 16 } })
    const errors = []
    page.setDefaultTimeout(120000)
    page.on('pageerror', error => errors.push(error.message))
    page.on('response', r => { if (!r.ok() && r.status() >= 400) errors.push(r.status() + ' ' + r.url()) })
    page.on('console', message => {
      // WebGL can report failed draws as warnings, even with a valid program.
      if (message.type() === 'error' || /GL_INVALID|GL_OUT_OF_MEMORY/.test(message.text())) errors.push(message.text())
    })
    await page.goto(base + '?' + query + '&still&ratio=1')
    await page.waitForFunction(() => window.ready || window.loadError)
    assert.equal(await page.evaluate(() => window.loadError), undefined, name + ' failed to open')
    await page.evaluate(async frames => {
      window.W.post?.forget?.()
      await window.settleFrame(frames)
    }, stills ? 48 : 5)
    if (survey && name === 'teven') await compareSurvey(page)
    const image = await page.screenshot({ type: 'jpeg', quality: 91 })
    // Check the composited canvas. A failed sampler binding can leave a black
    // frame despite a successful load and a non-empty scene.
    const range = await page.evaluate(async encoded => {
      const response = await fetch('data:image/jpeg;base64,' + encoded)
      const bitmap = await createImageBitmap(await response.blob())
      const canvas = new OffscreenCanvas(64, 36)
      const ctx = canvas.getContext('2d')
      ctx.drawImage(bitmap, 0, 0, 64, 36)
      bitmap.close()
      const pixels = ctx.getImageData(0, 0, 64, 36).data
      const green = pixels.filter((_, i) => i % 4 === 1)
      return Math.max(...green) - Math.min(...green)
    }, image.toString('base64'))
    assert.deepEqual(errors, [])
    assert.ok(range > 32, name + ' has no visible image')
    if (stills) writeFileSync(join(stills, name + '.jpg'), image)
    console.log(name, 'rendered, green channel range', range)
    await page.close()
  }
} finally {
  await browser.close()
  await server?.close()
}
