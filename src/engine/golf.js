// Golfers: groups that play a hole, putt out, and walk between shots with their bags. The bodies are the kit's; the swing is worked out here.
import * as THREE from 'three'
import { people, shades, gather, outfit, ACT } from '../kit/life/people.js'
import { footstepPhase } from '../kit/life/stride.js'
import { adopt, join, dice, soft, lerp, clamp } from './shared.js'

import { handling } from '../kit/film/handling.js'
import { cartPosition, fairwayWalk, watching, wheelBase, walkingCart } from './players/company.js'
import { equipment, balls } from './players/clubs.js'
import { trolley } from './players/trolley.js'
import { drives, putts, chipTime, pitchTime, strokeClock, hasChip } from './players/mocap.js'
import { golfFabric } from './players/wardrobe.js'
import { celebrate } from './players/round.js'
import { coordinate } from './players/outfits.js'
import { golfCaps } from './caps.js'
import {
  trajectory,
  radius,
  teeHeight,
  teedCentre,
  strokePose,
  IMPACT,
  puttDuration,
  puttLength,
} from './swing.js'

// Flat shoes, polos, shorts and warm-up jackets. Other visitors can use the
// full wardrobe on the terrace. Each group has its own deterministic cast.
const players = Array.from({ length: 6 }, (_, i) => 'Fairway_0' + (i + 1))
const legacy = [
  'Male_Adult_01',
  'Female_Adult_12',
  'Male_Adult_10',
  'Sports_Female_02',
  'Male_Adult_14',
  'Male_Adult_06',
  'Male_Adult_08_Linen',
  'Sports_Male_04',
  'Female_Adult_01',
  'Male_Adult_02',
]
const shirts = ['#d5dbe4', '#226c68', '#274360', '#e7e5db', '#965245', '#7a8992']
const facing = (dx, dz) => Math.atan2(dx, dz)

export function golfers(W, groups, { seed = 5 } = {}) {
  const { scene, ground, cam } = W,
    r = dice(seed),
    at = adopt(scene),
    keep = (x) => x
  gather(r, true)
  const contact = shades(at, keep, 232),
    caps = golfCaps(scene, 90)
  const up = new THREE.Vector3(0, 1, 0)
  const normal = new THREE.Vector3()
  const slope = new THREE.Quaternion()
  const footprint = new THREE.Quaternion()
  function footfall(x, y, z, width, length, yaw, dark) {
    // A horizontal contact patch disappears into the uphill side of a
    // green and hangs in the air downhill. Match the plane under the sole.
    const h = ground.height
    normal.set(h(x - 0.09, z) - h(x + 0.09, z), 0.18, h(x, z - 0.09) - h(x, z + 0.09)).normalize()
    slope.setFromUnitVectors(up, normal)
    footprint.setFromAxisAngle(up, yaw).premultiply(slope)
    contact.draw(x, y, z, width, length, footprint, dark)
    // The shadow fades as the shoe lifts. Only the planted sole presses
    // the turf. Use its footprint, which is smaller than the penumbra.
    if (dark > 0.164) ground.press?.(x, z, width * 0.54, length * 0.713, yaw, clamp((dark - 0.164) * 3.28))
  }
  const crew = people(at, keep, {
      max: 90,
      contact: footfall,
      film: {
        shadows: true,
        msaa: 0,
        fabric: golfFabric,
        handling,
        onPose: caps.wear,
        detail: (p) => p.detail,
      },
    }),
    sphere = new THREE.Sphere(),
    fr = new THREE.Frustum(),
    M = new THREE.Matrix4(),
    v = new THREE.Vector3()
  const see = (x, y, z, k) => {
    sphere.center.set(x, y, z)
    sphere.radius = k + (W.settings.film ? 43 : 12)
    return fr.intersectsSphere(sphere)
      ? Math.max(0.1, cam.position.distanceTo(sphere.center) * (cam.fov / 42))
      : 0
  }
  // clubs, bags and balls
  const mat = (k, o) =>
      join(
        new THREE.MeshStandardMaterial({ vertexColors: true, defines: { STANDARD: '', MOVING: '' }, ...o }),
        {},
        k,
      ),
    paint = (g, c) => {
      const q = new THREE.Color(c),
        n = g.attributes.position.count,
        a = new Float32Array(n * 3)
      for (let i = 0; i < n; i++) q.toArray(a, i * 3)
      g.setAttribute('color', new THREE.BufferAttribute(a, 3))
      return g.index ? g.toNonIndexed() : g
    }
  const merge = (l) => {
    const o = new THREE.BufferGeometry()
    for (const k of ['position', 'normal', 'color']) {
      const a = l.map((g) => g.attributes[k].array),
        t = new Float32Array(a.reduce((s, x) => s + x.length, 0))
      let i = 0
      for (const x of a) {
        t.set(x, i)
        i += x.length
      }
      o.setAttribute(k, new THREE.BufferAttribute(t, 3))
    }
    return o
  }
  const many = (g, m, n) => {
    const x = new THREE.InstancedMesh(g, m, n)
    x.frustumCulled = false
    x.castShadow = x.receiveShadow = true
    x.count = 0
    scene.add(x)
    return x
  }
  const cyl = (a, b, h, x, y, z, n = 10) => new THREE.CylinderGeometry(a, b, h, n).translate(x, y, z)
  const gear = equipment({ paint, merge, cyl, many, mat, contact })
  const trolleys = trolley(many)
  const { offsets } = trolleys
  const axis = new THREE.Vector3(1, 0, 0),
    spin = new THREE.Quaternion(),
    axle = new THREE.Vector3()
  // Painted hardwood tee with a narrow depth mark and a flared seat.
  const tee = many(
    merge([
      paint(cyl(0.00335, 0.0029, teeHeight + 0.008, 0, teeHeight / 2 - 0.008, 0, 12), '#fff9ea'),
      paint(cyl(0.00344, 0.00344, 0.003, 0, 0.013, 0, 12), '#b3472f'),
      paint(cyl(0.0079, 0.0033, 0.009, 0, teeHeight - 0.0033, 0, 16), '#fff8e2'),
    ]),
    mat('peg', { roughness: 0.72 }),
    12,
  )
  const ball = many(new THREE.SphereGeometry(radius, 48, 36), balls(), 40),
    clearance = new THREE.InstancedBufferAttribute(new Float32Array(ball.instanceMatrix.count), 1),
    Q = new THREE.Quaternion(),
    S = new THREE.Vector3(1, 1, 1),
    P = new THREE.Vector3(),
    tint = new THREE.Color()
  ball.geometry.setAttribute('clearance', clearance)
  const set = (m, x, y, z, q, s = 1) => {
    if (m.count < m.instanceMatrix.count)
      m.setMatrixAt(m.count++, M.compose(P.set(x, y, z), q, S.setScalar(s)))
  }
  const BAG = ['#e9e6de', '#23314d', '#7c1f23', '#1d1f22', '#36573b', '#c9b48c']
  const all = []
  const cast = W.settings.legacy ? legacy : players
  const occupied = new Set(groups.filter((g) => g.do === 'putt').map((g) => g.hole))
  let index = 0
  for (const g of groups) {
    const h = W.plan.holes.find((q) => q.n === g.hole)
    const first = all.length,
      n = g.n || 3
    let dir = h?.dir || [1, 0]
    if (g.do === 'swing' && h?.markers) {
      const [x, z] = h.pin.map((p, i) => p - h.markers[i])
      const d = Math.hypot(x, z)
      dir = [x / d, z / d]
    }
    const side = [-dir[1], dir[0]]
    for (let i = 0; i < n; i++) {
      const look = outfit(r, null, null)
      if (h) {
        look.id = cast[index++ % cast.length]
        if (g.do === 'chip' && !W.settings.legacy) look.id = players[1]
        look.wide = 1
        if (!W.settings.legacy || index % 3 !== 1)
          look.staff = new THREE.Color(shirts[(index + g.hole + 4) % shirts.length])
        look.legs = 0.84 + 0.36 * r()
        look.turn *= 0.32
        if (!W.settings.legacy) coordinate(look, g, i)
        if (g.leader && !i && !W.settings.legacy) {
          look.id = players[g.leader.id - 1]
          look.staff.set(g.leader.top)
          look.legs = g.leader.trousers
          look.cap = g.leader.cap
        }
      }
      if (g.do === 'stand' && !W.settings.legacy) {
        look.kit = -1
        look.id = players[[1, 3, 4, 5, 0][i % 5]]
        look.staff = new THREE.Color(['#c4cdcf', '#455354', '#a7b6be', '#284438', '#1d3943'][i % 5])
        look.wide = 1
        look.legs = i % 2 ? 0.85 : 1.08
      }
      const playing = g.do === 'swing' && h?.markers && h.white ? { ...h, ...h.white } : h
      const p = {
        ...g,
        h: playing,
        // The tee group rehearses while another group putts out on
        // a reachable green. Keep their swing and leave the tee clear.
        practice: g.do === 'swing' && playing.par === 3 && occupied.has(g.hole),
        dir,
        side,
        i,
        n,
        look,
        step: r() * 6,
        off: r() * 10,
        bag: Math.floor(r() * BAG.length),
        across: (i - (n - 1) / 2) * 2.4 + r() - 0.5,
      }
      p.start = i ? all[first].off : p.off
      if (p.do === 'walk') {
        p.path = fairwayWalk(p)
        // Keep the draw order deterministic, but don't put matching
        // bags and head covers right next to each other in a foursome.
        if (i < BAG.length) {
          const taken = new Set(all.slice(first).map((other) => other.bag))
          while (taken.has(p.bag)) p.bag = (p.bag + 1) % BAG.length
        }
      }
      all.push(p)
    }
  }

  const y = ground.height
  const walkers = all.filter((p) => p.path)
  crew.pitchDistance = (hole) => all.find((p) => p.do === 'chip' && p.hole === hole)?.distance
  // Keep the same skin, glasses, bag and wheels from the first exposure
  // to the last, including the moving group. Allow for the size of the
  // whole group at each tee or pin and a nearby parked cart.
  crew.prepareFilm = (poses) => {
    for (const p of all) {
      let nearest = Infinity
      for (const { eye, fov, time } of poses) {
        const ref = p.path?.(time)
        let x, z
        if (ref) ({ x, z } = ref)
        else if (p.spots) [x, , z] = p.spots[p.i]
        else if (p.do === 'swing') [x, z] = p.h.tee
        else {
          const [px, pz] = p.h.pin
          x = px - p.dir[0] * (p.distance || 0)
          z = pz - p.dir[1] * (p.distance || 0)
        }
        const d = eye.distanceTo(v.set(x, y(x, z) + 0.9, z))
        nearest = Math.min(
          nearest,
          (Math.max(0, d - (ref ? 1.4 : 7)) * Math.tan((fov * Math.PI) / 360)) / 0.384,
        )
      }
      p.detail = nearest < 29 ? 0 : nearest < 103 ? 1 : 2
      p.cartRange = Math.max(1, nearest - (p.do === 'putt' ? 16 : 0))
    }
    crew.prepare(all)
  }
  // Follow the same paths as the rig without advancing its animation.
  // A camera can sample the group at an arbitrary simulation time.
  crew.walkAt = (time, hole) =>
    walkers
      .filter((p) => hole == null || p.hole === hole)
      .map((p) => {
        const path = p.path(time)
        const { bx, bz } = cartPosition(p, path, y)
        // The recorder plans the mix before loading the skin textures.
        const id = p.look.id
        const female = id === players[1] || id === players[4] || id.includes('Female')
        const phase = footstepPhase(path.step, female)
        return { x: path.x, z: path.z, a: path.a, bx, bz, phase }
      })
  function puttingLine(p, time) {
    const angle = p.bearing ?? p.h.n
    const dx = -Math.cos(angle),
      dz = -Math.sin(angle)
    const t = (time + (p.h.n === 9 ? 0 : p.start)) % 11
    return { x: p.h.pin[0] - dx * puttLength, z: p.h.pin[1] - dz * puttLength, dx, dz, t }
  }
  // The close lens follows the actual ball even if the pin or bearing
  // changes. Stop focusing below the surface once it reaches the cup.
  crew.puttAt = (hole, time) => {
    const p = all.find((q) => q.do === 'putt' && q.h.n === hole && !q.i)
    if (!p) return null
    const { x, z, dx, dz, t } = puttingLine(p, time)
    const spot = trajectory(t - IMPACT, p.h, 0, true, x, z, dx, dz, y)
    return new THREE.Vector3(spot.x, Math.max(spot.y, y(spot.x, spot.z) + radius), spot.z)
  }
  function person(p, x, z, a, pose) {
    const base = y(x, z),
      c = Math.cos(a),
      s = Math.sin(a)
    // ground takes local offsets in metres, not global coordinates
    pose.ground = (u, v) => y(x + c * u + s * v, z - s * u + c * v) - base
    crew.draw(p, x, base, z, a, pose)
  }
  function cart(p, x, z, a, distance = 0, support = wheelBase(x, z, a, y, Q)) {
    const { base, rotation } = support
    Q.copy(rotation)
    const range = see(x, base + 0.56, z, 1.33)
    if (!range || (!W.settings.film && range > 264)) return
    const { buggy, wheels } = trolleys.level(p.cartRange ?? range, p.do === 'swing' && !p.i)
    buggy.setColorAt(buggy.count, tint.set(wheels ? BAG[p.bag] : 0x233552))
    set(buggy, x, base, z, Q)
    const shade = soft(29, 18, range)
    if (shade) contact.draw(x, base + 0.009, z, 0.765, 0.842, a, 0.149 * shade)
    for (const o of offsets) {
      axle.copy(o).applyQuaternion(Q)
      spin.setFromAxisAngle(axis, distance / o.y).premultiply(Q)
      if (wheels) set(wheels, x + axle.x, base + axle.y, z + axle.z, spin, o.y)
      if (shade)
        contact.draw(x + axle.x, y(x + axle.x, z + axle.z) + 0.009, z + axle.z, 0.147, 0.252, a, 0.56 * shade)
      if (range < 19) ground.press?.(x + axle.x, z + axle.z, 0.064, 0.118, a, 0.72)
    }
  }
  let closestBall, closestTee
  function watch(p, x, z, bx, bz, dx, dz, t, putt) {
    t = strokeClock(W.time, p.take, t, crew.action)
    const base = y(x, z),
      size = p.look.size
    const a = facing(bx - x, bz - z) + Math.sin(p.i * 5 + p.h.n * 0.71) * 0.448
    const eye = base + 1.631 * size
    const elapsed = p.practice ? 0 : Math.max(0, t - IMPACT - 0.14 - 0.07 * p.i)
    const delay = soft(0, 0.24, elapsed) * (1 - soft(putt ? 4.09 : 5.2, putt ? 5.94 : 6.53, elapsed))
    const moving = trajectory(elapsed, p.h, 0, putt, bx, bz, dx, dz, y)
    const targetX = lerp(bx, moving.x, delay) - x,
      targetZ = lerp(bz, moving.z, delay) - z
    const height = lerp(y(bx, bz) + radius, moving.y, delay)
    const difference = facing(targetX, targetZ) - a
    const azimuth = Math.atan2(Math.sin(difference), Math.cos(difference))
    const elevation = Math.atan2(eye - height, Math.hypot(targetX, targetZ))
    const c = Math.cos(a) * size,
      s = Math.sin(a) * size
    const floor = (u, v) => (y(x + c * u + s * v, z - s * u + c * v) - base) / size
    const pose = watching(p, W.time, azimuth, elevation, putt, floor)
    person(p, x, z, a, { act: ACT.use, amt: 1, use: { use: 'watch', pose } })
    if (pose.club) gear.draw(pose.club, x, base, z, a, size, putt ? 'putter' : 'wedge')
  }
  function shot(p, bx, bz, dx, dz, t, dt, putt = false) {
    t = strokeClock(W.time, p.take, t, crew.action)
    const chipping = p.do === 'chip'
    const take =
      (!W.settings.legacy && p.take) ||
      (chipping
        ? 'chip'
        : putt
          ? putts[p.h.n === 5 || p.h.n === 9 ? 1 : 0]
          : drives[p.h.n === 4 || p.h.n === 7 ? 1 : 0])
    const scale = p.look.size,
      offset = putt ? 0.64 : chipping ? 0.746 : 0.906
    const x = bx + dz * offset * scale,
      z = bz - dx * offset * scale,
      base = y(x, z)
    const by = y(bx, bz) + (putt || chipping ? radius : teedCentre)
    if (W.sound && !p.practice) {
      // Play a single real-time transient as the replay crosses impact,
      // even where the recorded body movement is in slow motion.
      const replay = crew.action?.take === p.take && crew.action?.clock != null
      const elapsed = (replay ? crew.action.clock : t) - IMPACT
      const step = replay ? crew.action.step : dt
      W.sound.stroke(putt ? 'putt' : chipping ? 'chip' : 'drive', elapsed, step, bx, by, bz)
      if (putt) {
        const [x, z] = p.h.pin
        W.sound.stroke('cup', elapsed - puttDuration, step, x, y(x, z), z)
      }
    }
    const yaw = facing(-dz, dx)
    const victory = putt && p.h.n === 9 && crew.victory && !W.settings.legacy
    const pose = victory
      ? celebrate(
          t - 3.99,
          (u, v) => (y(x + scale * (dx * u - dz * v), z + scale * (dz * u + dx * v)) - base) / scale,
        )
      : strokePose(t, putt, offset, (by - base) / scale, take)
    person(p, x, z, yaw, { act: ACT.use, amt: 1, use: { use: 'golf', pose } })
    // Only attach a moving club after the matching figure has loaded.
    if (pose.club)
      gear.draw(pose.club, x, base, z, yaw, scale, putt ? 'putter' : chipping ? 'wedge' : 'drive')
    if (p.practice) return
    if (!putt && !chipping) {
      const dt = Math.max(0, t - IMPACT)
      const bend = 0.61 * Math.sin(41 * dt) * Math.exp(-dt * 12)
      Q.setFromAxisAngle(v.set(dz, 0, -dx), bend)
      const base = y(bx, bz)
      set(tee, bx, base, bz, Q)
      const d = cam.position.distanceToSquared(v.set(bx, base, bz))
      if (d < closestTee) {
        closestTee = d
        ground.uniforms.uTeeContact.value.set(bx, base, bz, teeHeight)
        ground.uniforms.uTeeAxis.value.set(0, 1, 0).applyQuaternion(Q)
      }
    }
    const spot = trajectory(t - IMPACT, p.h, chipping ? p.distance : 0, putt, bx, bz, dx, dz, y)
    if (spot.visible) {
      Q.setFromAxisAngle(v.set(dz, 0, -dx), spot.spin ?? spot.run / radius)
      // The printed sight line starts on top, pointing along the putt.
      // Keep its rotational phase locked to the distance on the green.
      if (putt) Q.multiply(spin.setFromAxisAngle(v.set(0, 1, 0), -Math.atan2(dz, dx)))
      clearance.setX(ball.count, putt ? (spot.y - y(spot.x, spot.z)) / radius : 1)
      set(ball, spot.x, spot.y, spot.z, Q)
      const d = cam.position.distanceToSquared(v.set(spot.x, spot.y, spot.z))
      if (d < closestBall) {
        closestBall = d
        ground.uniforms.uBallContact.value.set(spot.x, spot.y, spot.z, radius)
      }
    }
  }

  W.tick.push((dt) => {
    const time = W.time
    crew.clock.value = time
    fr.setFromProjectionMatrix(M.multiplyMatrices(cam.projectionMatrix, cam.matrixWorldInverse))
    contact.begin(see)
    caps.begin()
    crew.begin(see)
    gear.begin()
    trolleys.begin()
    closestBall = 19 * 19
    closestTee = 13 * 13
    ground.uniforms.uTeeContact.value.w = 0
    ground.uniforms.uBallContact.value.w = 0
    ball.count = tee.count = 0
    for (const p of all) {
      const {
        dir: [dx, dz],
        side: [sx, sz],
        h,
        i,
      } = p
      if (p.do === 'stand') {
        const [x, y, z, angle] = p.spots[i]
        crew.draw(p, x, y, z, angle, {
          act: [ACT.talk, ACT.drink, ACT.rest, ACT.talk, ACT.phone][i % 5],
          amt: 1,
          drink: 'paper_cup',
        })
      } else if (p.do === 'swing') {
        const [tx, tz] = h.tee
        const [mx, mz] = h.markers ?? [tx + dx * 1.2, tz + dz * 1.2]
        const bx = mx + sx * (p.ballOffset ?? 0),
          bz = mz + sz * (p.ballOffset ?? 0)
        const t = (time + (h.n === 1 || h.markers ? 0 : p.start * 0.41)) % 10.5
        if (!i) shot(p, bx, bz, dx, dz, t, dt)
        else {
          const [x, z] = p.watch?.[i - 1] || [
            tx - dx * (2.2 + i * 0.64) + sx * (1.65 + i * 1.26),
            tz - dz * (2.2 + i * 0.64) + sz * (1.65 + i * 1.26),
          ]
          watch(p, x, z, bx, bz, dx, dz, t, false)
        }
        const [cx, cz, yaw] = p.carts?.[i] || [
          tx - dx * 4.65 + sx * (1.65 + i * 1.22),
          tz - dz * 4.65 + sz * (1.65 + i * 1.22),
        ]
        cart(p, cx, cz, yaw ?? facing(dx, dz) + i * 0.21)
      } else if (p.do === 'chip' && hasChip) {
        const x = h.pin[0] - dx * p.distance,
          z = h.pin[1] - dz * p.distance
        const t = p.take === 'pitch' && !W.settings.legacy ? pitchTime(time) : chipTime(time)
        shot(p, x, z, dx, dz, t, dt)
        cart(p, x - dx * 3.5 - sx * 2.3, z - dz * 3.5 - sz * 2.3, facing(dx, dz) + 0.27)
      } else if (p.do === 'putt') {
        const line = puttingLine(p, time)
        if (!i) shot(p, line.x, line.z, line.dx, line.dz, line.t, dt, true)
        else {
          const a = h.n + (i / p.n) * 4.4,
            R = 3.1 + (i % 2)
          const x = h.pin[0] + Math.cos(a) * R,
            z = h.pin[1] + Math.sin(a) * R
          watch(p, x, z, line.x, line.z, line.dx, line.dz, line.t, true)
        }
        const [bx, bz, angle] = p.carts?.[i] ?? [
          h.pin[0] - dx * 17 + sx * (8 + i * 1.3),
          h.pin[1] - dz * 17 + sz * (8 + i * 1.3),
        ]
        if (
          ground.dist.green(bx, bz) > 0.8 &&
          ground.dist.bunker(bx, bz) > 0.8 &&
          ground.dist.water(bx, bz) > 1
        )
          cart(p, bx, bz, angle ?? facing(dx, dz))
      } else if (p.do === 'walk') {
        const path = p.path(time)
        const { x, z, a, step, stride, distance } = path
        W.sound?.walk(x, y(x, z), z)
        const { bx, bz, support, pose } = walkingCart(p, path, y)
        cart(p, bx, bz, a, distance, support)
        person(p, x, z, a, { walk: 1, step, stride, act: ACT.use, amt: 1, use: { use: 'push', pose } })
      }
    }
    crew.end()
    caps.end()
    contact.end()
    gear.end()
    trolleys.end()
    clearance.needsUpdate = true
    for (const m of [ball, tee]) {
      m.instanceMatrix.needsUpdate = true
      if (m.instanceColor) m.instanceColor.needsUpdate = true
    }
  })
  return crew
}
