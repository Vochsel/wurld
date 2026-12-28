import assert from 'node:assert/strict'
import test from 'node:test'
import { CylinderGeometry, InstancedMesh, Matrix4, MeshBasicMaterial, Vector3 } from 'three'
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js'
import { flags } from '../src/engine/build.js'
import { equipment, restClub } from '../src/engine/players/clubs.js'
import { trolley } from '../src/engine/players/trolley.js'
import { tees } from '../worlds/teven/tees.js'

const close = (a, b, tolerance = 1e-6) => assert(Math.abs(a - b) < tolerance, `${a} differs from ${b}`)

test('the resting putter and wedge touch the grass across a slope after rotation and scaling', () => {
  const clubs = new Map()
  let contact
  const gear = equipment({
    paint: (g) => (g.index ? g.toNonIndexed() : g),
    merge: mergeGeometries,
    cyl: (a, b, h, x, y, z) => new CylinderGeometry(a, b, h).translate(x, y, z),
    mat: (name) => new MeshBasicMaterial({ name }),
    many: (g, m, n) => {
      const club = new InstancedMesh(g, m, n)
      clubs.set(m.name, club)
      return club
    },
    contact: {
      draw(x, y, z, w, l, q) {
        contact = { centre: new Vector3(x, y, z), up: new Vector3(0, 1, 0).applyQuaternion(q) }
      },
    },
  })
  for (const kind of ['putter', 'wedge']) {
    const club = clubs.get(kind)
    const vertices = club.geometry.attributes.position
    for (const [angle, size, dx, dz] of [
      [0, 1, 0, 0],
      [2.64, 1.036, -0.221, -0.057],
      [-0.86, 0.96, 0.04, 0.18],
    ]) {
      gear.begin()
      const end = new Vector3(-0.413, 0, 0.296)
      const lie = restClub(end, (x, z) => dx * x + dz * z, kind === 'putter')
      const dir = new Vector3(-0.1, -1, 0.12).normalize()
      const length = kind === 'putter' ? 0.91 : 0.977
      const hands = end.clone().addScaledVector(dir, -length)
      const base = new Vector3(-38, 3, 51)
      gear.draw({ hands, dir, length, lie }, base.x, base.y, base.z, angle, size, kind)
      const normal = new Vector3(-dx, 1, -dz).normalize().applyAxisAngle(new Vector3(0, 1, 0), angle)
      const matrix = new Matrix4()
      club.getMatrixAt(0, matrix)
      let gap = Infinity
      const point = new Vector3()
      for (let i = 0; i < vertices.count; i++) {
        point.fromBufferAttribute(vertices, i).applyMatrix4(matrix)
        gap = Math.min(gap, point.sub(base).dot(normal))
      }
      close(gap / size, 0.001, 0.00005)
      close(contact.up.dot(normal), 1)
      close(contact.centre.sub(base).dot(normal) / size, 0.006, 0.0002)
    }
  }
})

test('trolley detail changes preserve the handhold, rolling radius and all three support points', () => {
  const carts = trolley((g, m, n) => new InstancedMesh(g, m, n))
  assert.deepEqual(
    carts.offsets.map((v) => v.toArray()),
    [
      [-0.32, 0.15, -0.02],
      [0.32, 0.15, -0.02],
      [0, 0.12, 0.62],
    ],
  )
  for (const range of [2, 120]) {
    const { buggy, wheels } = carts.level(range, false)
    const rim = wheels.geometry.attributes.position
    let radius = 0
    for (let i = 0; i < rim.count; i++) radius = Math.max(radius, Math.hypot(rim.getY(i), rim.getZ(i)))
    close(radius, 1)
    const grip = buggy.geometry.attributes.position
    for (const end of [-0.157, 0.157]) {
      let ring = 0
      for (let i = 0; i < grip.count; i++) {
        if (
          Math.abs(grip.getX(i) - end) < 1e-6 &&
          Math.abs(Math.hypot(grip.getY(i) - 0.98, grip.getZ(i) + 0.72) - 0.019) < 1e-6
        )
          ring++
      }
      assert(ring >= 8)
    }
    const parked = carts.level(range, true).buggy.geometry
    parked.computeBoundingBox()
    close(parked.boundingBox.min.y, 0)
    const p = parked.attributes.position
    for (const { x, z } of carts.offsets) {
      let gap = Infinity
      for (let i = 0; i < p.count; i++) {
        if (Math.abs(p.getX(i) - x) < 0.037 && Math.abs(p.getZ(i) - z) < 1e-6) gap = Math.min(gap, p.getY(i))
      }
      close(gap, 0)
    }
  }
  const near = carts.level(2, false),
    far = carts.level(120, false)
  const triangles = ({ buggy, wheels }) => (buggy.geometry.index.count + 3 * wheels.geometry.index.count) / 3
  assert(triangles(far) < triangles(near) / 4)
  carts.begin()
  near.buggy.count = 1
  near.wheels.count = 3
  carts.end()
  assert(near.buggy.visible && near.wheels.visible && !far.buggy.visible)
  carts.begin()
  carts.end()
  assert(!near.buggy.visible && !near.wheels.visible)
})

test('black and white markers aim at the same pin, with the plate fixed at the mapped tee', () => {
  const height = (x, z) => 0.12 * x - 0.021 * z
  const hole = { tee: [0, 0], dir: [1, 0], pin: [120, 0] }
  const positions = (h, tee = () => -4) => {
    const bases = new Map()
    const put = (surface, g, c, matrix) => {
      if (!bases.has(matrix)) bases.set(matrix, c)
    }
    tees({ put }, { height, dist: { tee } }, [h])
    assert.equal(bases.size, h.white ? 5 : 3)
    return [...bases]
      .map(([m, colour]) => {
        const centre = new Vector3().setFromMatrixPosition(m)
        close(centre.y, height(centre.x, centre.z))
        close(new Vector3().setFromMatrixColumn(m, 1).dot(new Vector3(-0.12, 1, 0.021).normalize()), 1)
        return { ...centre, colour }
      })
      .sort((a, b) => a.z - b.z)
  }
  const [a, b, plate] = positions({ ...hole, n: 1 })
  close(a.x, 1.2)
  close(b.x, 1.2)
  close(b.z - a.z, 4.6)
  const length = Math.hypot(97, 8),
    dir = [97 / length, -8 / length]
  for (const [n, span] of [
    [9, 1.53],
    [3, 2.05],
  ]) {
    const [left, right, fixed, u, v] = positions({ ...hole, n, white: { tee: [23, 8], dir, span } })
    assert.deepEqual(fixed, plate)
    assert(left.colour < u.colour && right.colour < v.colour)
    close(left.x, a.x)
    close(left.z, a.z)
    close(right.x, b.x)
    close(right.z, b.z)
    close((u.x + v.x) * 0.5, 23)
    close((u.z + v.z) * 0.5, 8)
    close(Math.hypot(u.x - v.x, u.z - v.z), 2 * span)
    close((u.x - v.x) * 97 - (u.z - v.z) * 8, 0)
  }
  const narrow = (x, z) => Math.abs(z + 0.46) - 1.81
  const [left, right, fixed] = positions({ ...hole, n: 2 }, narrow)
  assert(left.z < -1.9 && right.z > 1)
  assert(narrow(left.x, left.z) < -0.26 && narrow(right.x, right.z) < -0.26)
  assert.deepEqual(fixed, plate)
})

test('the flag, pole and cup share a pin, including the cloth shadow at each detail level', () => {
  const opened = []
  const ground = { height: () => 7, open: (...args) => opened.push(args) }
  const group = flags([[21, 7, 9]], undefined, ground)
  assert.deepEqual(opened, [[21, 9, 0.054]])
  const cloth = group.children.find((o) => o.isLOD)
  for (const obj of group.children) {
    close(obj.position.x, 21)
    close(obj.position.z, 9)
    if (obj !== cloth) close(obj.position.y, 7)
  }
  assert(cloth.position.y > 8.5 && cloth.position.y < 9.2)
  for (const { object } of cloth.levels) {
    assert(object.castShadow && object.receiveShadow)
    assert(object.customDepthMaterial?.isMeshDepthMaterial)
    assert.equal(object.customDepthMaterial, cloth.levels[0].object.customDepthMaterial)
  }
})
