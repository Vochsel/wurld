// Make the neutral measurements for landmarks.py without a running viewer.
// The projection maps the eye line to row 500 at 0.3 mm per pixel.
import { browserTest } from '../tools/browser.mjs'
import { readFileSync, writeFileSync } from 'node:fs'

const args = process.argv.slice(2)
const actors = args.length ? args : ['1', '2', '3', '4', '5', '6']
if (actors.some((x) => !/^[1-6]$/.test(x))) throw new Error('Expected actor numbers from 1 to 6')
const path = '.cache/portraits/neutral'
const files = new Map([
  ['/', ['text/html', '<!doctype html><title>Portrait calibration</title><link rel="icon" href="data:,">']],
  ['/three.module.js', ['text/javascript', readFileSync('node_modules/three/build/three.module.js')]],
  ['/three.core.js', ['text/javascript', readFileSync('node_modules/three/build/three.core.js')]],
])
for (const id of actors) {
  const base = 'Fairway_0' + id
  for (const [ext, type] of [
    ['bin', 'application/octet-stream'],
    ['webp', 'image/webp'],
  ]) {
    const name = base + '.' + ext
    files.set('/' + name, [type, readFileSync(path + '/' + name)])
  }
}

await browserTest(
  async (page) => {
    // Serve only the requested in-memory measurements in a fresh profile.
    await page.setRequestInterception(true)
    page.on('request', (req) => {
      const file = files.get(new URL(req.url()).pathname)
      if (file) return req.respond({ status: 200, contentType: file[0], body: file[1] })
      return req.abort()
    })
    await page.goto('http://127.0.0.1/')
    await page.evaluate(async () => {
      const T = await import('/three.module.js')
      const rd = new T.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true })
      rd.setSize(1000, 1000)
      const scene = new T.Scene()
      scene.background = new T.Color('#888588')
      const light = new T.DirectionalLight('#fff8ef', 1.7)
      light.position.set(-3, 8, 5)
      scene.add(new T.HemisphereLight('#ebfaff', '#ffdfcf', 2), light)
      window.portrait = async (id) => {
        const base = '/Fairway_0' + id
        const [d, tex] = await Promise.all([
          fetch(base + '.bin').then((r) => r.arrayBuffer()),
          new T.TextureLoader().loadAsync(base + '.webp'),
        ])
        const n = new DataView(d).getUint32(0, true),
          h = JSON.parse(new TextDecoder().decode(new Uint8Array(d, 4, n)))
        for (const p of h.parts) h[p.k] = new window[p.t](d, 4 + n + p.at, p.n)
        if (h.camera)
          throw new Error('Expected a neutral base. Run figures/players.py --neutral --rays 0 first.')
        const pos = Float32Array.from(
          h.pos,
          (v, j) => h.lo[j % 3] + (v / 65535) * (h.hi[j % 3] - h.lo[j % 3]),
        )
        // Relax the hair from its under-cap pose before measuring the face.
        for (let j = 0; j < h.heads; j++)
          if (h.kind[j] === 2 && h.uv[j * 2] < 33100)
            for (let k = 0; k < 3; k++) pos[j * 3 + k] += (h.most * h.face[j * 9 + k]) / 127
        const g = new T.BufferGeometry()
        g.setAttribute('position', new T.BufferAttribute(pos, 3))
        g.setAttribute('normal', new T.BufferAttribute(h.nor, 3, true))
        g.setAttribute('uv', new T.BufferAttribute(h.uv, 2, true))
        g.setIndex(new T.BufferAttribute(h.tri0, 1))
        tex.flipY = false
        tex.colorSpace = T.SRGBColorSpace
        tex.needsUpdate = true
        const mat = new T.MeshStandardMaterial({
          map: tex,
          roughness: 0.88,
          alphaTest: 0.315,
          side: T.DoubleSide,
        })
        const model = new T.Mesh(g, mat)
        scene.add(model)
        const cam = new T.OrthographicCamera(-0.15, 0.15, 0.15, -0.15, 0.01, 5)
        const [, , , cz, cy] = h.cap
        cam.position.set(0, 0.001 * (cy - 32), 0.001 * cz + 2)
        cam.lookAt(0, 0.001 * (cy - 32), 0.001 * cz)
        rd.render(scene, cam)
        scene.remove(model)
        tex.dispose()
        g.dispose()
        mat.dispose()
        return rd.domElement.toDataURL().split(',')[1]
      }
    })
    for (const id of actors) {
      const r = await page.evaluate((x) => window.portrait(x), id)
      const output = path + '/base' + id + '.png'
      writeFileSync(output, Buffer.from(r, 'base64'))
      console.log(output)
    }
  },
  { width: 1000, height: 1000 },
)
