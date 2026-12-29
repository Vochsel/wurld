// Shared by the renderer and browser tests. One fresh browser per run, with
// no access to existing tabs or the user's Chrome profile.
import assert from 'node:assert/strict'
import { existsSync } from 'node:fs'
import { homedir } from 'node:os'
import puppeteer from 'puppeteer-core'

// Chrome for Testing is a separate app from the installed Chrome. A headless
// run of the installed Chrome takes over its Dock icon and link clicks, so
// prefer this one. Install it with:
//   npx @puppeteer/browsers install chrome@159.0.8154.113 --path ~/.cache/puppeteer
const testing =
  homedir() +
  '/.cache/puppeteer/chrome/mac_arm-159.0.8154.113/chrome-mac-arm64' +
  '/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing'

const chrome = [
  process.env.CHROME,
  testing,
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
  '/usr/bin/chromium-browser',
  process.env.PROGRAMFILES + '/Google/Chrome/Application/chrome.exe',
].find((path) => path && existsSync(path))

export async function browserTest(test, { width = 1280, height = 720 } = {}) {
  if (!chrome) throw new Error('Set CHROME to a local Chrome or Chromium executable')
  const browser = await puppeteer.launch({
    executablePath: chrome,
    headless: true,
    protocolTimeout: 180000,
    dumpio: !!process.env.CHROME_LOG,
    args: [
      '--enable-gpu',
      '--ignore-gpu-blocklist',
      '--hide-scrollbars',
      ...(process.platform === 'darwin' ? ['--use-angle=metal'] : []),
      ...(process.env.SWIFTSHADER ? ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] : []),
    ],
  })
  const errors = new Set()
  let interrupt
  const aborted = new Promise((resolve, reject) => {
    interrupt = reject
  })
  const report = (msg) => {
    if (!errors.has(msg)) console.error(msg)
    errors.add(msg)
    if (/CONTEXT_LOST_WEBGL|graphics context was lost/i.test(msg)) interrupt(new Error(msg))
  }
  try {
    const page = await browser.newPage()
    await page.setViewport({ width, height })
    page.on('console', (msg) => {
      if (
        msg.type() === 'error' ||
        /WebGL: (INVALID|CONTEXT_LOST)|could not be loaded|Trying to use \d+ texture units/.test(msg.text())
      )
        report(msg.text().slice(0, 2800))
      else if (msg.type() === 'warn') console.warn(msg.text().slice(0, 350))
    })
    page.on('pageerror', (error) => report(error.stack || error.message))
    page.on('response', (r) => {
      if (r.status() >= 400) report(r.status() + ' ' + r.url())
    })
    const base = process.env.BASE || 'http://127.0.0.1:' + (process.env.PORT || 5173) + '/'
    const open = async (params) => {
      const start = Date.now()
      await page.goto(base + params, { waitUntil: 'domcontentloaded' })
      await page.waitForFunction(() => window.ready || window.loadError, { timeout: 120000 })
      const result = await page.evaluate(() => window.loadError)
      if (result) throw new Error(result)
      console.log('Ready in ' + ((Date.now() - start) / 1000).toFixed(2) + ' s')
    }
    await Promise.race([test(page, open), aborted])
    if (errors.size) throw new Error(errors.size + ' errors during render')
  } finally {
    await browser.close()
  }
}

// The page drew something, with no WebGL error and nobody missing.
export async function drawn(page) {
  const result = await page.evaluate(() => {
    // A venue clears its picture once it's on the screen, so draw one to read.
    if (W.kind === 'venue') W.frame(0)
    const gl = W.rd.getContext()
    const image = new Uint8Array(4 * 20)
    gl.readPixels(
      gl.drawingBufferWidth / 2,
      gl.drawingBufferHeight / 2,
      20,
      1,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      image,
    )
    return {
      err: window.loadError ?? null,
      gl: gl.getError(),
      lost: gl.isContextLost(),
      bad: W.crowd?.failed || [],
      black: image.every((x, i) => i % 4 === 3 || !x),
    }
  })
  assert.deepEqual(result, { err: null, gl: 0, lost: false, bad: [], black: false })
}

// The controls fit the window, and no two pins on the map overlap.
export async function fits(page) {
  const issues = await page.evaluate(() => {
    const rect = (el) => el.getBoundingClientRect()
    const problem = []
    for (const el of document.querySelectorAll(
      '#bar button,#actions button,#map,#transport button,#credits',
    )) {
      const { width, left, top, right, bottom } = rect(el)
      if (width && (left < -0.5 || top < -0.5 || right > innerWidth + 0.5 || bottom > innerHeight + 0.5))
        problem.push(el.id + ' outside viewport')
    }
    const pins = [...document.querySelectorAll('#map-pins button')].map(rect).filter((r) => r.width > 0)
    for (const [i, a] of pins.entries())
      for (const b of pins.slice(i + 1)) {
        if (Math.hypot(a.x - b.x, a.y - b.y) < a.width - 1) problem.push('overlapping pins')
      }
    if (document.documentElement.scrollWidth > innerWidth) problem.push('page overflow')
    return problem
  })
  assert.deepEqual(issues, [])
}
