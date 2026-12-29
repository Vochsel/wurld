import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { metadata } from '../tools/sound.mjs'
import { reels } from '../tools/film-cache.mjs'
import { exposure, tour, timing } from '../tools/tour.mjs'
import { abandonEncode, validateEdit, isCupHold, validatePackets } from '../tools/movie.mjs'
import { contrast, strikeOffset } from '../tools/check-drive.mjs'
import { ballFlight, IMPACT, puttDuration, radius, trajectory } from '../src/engine/swing.js'
import { indexSurvey } from '../src/engine/geo.js'
import { plan } from '../worlds/teven/recipe.js'
import { ballAge, chipTime, pitchTime, strokeClock } from '../src/engine/players/mocap.js'

import { PerspectiveCamera, Vector3 } from 'three'
import { planFilm } from '../src/engine/film.js'
import { views } from '../worlds/teven/views.js'
import { black } from '../worlds/teven/card.js'

const pars = [3, 4, 3, 4, 3, 4, 4, 3, 3]
function course(people = true) {
  return {
    id: 'teven',
    settings: { people, legacy: people === 'legacy' },
    plan: {
      holes: pars.map((par, i) => ({
        n: i + 1,
        par,
        tee: [0, 0],
        pin: [0, 130],
        dir: [0, 1],
        white: { tee: [0, 15], dir: [0, 1], par: 3 },
      })),
    },
    floor: () => 0,
    trees: { list: [] },
    crowd: people && { puttAt: () => new Vector3(0, 0, 130) },
    hour: 10,
    weather: 'coastal',
    time: 0,
  }
}

function select(fps, cuts = [], people = true) {
  const W = course(people)
  return planFilm(W, views(W), tour, cuts, fps, new URLSearchParams())
}

function sequence(fps = 30) {
  return timing(select(fps), fps)
}

test('nine flyovers, one uninterrupted putt and a complete day of light', () => {
  const edit = sequence()
  const { seconds } = validateEdit(edit)
  assert(seconds >= 155 && seconds < 240)
  assert.equal(edit[0].key, 'descent')
  assert(!edit.some((s) => s.key === 'earth'))
  assert.deepEqual(
    edit.filter((s) => s.card).map((s) => s.card),
    black.map((metres, i) => ({ metres, number: i + 1, par: pars[i] })),
  )
  const numbers = []
  let hour = 0
  for (const shot of edit) {
    const take = tour[shot.key]
    if (take.fly) {
      const [n, a, b] = take.fly
      numbers.push(n)
      assert(0 <= a && a < 0.15 && b >= 0.95 && b <= 1)
    }
    assert(take.hour >= hour)
    hour = take.hour
  }
  assert.deepEqual(numbers, [1, 2, 3, 4, 5, 6, 7, 8, 9])
  const find = (key) => edit.find((s) => s.key === key)
  const cup = find('cup'),
    roll = find('roll')
  assert.equal(cup.start + cup.frames, roll.start)
  assert.equal(cup.clock + cup.frames / cup.rate, roll.clock)
  for (const s of [find('drive'), find('chip'), cup]) {
    assert.equal(s.impact + (s.key === 'chip' ? pitchTime(s.clock) : s.clock), IMPACT)
    assert(s.impact > 0 && s.impact < s.frames / s.rate)
  }
  assert.equal(find('ripple').splash, 1.4)
  assert.equal(find('eighth').clock + tour.eighth.seconds, find('chip').clock)
  assert.ok(Math.abs(find('chip').impact - 1.84) < 0.0001)
  assert.equal(roll.clock + roll.drop, IMPACT + puttDuration)
  assert(roll.drop > 0 && roll.drop < roll.frames / roll.rate)
})

test('overlapping cameras move through the dissolve and the putt never skips a frame', () => {
  for (const fps of [6, 24, 30, 60]) {
    const takes = select(fps)
    const shot = (key) => takes.find((s) => s.key === key)
    const cloud = shot('descent')
    assert(cloud.frame(0).eye.y > 413 && cloud.frame(1).eye.y < 162 && cloud.scud[3] > 0)
    assert.equal(takes[0].blendIn, 0)
    assert.equal(takes.at(-1).blendOut, 0)
    for (const [i, s] of takes.entries()) {
      assert.equal(s.blendIn, takes[i - 1]?.blendOut ?? 0)
      assert(s.blendIn < s.frames)
      assert.equal(s.seconds, (s.frames + s.blendOut) / fps)
      if (!s.blendOut) continue
      const a = s.frame(s.frames / (s.frames + s.blendOut), s.frames / fps)
      const b = s.frame(1, s.seconds)
      assert(a.eye.distanceTo(b.eye) > 0.01, s.key)
    }
    for (const [a, b] of [
      ['cup', 'roll'],
      ['roll', 'salute'],
      ['drive', 'first'],
      ['eighth', 'chip'],
    ]) {
      assert.equal(shot(a).clock + shot(a).frames / fps, shot(b).clock)
      assert.equal(shot(a).blendOut, 0)
    }
  }
})

test('one continuous flypast tracks the drive from impact to rest at different edit rates', () => {
  const cam = new PerspectiveCamera(42, 16 / 9, 0.02, 2000)
  for (const fps of [24, 30, 60]) {
    const [descent, drive, chase] = select(fps)
    const frame = (take, dt) => take.frame(dt / take.seconds, dt)
    const eps = 1 / 240
    for (const [a, b] of [
      [descent, drive],
      [drive, chase],
    ]) {
      assert.equal(b.continuous, true)
      const end = frame(a, a.seconds),
        start = frame(b, 0)
      const from = frame(a, a.seconds - eps),
        to = frame(b, eps)
      assert(end.eye.distanceTo(start.eye) < 1e-6)
      assert(Math.abs(end.fov - start.fov) < 1e-6)
      const u = end.eye.clone().sub(from.eye),
        v = to.eye.clone().sub(start.eye)
      assert(u.distanceTo(v) / eps < 0.12)
      const aim = ({ eye, aim }) => aim.clone().sub(eye)
      assert(aim(end).angleTo(aim(start)) < 1e-6)
    }
    const hit = IMPACT - drive.clock
    const z = (t) => frame(drive, hit + t).eye.z
    assert((z(eps) - z(-eps)) / (2 * eps) > 4, 'camera stopped at impact')
    assert(z(0) < 1.2 && z(0.92) > 1.2, 'camera never crossed the tee')
    assert.equal(strokeClock(drive.simTime + hit, 'drive', 0, descent.action), IMPACT)
    const release = (t) => ballAge(IMPACT + t, 'drive', descent.action)
    assert(Math.abs(release(0.001) - 0.001) < 1e-6)
    assert(release(0.04) > 0.037)
    assert(release(1) < 0.5)
    const hole = { par: 3, long: 130 }
    const floor = () => 0
    let previous = -Infinity
    let contacts = 0
    for (const s of [descent, drive, chase]) {
      for (let i = 0; i < s.frames; i++) {
        const dt = i / fps
        const actor = strokeClock(s.simTime + dt, 'drive', 0, descent.action)
        const age = ballAge(actor, 'drive', descent.action)
        const fromStrike = s.simTime + dt - drive.simTime - hit
        if (Math.abs(fromStrike) < 1.5) assert(Math.abs(actor - IMPACT - fromStrike) < 1e-10)
        if (fromStrike > 0.4) assert(age < fromStrike)
        if (previous < 0 && age >= 0) contacts++
        assert(age > previous)
        previous = age
        if (age < 0) continue
        const b = trajectory(age, hole, 0, false, 0, 1.2, 0, 1, floor)
        const p = new Vector3(b.x, b.y, b.z)
        const { eye, aim, fov, focus, ball } = frame(s, dt)
        assert(p.distanceTo(ball) < 1e-5)
        cam.position.copy(eye)
        cam.fov = fov
        cam.updateProjectionMatrix()
        cam.lookAt(aim)
        cam.updateMatrixWorld()
        assert(Math.abs(focus - p.distanceTo(eye)) < 1e-5)
        p.project(cam)
        assert(p.z < 1 && p.z > -1 && Math.abs(p.x) < 0.35 && Math.abs(p.y) < 0.85)
      }
    }
    assert.equal(contacts, 1)
    assert.equal(chase.turf.length, 2)
    const { duration, interval } = ballFlight(0, 130 * 0.96)
    for (const [i, dt] of chase.turf.entries()) {
      const actor = strokeClock(chase.simTime + dt, 'drive', 0, descent.action)
      const age = ballAge(actor, 'drive', descent.action)
      assert(Math.abs(age - duration - i * interval) < 1e-5)
    }
  }
})

test('the encoded strike checks both channels and catches a slip of one frame', () => {
  const pcm = Buffer.alloc(9600 * 4)
  const peak = (offset, channel, level) => pcm.writeInt16LE(level, (4800 + offset) * 4 + channel * 2)
  assert.throws(() => strikeOffset(pcm, 30), /Silent/)
  assert.throws(() => strikeOffset(pcm.subarray(4), 30), /Incomplete/)
  peak(-2400, 0, 9200) // swish
  peak(27, 1, -20600)
  assert.equal(strikeOffset(pcm, 30), 27 / 48000)
  peak(-1600, 0, 22000)
  assert.throws(() => strikeOffset(pcm, 30), /misses contact/)
  peak(1600, 1, -30000)
  assert.throws(() => strikeOffset(pcm, 30), /misses contact/)
})

test('the encoded drive check distinguishes a ball from an empty or uniformly bright crop', () => {
  const target = { cx: 14.2, cy: 15.9, r: 5.3 }
  const patch = new Uint8Array(32 * 32).fill(80)
  const measure = () => contrast(patch, 32, target)
  assert.equal(measure(), 0)
  for (let i = 0; i < patch.length; i++) {
    const dx = (i % 32) + 0.5 - target.cx
    const dy = Math.floor(i / 32) + 0.5 - target.cy
    if (Math.hypot(dx, dy) < target.r) patch[i] = 231
  }
  assert.equal(measure(), 151)
  patch.fill(231)
  assert.equal(measure(), 0)
})

test('the pitch check resolves a shaded ball against bright sky and equal-luminance turf', () => {
  const target = { cx: 16, cy: 16, r: 5 }
  const patch = new Uint8Array(32 * 32 * 3)
  const measure = (ball, background) => {
    for (let i = 0; i < 32 * 32; i++) {
      const dx = (i % 32) + 0.5 - target.cx
      const dy = Math.floor(i / 32) + 0.5 - target.cy
      patch.set(Math.hypot(dx, dy) < target.r ? ball : background, 3 * i)
    }
    return contrast(patch, 32, target)
  }
  const turf = [92, 142, 64]
  assert.equal(measure(turf, turf), 0)
  // BT.709 luminance is 126 for both the grey ball and the grass.
  assert.equal(measure([126, 126, 126], turf), 62)
  assert.equal(measure([108, 119, 132], [193, 211, 233]), 101)
})

test('the shutter resolves the strikes, the approach to the green and the fall into the cup', () => {
  const render = (key, i, settings) =>
    exposure({ rate: 30, samples: 6, key, impact: 1.5, continuous: true, ...settings }, i)
  assert.equal(render('drive', 0).steps, 12)
  assert.equal(render('drive', 45).steps, 24)
  assert(render('drive', 46).shutter < 0.1)
  const strike = sequence().find((s) => s.key === 'drive')
  const sample = strike.impact * strike.rate
  const { steps, shutter } = exposure(strike, Math.floor(sample))
  assert(sample % 1 < (shutter * (steps - 1)) / steps, 'contact outside the filmed exposure')
  assert.equal(render('first', 0).steps, 18)
  assert.equal(render('first', 60).steps, 6)
  assert.equal(render('first', 0, { continuous: false }).steps, 6)
  const pitch = (i) => render('chip', i, { turf: [3.5, 3.82] })
  assert.equal(pitch(45).steps, 18)
  assert(pitch(46).shutter < 0.13)
  assert(pitch(75).shutter > 0.48)
  assert(pitch(105).shutter < 0.2)
  assert.deepEqual(render('roll', 15, { impact: undefined, drop: 0.5 }), { steps: 24, shutter: 0.207 })
  assert.equal(render('drive', 45, { samples: 1 }).steps, 1)
  assert.equal(render('house', 101).steps, 12)
  assert.equal(render('last', 0).steps, 12)
  assert.equal(render('last', 80).steps, 6)
})

test('the eighth follows the pitch without clipping the arc or snapping at the bounces', () => {
  const W = course()
  W.plan = plan(indexSurvey(JSON.parse(readFileSync('public/worlds/teven/geo.json'))))
  W.crowd.pitchDistance = (hole) => (hole === 8 ? 24 : null)
  const camera = new PerspectiveCamera(42, 16 / 9, 0.02, 2000)
  for (const fps of [12, 24, 30, 60]) {
    const [air, chip] = planFilm(W, views(W), tour, ['eighth', 'chip', 'return'], fps, new URLSearchParams())
    const time = IMPACT - pitchTime(chip.clock)
    assert.equal(chip.continuous, true)
    assert.equal(chip.turf.length, 2)
    // During the approach the director extrapolates the incoming lens
    // back before the start of the tracking spline.
    for (let i = 0; i <= air.frames; i++) {
      const { eye, aim } = air.frame(i / air.frames, i / fps)
      assert(Number.isFinite(eye.distanceTo(aim)))
    }
    const a = air.frame(1, air.seconds)
    const b = chip.frame(0, 0)
    assert(a.eye.distanceTo(b.eye) < 1e-6)
    assert(a.aim.clone().sub(a.eye).angleTo(b.aim.clone().sub(b.eye)) < 1e-6)
    const hole = W.plan.holes[7]
    const [dx, dz] = hole.dir
    const [x, z] = hole.pin
    let previous
    for (let i = 0; i < chip.frames; i++) {
      const dt = i / fps
      const { eye, aim, fov, focus, ball } = chip.frame(dt / chip.seconds, dt)
      const direction = aim.clone().sub(eye)
      if (previous) assert(direction.angleTo(previous) * fps < 0.56)
      previous = direction
      if (dt < time) continue
      const target = trajectory(dt - time, hole, 24, false, x - 24 * dx, z - 24 * dz, dx, dz, W.floor)
      const p = new Vector3(target.x, target.y, target.z)
      assert(p.distanceTo(ball) < 1e-6)
      if (dt >= time + 1.2 && dt < chip.turf[1]) assert(Math.abs(p.distanceTo(eye) - focus) < 1e-6)
      camera.position.copy(eye)
      camera.fov = fov
      camera.updateProjectionMatrix()
      camera.lookAt(aim)
      camera.updateMatrixWorld()
      p.applyMatrix4(camera.matrixWorldInverse)
      const diameter = (1440 * radius * camera.projectionMatrix.elements[5]) / -p.z
      assert(diameter > 9, 'pitch diameter ' + diameter)
      p.applyMatrix4(camera.projectionMatrix)
      assert(Math.abs(p.x) < 0.35 && Math.abs(p.y) < 0.82 && Math.abs(p.z) < 1)
    }
  }
})

test('a cast-free film keeps all nine chapters and a legacy chip keeps its own contact clock', () => {
  const edit = timing(select(30, [], false), 30)
  assert.equal(edit.filter((s) => s.card).length, 9)
  assert.equal(edit.filter((s) => s.chapter).length, 11)
  assert(!edit.some((s) => tour[s.key].actors))
  const [chip] = timing(select(30, ['chip'], 'legacy'), 30)
  assert.equal(chipTime(chip.clock) + chip.impact, IMPACT)
  const [solo] = select(30, ['seventh'])
  assert.equal(solo.blendIn + solo.blendOut, 0)
})

test('seeking the live first shot moves the golfer and ball with the camera, independently of world time', () => {
  const W = course()
  const { places, tees } = views(W)
  const replay = places.find((s) => s.key === 'tee').replay
  assert.equal(tees.black.stops[0].replay, replay)
  assert.equal(tees.white.stops[0].replay, undefined)
  assert.equal(views(course(false)).stops[0].replay, undefined)
  assert.equal(views(course('legacy')).stops[0].replay, undefined)
  const strike = IMPACT - replay.action.clock
  assert(strike > 0 && strike < 2)
  const cam = new PerspectiveCamera(42, 16 / 9, 0.02, 2000)
  const hole = { ...W.plan.holes[0], long: 130 }
  for (const t of [strike, 12.3, 4.5, strike + 0.07, 8, 8, 2, replay.duration]) {
    const action = { ...replay.action, clock: replay.action.clock + t }
    const actor = strokeClock(390, 'drive', 0, action)
    const age = ballAge(actor, 'drive', action)
    assert.equal(actor, replay.action.clock + t)
    assert.equal(strokeClock(27, 'drive', 4.17, action), actor)
    assert.equal(ballAge(4.17, 'full', action), 4.17 - IMPACT)
    assert.equal(strokeClock(27, 'full', 4.17, action), 4.17)
    if (t === strike) assert.equal(age, 0)
    const b = trajectory(age, hole, 0, false, 0, 1.2, 0, 1, W.floor)
    const p = new Vector3(b.x, b.y, b.z)
    const { eye, aim, fov, focus } = replay.frame(t / replay.duration)
    cam.position.copy(eye)
    cam.fov = fov
    cam.updateProjectionMatrix()
    cam.lookAt(aim)
    cam.updateMatrixWorld()
    assert(Math.abs(focus - p.distanceTo(eye)) < 1e-5)
    p.project(cam)
    assert(p.z > -1 && p.z < 1 && Math.abs(p.x) < 0.35 && Math.abs(p.y) < 0.85)
  }
})

test('a lost browser closes the image pipe without waiting for another frame', () => {
  const calls = []
  const encoder = {
    exitCode: null,
    signalCode: null,
    stdin: { destroy: () => calls.push('closed') },
    kill(signal) {
      this.signalCode = signal
      calls.push(signal)
    },
  }
  abandonEncode(encoder)
  abandonEncode(encoder)
  abandonEncode({ ...encoder, exitCode: 0, signalCode: null })
  abandonEncode(undefined)
  assert.deepEqual(calls, ['closed', 'SIGKILL'])
})

test('resuming an export never cuts through a joined camera or drops an outgoing dissolve', () => {
  const edit = sequence(30)
  const group = reels(edit)
  assert.deepEqual(
    group.slice(0, 2).map((g) => g.shots.map((s) => s.key)),
    [['descent', 'drive', 'first'], ['creek']],
  )
  const total = group.reduce((offset, r) => {
    assert.equal(r.shots[0].start, 0)
    assert.equal(validateEdit(r.shots).frames, r.frames)
    for (const [j, shot] of r.shots.entries()) {
      assert.equal(shot.start + offset, edit[r.index + j].start)
      if (j) assert.equal(shot.continuous, true)
    }
    const next = edit[r.index + r.shots.length]
    assert.equal(r.shots.at(-1).blendOut, next?.blendIn ?? 0)
    return offset + r.frames
  }, 0)
  assert.equal(total, validateEdit(edit).frames)
})

test('chapter metadata follows integer frames including a fractional cut at 24 fps', () => {
  for (const fps of [10, 24, 30, 60]) {
    const shots = sequence(fps)
    const tags = metadata(shots)
    const chapters = tags.split('[CHAPTER]').slice(1)
    const marks = shots.filter((s) => s.chapter)
    assert.equal(chapters.length, 11)
    chapters.forEach((stamp, i) => {
      const c = Object.fromEntries(
        stamp
          .trim()
          .split('\n')
          .map((line) => line.split('=')),
      )
      assert.equal(c.TIMEBASE, '1/' + fps)
      assert.equal(+c.START, marks[i].start)
      assert.equal(+c.END, marks[i + 1]?.start ?? validateEdit(shots).frames)
      assert.equal(c.title, marks[i].chapter)
    })
    assert.doesNotMatch(metadata(shots, true, false), /created with Sound/)
    assert.match(tags, /OpenStreetMap/)
  }
  assert.match(metadata([{ start: 0, rate: 30, frames: 2, chapter: 'A=B\n#1' }], false), /title=A\\=B \\#1/)
})

test('every frame has a distinct time and every cut is seekable, even with reordered B-frames', () => {
  const edit = [
    { key: 'sky', frames: 4, rate: 30, start: 0, clock: 0 },
    { key: 'tee', frames: 2, rate: 30, start: 4, clock: 0 },
  ]
  const samples = [0, 3, 2, 1, 4, 5].map((i) => ({
    pts: i * 512,
    duration: 512,
    flags: i % 4 === 0 ? 'K__' : '___',
  }))
  const validate = (s) => validatePackets(edit, '1/15360', s)
  validate(samples)
  assert.throws(() => validate(samples.slice(0, 5)), /Frame count/)
  assert.throws(() => validate(samples.with(2, samples[1])), /timing/)
  assert.throws(() => validate(samples.with(3, { ...samples[3], duration: 511 })), /timing/)
  assert.throws(() => validate(samples.with(4, { ...samples[4], flags: '___' })), /Missing keyframe/)
})

test('only a hold between the ball falling and the cut is intentional', () => {
  const edit = sequence()
  const { start, frames, rate, drop } = edit.find((s) => s.key === 'roll')
  const a = start / rate + drop,
    b = (start + frames) / rate
  assert.equal(isCupHold(edit, a, b), true)
  assert.equal(isCupHold(edit, a - 1 / rate, b), false)
  assert.equal(isCupHold(edit, a + 0.12, b + 1 / rate), false)
  assert.equal(isCupHold(edit, 72.251, 73.548), false)
})

test('reject discontinuities and invalid clocks before encoding or dubbing', () => {
  assert.throws(() => validateEdit([]), /Empty/)
  for (const [field, value] of Object.entries({ rate: 24, start: 0, frames: 2.34, clock: null })) {
    const seq = sequence()
    seq[2][field] = value
    assert.throws(() => validateEdit(seq), /discontinuous/)
  }
})

test('all the film and viewer cues are playable 48 kHz stereo FLACs of the expected length', () => {
  const read = (name) => readFileSync(new URL('../sound/' + name, import.meta.url))
  const prompts = JSON.parse(read('prompts.json'))
  assert.deepEqual(Object.keys(prompts).sort(), [
    'air',
    'clearing',
    'creek',
    'evening',
    'fronds',
    'golf',
    'grove',
    'morning',
    'plop',
    'rain',
    'sward',
    'walk',
  ])
  for (const [name, { seconds }] of Object.entries(prompts)) {
    const file = read(name + '.flac')
    assert.equal(file.toString('ascii', 0, 4), 'fLaC')
    assert.equal(file[4] & 127, 0)
    // STREAMINFO begins at byte 8, with a 64-bit rate/layout/length field.
    const flags = file.readBigUInt64BE(18)
    assert.equal(Number(flags >> 44n), 48000)
    assert.equal(Number((flags >> 41n) & 7n) + 1, 2)
    assert(Math.abs(Number(flags & 0xfffffffffn) / 48000 - seconds) < 0.1, name)
  }
})
