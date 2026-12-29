// npm run test:browser. Exercise the built site using a temporary local server.
import assert from 'node:assert/strict'
import { preview } from 'vite'
import { browserTest } from './browser.mjs'
import { IMPACT, puttDuration, puttLength, radius } from '../src/engine/ball.js'
import groundCameras from '../worlds/teven/ground-views.json' with { type: 'json' }

// Test the final graded surface. The original elevation grid does not
// capture the tiers or the slope encountered by the ball near the cup.
function sampleNinth({ views, impact, duration, radius }) {
  const { height, dist } = W.ground
  const [x, z] = W.plan.holes[8].pin
  const pin = W.cam.position.clone().set(x, height(x, z), z)
  const cameras = views.map(({ eye, up, aim, fov, aspect }) => {
    const [w, h] = aspect.split(':').map(Number)
    const camera = W.cam.clone()
    camera.position.fromArray(eye)
    camera.up.fromArray(up)
    camera.aspect = w / h
    camera.fov = fov
    camera.zoom = 1
    camera.clearViewOffset()
    camera.lookAt(...aim)
    camera.updateMatrixWorld()
    const screen = pin.clone().project(camera)
    return [(screen.x + 1) / 2, (1 - screen.y) / 2]
  })
  let length = 0,
    slope = 0,
    margin = Infinity,
    first,
    last
  for (let i = 0; i <= 126; i++) {
    const ball = W.crowd.puttAt(9, impact + (duration * i) / 126)
    first ??= ball
    const run = Math.hypot(x - ball.x, z - ball.z)
    margin = Math.min(margin, -dist.green(ball.x, ball.z))
    if (Math.abs(ball.y - radius - height(ball.x, ball.z)) > 1e-5) throw Error('Ball off the green')
    if (last) {
      const d = Math.hypot(last.x - ball.x, last.z - ball.z)
      if (d > 1e-5) slope = Math.max(slope, Math.abs(ball.y - last.y) / d)
      length += d
      if (run > Math.hypot(x - last.x, z - last.z) + 1e-5) throw Error('Putt reversed')
    }
    last = ball
  }
  return { cameras, margin, slope, length, rise: pin.y - first.y + radius }
}

// Check complete laps in the actual world. The test samples the body,
// trolley and front wheel, including the return bends and loop seam.
function sampleWalks() {
  const nearby = new Map()
  const cell = (x, z) => Math.floor(x / 5) * 4096 + Math.floor(z / 5)
  for (const [x, , z] of W.trees.list) {
    if (Math.abs(x) > 260 || Math.abs(z) > 300) continue
    const key = cell(x, z)
    if (!nearby.has(key)) nearby.set(key, [])
    nearby.get(key).push([x, z])
  }
  let terrain = 4,
    gap = 4,
    trunk = 4,
    speed = 0,
    turn = 0,
    last = []
  for (let j = 0; j <= 4000; j++) {
    const players = W.crowd.walkAt(j / 10)
    const seen = []
    for (const [i, p] of players.entries()) {
      const { x, z, bx, bz, a } = p
      const previous = last[i]
      if (previous) {
        speed = Math.max(
          speed,
          10 * Math.hypot(x - previous.x, z - previous.z),
          10 * Math.hypot(bx - previous.bx, bz - previous.bz),
        )
        const delta = a - previous.a
        turn = Math.max(turn, 10 * Math.abs(Math.atan2(Math.sin(delta), Math.cos(delta))))
      }
      const parts = [
        [x, z, 0.44],
        [bx, bz, 0.52],
        [bx + 0.62 * Math.sin(a), bz + 0.62 * Math.cos(a), 0.19],
      ]
      for (const [u, v, r] of parts) {
        const key = cell(u, v)
        for (let a = -1; a <= 1; a++)
          for (let b = -1; b <= 1; b++) {
            const around = nearby.get(key + 4096 * a + b)
            if (around) for (const [tx, tz] of around) trunk = Math.min(trunk, Math.hypot(u - tx, v - tz))
          }
        for (const [s, t, radius] of seen) gap = Math.min(gap, Math.hypot(u - s, v - t) - r - radius)
        for (const layer of ['bed', 'water', 'bunker', 'green', 'tee'])
          terrain = Math.min(terrain, W.ground.dist[layer](u, v) - r)
      }
      seen.push(...parts)
    }
    last = players
  }
  return { players: last.length, speed, turn, trunk, terrain, gap }
}

const server = await preview({ preview: { host: '127.0.0.1', port: 0, open: false } })
process.env.BASE = server.resolvedUrls.local[0]
const base = new URL(process.env.BASE)
try {
  await browserTest(
    async (page, open) => {
      const requested = [],
        outside = []
      const motionAssets = () => requested.filter((path) => /\/(?:mocap|golf)-[^/]+\.js$/.test(path))
      page.on('request', (req) => {
        const u = new URL(req.url())
        if (u.protocol === 'http:' || u.protocol === 'https:') {
          if (u.origin !== base.origin) outside.push(u.href)
          requested.push(u.pathname)
        }
      })
      const ready = async (fn, ...args) => page.waitForFunction(fn, { timeout: 90000 }, ...args)
      const phase = async (name) => {
        try {
          await page.waitForFunction((v) => app.phase === v, { timeout: name === 'out' ? 60000 : 8000 }, name)
        } catch (error) {
          const state = await page.evaluate(() => [
            app.phase,
            app.current.key,
            document.activeElement?.id,
            window.loadError,
          ])
          throw new Error('Expected ' + name + ', found ' + JSON.stringify(state), { cause: error })
        }
      }
      const checkGL = async () => {
        const result = await page.evaluate(() => {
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
      const clear = async () => ready(() => !W.crowd?.waiting)
      const key = (k) => page.keyboard.press(k)
      const click = (s) => page.click(s)
      const camera = () => page.evaluate(() => [...W.cam.position.toArray(), W.cam.fov])
      const checkFit = async () => {
        const issues = await page.evaluate(() => {
          const rect = (el) => el.getBoundingClientRect()
          const problem = []
          for (const el of document.querySelectorAll(
            '#bar button,#actions button,#map,#transport button,#credits',
          )) {
            const { width, left, top, right, bottom } = rect(el)
            if (
              width &&
              (left < -0.5 || top < -0.5 || right > innerWidth + 0.5 || bottom > innerHeight + 0.5)
            )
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
      await open('?quality=auto&ratio=1')
      await phase('ground')
      const stats = await page.evaluate(() => {
        const overhead = W.scene.getObjectByName('Overhead wires')
        const lines = overhead.geometry
        lines.computeBoundingBox()
        // Check the lengths between mesh rings, where a camera can pass
        // closer to the wire than to any of its individual vertices.
        const { spans, radius } = overhead.userData.conductors
        const segments = spans.flatMap((path) =>
          path.slice(1).map((b, i) => {
            const a = path[i],
              delta = b.clone().sub(a)
            return { a, delta, lengthSq: delta.lengthSq() }
          }),
        )
        const toEye = W.cam.position.clone()
        const paths = Object.entries(app.views.tees).flatMap(([tee, round]) =>
          round.stops.map(({ route, key }) => {
            let last,
              dir,
              min = Infinity,
              turn = 0,
              speed = 0,
              wire = 10
            for (let i = 0; i <= 240; i++) {
              const { eye, aim } = route.frame(i / 240)
              min = Math.min(min, eye.y - W.floor(eye.x, eye.z))
              if (lines.boundingBox.distanceToPoint(eye) < wire) {
                for (const { a, delta, lengthSq } of segments) {
                  const t = Math.max(0, Math.min(1, toEye.subVectors(eye, a).dot(delta) / lengthSq))
                  wire = Math.min(wire, toEye.addScaledVector(delta, -t).length() - radius)
                }
              }
              const d = aim.clone().sub(eye).normalize()
              if (last) {
                speed = Math.max(speed, (last.distanceTo(eye) * 240) / route.duration)
                turn = Math.max(turn, (((dir.angleTo(d) * 180) / Math.PI) * 240) / route.duration)
              }
              last = eye
              dir = d
            }
            return { key, tee, min, speed, turn, wire, duration: route.duration }
          }),
        )
        return { paths, trees: W.trees.list.length }
      })
      assert.equal(stats.paths.length, 18)
      assert(stats.trees > 25000)
      for (const p of stats.paths)
        assert(p.min > 4.45 && p.speed < 13.5 && p.turn < 26 && p.wire > 3, JSON.stringify(p))
      const times = stats.paths.map((p) => p.duration)
      console.log(
        stats.trees,
        'trees,',
        Math.round(times.reduce((a, b) => a + b, 0)),
        's of flights,',
        Math.min(...stats.paths.map((p) => p.min)).toFixed(2),
        'm above ground,',
        Math.min(...stats.paths.map((p) => p.wire)).toFixed(2),
        'm from wires at sampled positions',
      )
      await clear()
      await checkFit()
      await checkGL()
      const paths = await page.evaluate(sampleWalks)
      console.log('400 s of walking and trolley paths', paths)
      assert.equal(paths.players, 9)
      assert(paths.speed < 1.8 && paths.turn < 1.1)
      assert(paths.trunk > 2 && paths.terrain > 0 && paths.gap > 0)
      const home = await camera()
      assert(!requested.some((p) => p.startsWith('/earth/')))
      assert(motionAssets().length > 0, 'Expected motion data with the Fairway cast')
      await click('#choose')
      await click('[data-tees=white]')
      await click('#holes [data-view="2"]')
      assert.equal(new URL(page.url()).searchParams.get('tees'), 'white')
      assert.deepEqual(
        await page.evaluate(() => [
          app.current.hole.par,
          app.current.metres,
          app.views.active,
          app.views.stops[8].metres,
        ]),
        [3, 150, 'white', 114],
      )
      await click('#fly')
      await phase('playing')
      await click('#end')
      await phase('ground')
      await click('#map')
      await checkFit()
      await click('#map-pins [data-view="9"]')
      assert.equal(await page.evaluate(() => app.current.metres), 114)
      await click('#choose')
      await click('[data-tees=black]')
      assert.equal(await page.evaluate(() => app.current.metres), 151)
      assert.equal(new URL(page.url()).searchParams.get('tees'), 'black')
      await click('[data-view="creek"]')
      await ready(() => W.water.userData.waves.active && W.water.userData.mirror.draws > 0)
      await clear()
      const surface = await page.evaluate(() => {
        const { waves, mirror, uniforms, drift } = W.water.userData
        window.previousStep = waves.steps
        return {
          resolution: mirror.reflection.width,
          weight: uniforms.uReflectWeight.value,
          floating: drift.mesh.count,
          eye: mirror.mirror.position.y,
        }
      })
      assert(surface.resolution > 256 && surface.weight > 0.76 && surface.floating > 0)
      assert(surface.eye < (await page.evaluate(() => W.cam.position.y)))
      await page.mouse.click(540, 437)
      await ready(() => W.water.userData.waves.steps > window.previousStep)
      const wave = await page.evaluate(() => {
        const { waves, ripple } = W.water.userData
        const splashes = []
        const listener = { splash: (...point) => splashes.push(point) }
        const hit = [0, -0.29, 0.33].some((x) =>
          [-0.38, -0.61, -0.81].some((y) => ripple(W.cam, x, y, W.floor, listener)),
        )
        const steps = waves.steps
        W.frame(1 / 32)
        const state = waves.states[waves.steps % 2]
        const pixels = new Uint16Array(state.width * state.height * 4)
        W.rd.readRenderTargetPixels(state, 0, 0, state.width, state.height, pixels)
        let wet = 0,
          crest = 0
        for (let q = 0; q < pixels.length; q += 4) {
          if (pixels[q + 3]) wet++
          const bits = pixels[q] & 32767
          const power = bits >> 10
          const value =
            power === 0
              ? (bits & 1023) / 16777216
              : power === 31
                ? Infinity
                : (1 + (bits & 1023) / 1024) * 2 ** (power - 15)
          crest = Math.max(crest, value)
        }
        return { hit, splashes, crest, wet, steps: waves.steps - steps }
      })
      assert(
        wave.hit && wave.wet > 40 && wave.steps >= 1 && wave.crest > 0.003 && wave.crest < 0.15,
        JSON.stringify(wave),
      )
      assert(
        wave.splashes.length === 1 &&
          wave.splashes[0].length === 3 &&
          wave.splashes[0].every(Number.isFinite),
      )
      console.log('Creek reflection and tap wave passed', wave)
      await checkGL()
      await click('#choose')
      await click('[data-view="grass"]')
      const height = await page.evaluate(() => W.cam.position.y - W.floor(W.cam.position.x, W.cam.position.z))
      assert(Math.abs(height - 0.19) < 1e-4)
      await click('#choose')
      await click('[data-view="canopy"]')
      await ready(() => W.trees.twigs.drawn > 20)
      await checkGL()
      await click('#choose')
      await click('[data-view="tee"]')
      await clear()
      await ready(() => W.crowd.drawn[0] > 0)
      assert.equal(await page.evaluate(() => app.current.key), 'tee')
      assert(
        await page.evaluate(() => {
          const hats = W.scene.getObjectByName('Golf caps')
          return (
            hats?.count > 0 &&
            hats.instanceMatrix.array.every(Number.isFinite) &&
            Math.abs(W.cam.focus - W.cam.position.distanceTo(app.focus)) < 0.01
          )
        }),
      )
      await checkGL()
      assert.equal(await page.$eval('#fly span', (b) => b.textContent), 'Follow ball')
      await click('#fly')
      await phase('playing')
      await click('#toggle')
      await phase('paused')
      const seekDrive = async (tick) => {
        const time = await page.$eval(
          '#seek',
          (b, target) => {
            b.value = target
            b.dispatchEvent(new Event('input'))
            return W.time
          },
          tick,
        )
        await ready((t) => W.time > t + 0.1, time)
        return page.evaluate(() => {
          const contact = W.ground.uniforms.uBallContact.value
          const ball = W.cam.position.clone().set(contact.x, contact.y, contact.z)
          const error = Math.abs(W.cam.focus - W.cam.position.distanceTo(ball))
          const { clock, step } = W.crowd.action
          return {
            clock,
            step,
            error,
            radius: contact.w,
            ball: ball.toArray(),
            screen: ball.project(W.cam).toArray(),
          }
        })
      }
      // This replay lasts 16 s. Bracket the 1.55 s strike while
      // paused and make sure the ball leaves at full launch speed.
      const readyToHit = await seekDrive(96)
      const launch = await seekDrive(99)
      const travel = Math.hypot(...launch.ball.map((x, i) => x - readyToHit.ball[i]))
      assert(travel > 1.25 && travel < 1.59, 'ball moved ' + travel + ' m at launch')
      assert(launch.error < 0.001)
      const high = await seekDrive(403)
      assert.equal(high.step, 0)
      assert(high.error < 0.001 && Math.abs(high.radius - radius) < 1e-5, JSON.stringify(high))
      assert(Math.abs(high.screen[0]) < 0.4 && Math.abs(high.screen[1]) < 0.85)
      const landing = await seekDrive(740)
      assert(landing.ball[1] < high.ball[1] - 5 && landing.error < 0.001)
      assert.deepEqual((await seekDrive(403)).ball, high.ball)
      await click('#toggle')
      await ready((clock) => W.crowd.action.clock > clock, high.clock)
      await click('#end')
      await phase('ground')
      assert(await page.evaluate(() => !W.crowd.action && app.current.key === 'tee'))
      console.log('Drive replay, ball focus and scrubbing passed')
      await click('#choose')
      await click('[data-view="putting"]')
      await ready(() => !W.crowd.waiting && W.crowd.drawn[0] > 0)
      const putt = await page.evaluate(sampleNinth, {
        views: groundCameras.slice(0, 2),
        impact: IMPACT,
        duration: puttDuration,
        radius,
      })
      assert(putt.margin > 0.6 && putt.slope < 0.035 && Math.abs(putt.rise) < 0.035, JSON.stringify(putt))
      assert(Math.abs(putt.length - puttLength + 0.02986) < 1e-4)
      for (const [i, [w, h, u, v]] of [
        [600, 800, 119, 494],
        [1024, 576, 51, 423],
      ].entries()) {
        const [x, y] = putt.cameras[i]
        assert(Math.hypot(w * x - u, h * y - v) < 30, JSON.stringify(putt))
      }
      console.log('Ninth green and cup', putt)
      await checkGL()
      await click('#choose')
      await click('[data-view="chip"]')
      await ready(() => !W.crowd.waiting && W.crowd.drawn[0] > 0)
      await checkGL()
      await click('#choose')
      await click('[data-view="walk"]')
      await clear()
      const walking = await page.evaluate(() => W.time)
      await ready((t) => W.time > t + 0.27, walking)
      assert(await page.evaluate(() => app.current.pose.eye.distanceTo(W.cam.position) < 1e-4))
      await checkGL()
      await page.mouse.move(500, 260)
      await page.mouse.down()
      await page.mouse.move(542, 264, { steps: 3 })
      await page.mouse.up()
      const stopped = await camera()
      const manual = await page.evaluate(() => W.time)
      await ready((t) => W.time > t + 0.27, manual)
      assert.deepEqual(await camera(), stopped)
      await key('r')
      await ready(() => app.current.pose.eye.distanceTo(W.cam.position) < 1e-4)
      for (const key of ['shop', 'bar', 'terrace']) {
        await click('#choose')
        await click('[data-view="' + key + '"]')
        await clear()
        await checkGL()
      }
      console.log('Tee, green, chip, walking camera and clubhouse views passed')
      await key('0')
      await click('#fly')
      await phase('playing')
      assert.equal(await page.evaluate(() => W.crowd.action?.take), 'drive')
      await click('#skip')
      assert.equal(await page.evaluate(() => app.current.key), '2')
      assert(await page.evaluate(() => !W.crowd.action))
      await key('Space')
      await phase('paused')
      await page.$eval('#seek', (b) => {
        b.value = 974
        b.dispatchEvent(new Event('input'))
      })
      assert.equal(await page.evaluate(() => app.current.key), '9')
      await click('#end')
      await phase('ground')
      assert.deepEqual(await camera(), home)
      for (let i = 1; i <= 9; i++) {
        await key(String(i))
        assert.equal(new URL(page.url()).searchParams.get('hole'), String(i))
        await click('#fly')
        await phase('playing')
        await click('#toggle')
        await phase('paused')
        await page.$eval('#seek', (b) => {
          b.value = 1000
          b.dispatchEvent(new Event('input'))
        })
        assert.equal(await page.$eval('#toggle', (b) => b.title), 'Replay')
        await click('#end')
      }
      console.log('Individual flights and replay passed')
      await click('#next')
      assert.equal(await page.evaluate(() => app.current.key), '1')
      await click('#prev')
      assert.equal(await page.evaluate(() => app.current.key), '9')
      await key('0')
      await page.mouse.move(521, 268)
      await page.mouse.down()
      await page.mouse.move(610, 246, { steps: 5 })
      await page.mouse.up()
      assert.notDeepEqual(await camera(), home)
      await click('#reset')
      assert.deepEqual(await camera(), home)
      await page.keyboard.down('w')
      await ready((x) => Math.abs(W.cam.position.x - x) > 0.06, home[0])
      await page.keyboard.up('w')
      await key('r')
      await click('#clock')
      await click('#times button:nth-child(2)')
      await ready(() => W.hour > 11 && W.hour < 14)
      const setDay = (day) =>
        page.$eval(
          '#calendar',
          (b, value) => {
            b.value = value
            b.dispatchEvent(new Event('change'))
          },
          day,
        )
      const year = await page.evaluate(() => W.plan.start.day)
      const direction = await page.evaluate(
        () => W.sun.lights[0].position.clone().sub(W.sun.lights[0].target.position).normalize().z,
      )
      await setDay('2026-06-22')
      await ready(() => W.plan.start.offset === 10)
      assert(
        await page.evaluate(
          (z) =>
            Math.abs(
              W.sun.lights[0].position.clone().sub(W.sun.lights[0].target.position).normalize().z - z,
            ) > 0.24,
          direction,
        ),
      )
      await page.select('#weather', 'mist')
      await ready(() => W.weather === 'mist' && W.post.mist.uMist.value > 0.22)
      assert.equal(await page.evaluate(() => new URL(location.href).searchParams.get('weather')), 'mist')
      await page.select('#weather', 'showers')
      await ready(() => W.weather === 'showers')
      assert(await page.evaluate(() => W.conditions.wet > 0.8 && W.conditions.rain === 0))
      await page.select('#weather', 'rain')
      await ready(() => W.weather === 'rain' && document.querySelector('#rain').textContent.includes('mm/h'))
      assert(await page.$eval('#wind', (e) => e.textContent.includes('km/h')))
      const clock = await page.evaluate(() => W.time)
      await page.select('#weather', 'passing')
      await ready(() => W.weather === 'passing')
      // Seek in simulation time. Civil time and the selected date stay fixed.
      await page.evaluate(() => {
        W.time = 42
      })
      await ready(() => W.conditions.deck > 0.95 && W.conditions.rain > 0.6)
      await checkGL()
      await page.evaluate(() => {
        W.time = 88
      })
      await ready(
        () =>
          W.conditions.rain === 0 &&
          W.conditions.deck === 0 &&
          document.querySelector('#rain').textContent === 'Sunbreak',
      )
      assert(await page.evaluate(() => W.conditions.wet > 0.5))
      await page.evaluate((t) => {
        W.time = t
      }, clock)
      await checkGL()
      await setDay(year)
      await page.select('#weather', 'coastal')
      await ready(() => W.plan.start.offset === 11 && W.weather === 'coastal')
      await page.$eval('#hour', (b) => {
        b.value = 438
        b.dispatchEvent(new Event('input'))
      })
      await ready(() => W.hour === 7.3)
      console.log('Date, weather, hour and time zone passed')
      await key('Escape')
      await click('#help')
      await click('#hide')
      assert(await page.$eval('#hud', (e) => e.hidden))
      await click('#stage')
      assert(!(await page.$eval('#hud', (e) => e.hidden)))
      assert(!requested.some((p) => p.endsWith('.flac')))
      await click('#sound')
      await ready(() => document.querySelector('#sound').getAttribute('aria-busy') === 'false')
      assert(await page.evaluate(() => !!W.sound))
      assert.equal(new Set(requested.filter((p) => p.endsWith('.flac'))).size, 9)
      await key('g')
      await phase('out')
      await click('#finish')
      await phase('orbit')
      await ready(() => !document.getElementById('marker').hidden)
      await checkGL()
      assert(requested.includes('/earth/teven-terrain.webp'))
      await click('#marker')
      await phase('in')
      await click('#finish')
      await phase('ground')
      assert((await camera()).every((v, i) => Math.abs(v - home[i]) < 0.002))
      await key('m')
      assert(
        await page.evaluate(
          () => !W.sound && document.querySelector('#sound').getAttribute('aria-pressed') === 'false',
        ),
      )
      await checkGL()
      console.log('Teven, golfers, all nine flights, clock, sound, navigation and Earth round trip passed')
      for (const [width, height] of [
        [390, 844],
        [320, 640],
        [844, 390],
        [741, 345],
      ]) {
        await page.setViewport({ width, height, isMobile: true, hasTouch: true, deviceScaleFactor: 1 })
        await ready(() => window.app && window.ready)
        await key('5')
        await click('#clock')
        assert(
          await page.evaluate(() => {
            const w = document.getElementById('day')
            return !w.hidden && w.scrollWidth <= w.clientWidth + 1 && w.scrollHeight <= w.clientHeight + 1
          }),
        )
        await key('Escape')
        await checkFit()
        await click('#map')
        await ready(() => document.querySelector('#map-pins button').style.left)
        await checkFit()
        await click('#map-pins [data-view="4"]')
        assert.equal(await page.evaluate(() => app.current.key), '4')
        await click('#fly')
        await phase('playing')
        await checkFit()
        await click('#end')
        await key('0')
      }
      console.log('Touch layouts and course map passed')
      requested.length = 0
      await open('?world=fernwater&seed=0&quality=smooth&hour=7.313526')
      assert.equal(await page.evaluate(() => W.settings.seed), 0)
      assert.equal(await page.evaluate(() => W.id), 'fernwater')
      await click('#sound')
      await ready(() => document.querySelector('#sound').getAttribute('aria-busy') === 'false')
      assert(await page.evaluate(() => !!W.sound))
      assert.equal(new Set(requested.filter((p) => p.endsWith('.flac'))).size, 7)
      await click('#clock')
      await page.select('#weather', 'rain')
      await ready(() => W.weather === 'rain' && W.conditions.rain > 0)
      assert.equal(await page.evaluate(() => W.hour), 7.313526)
      assert.equal(await page.evaluate(() => new URL(location.href).searchParams.get('hour')), '7.313526')
      await key('Escape')
      await click('#fly')
      await phase('playing')
      await checkGL()
      await key('Escape')
      await phase('ground')
      await key('m')
      assert(await page.evaluate(() => !W.sound))
      assert.equal(await page.$('#globe'), null)
      assert(!requested.some((p) => /^\/(earth|people|worlds)\//.test(p)))
      assert.deepEqual(motionAssets(), [])
      const shape = () => page.evaluate(() => [W.trees.list.length, W.ground.height(54, 33)])
      const first = await shape()
      await click('#brand')
      await Promise.all([
        page.waitForNavigation({ waitUntil: 'domcontentloaded' }),
        click('#worlds .shuffle'),
      ])
      await ready(() => window.ready)
      assert.notDeepEqual(await shape(), first)
      requested.length = 0
      await open('?people=0&hole=9&quality=smooth&fly')
      await phase('playing')
      await key('Escape')
      await phase('ground')
      assert.equal(await page.evaluate(() => app.current.key), '9')
      assert(!new URL(page.url()).searchParams.has('fly'))
      assert.equal(await page.$('[data-view="tee"]'), null)
      assert(!requested.some((p) => p.startsWith('/people/')))
      assert.deepEqual(motionAssets(), [])
      await checkGL()
      assert.deepEqual(outside, [])
      console.log('Procedural world, seed changes, actor opt-out and local-only asset requests passed')
    },
    { width: 1080, height: 608 },
  )
} finally {
  server.httpServer.closeAllConnections()
  await server.close()
}
