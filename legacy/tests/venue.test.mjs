import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import * as THREE from 'three'
import { build } from 'vite'
import { outlook, skies, weatherAt, weekMinutes } from '../src/engine/conditions.js'
import { recipes, sites } from '../src/worlds.js'

// The kit paints labels, pictures and textures on 2D canvases as it builds.
// Nothing here looks at them, so any call on one can do nothing.
const blank = (w, h) => ({ data: new Uint8ClampedArray(w * h * 4) })
const known = {
  measureText: () => ({ width: 100 }),
  createImageData: blank,
  getImageData: (x, y, w, h) => blank(w, h),
}
const brush = new Proxy(known, { get: (o, k) => o[k] ?? (() => ({ addColorStop() {} })) })
const canvas = () => ({ getContext: () => brush, style: {} })
globalThis.document = { createElement: canvas, createElementNS: canvas }

const { dress, wayIn } = await import('../src/kit/venue.js')
const venues = await Promise.all(
  Object.values(sites)
    .filter((site) => site.kind === 'venue')
    .map(async (site) => {
      const text = readFileSync('public/worlds/' + site.id + '/geo.json', 'utf8')
      const { views, venue, start } = await recipes[site.id]()
      return { site, text, geo: JSON.parse(text), venue, start, views: views() }
    }),
)
const uniform = (key) => ({ value: /lip|pit$/.test(key) ? new THREE.Vector4() : 0 })
const air = new Proxy({}, { get: (o, key) => (o[key] ??= uniform(key)) })
const raise = ({ site, geo, venue }) =>
  dress(
    { ...geo, id: site.id, name: site.name, venue },
    geo.ground,
    new THREE.Scene(),
    (x) => x,
    { value: 0 },
    air,
    false,
  )

test('each venue opens every room its map lists', () => {
  assert(venues.length > 0)
  for (const { geo, venue, views } of venues) {
    const zones = geo.zones.map((z) => z.zone).sort()
    if (venue) assert.deepEqual(Object.keys(venue.rooms).sort(), zones)
    assert.deepEqual(views.places.flatMap((p) => p.room ?? []).sort(), zones)
    assert.equal(new Set(views.places.map((p) => p.key)).size, views.places.length)
    for (const { pose } of views.places)
      if (pose) assert([...pose.eye, ...pose.aim, pose.fov].every(Number.isFinite))
  }
})

test('a venue map credits its sources and carries no ids from anywhere else', () => {
  for (const { site, geo, text } of venues) {
    assert.match(geo.sources.map, /OpenStreetMap/)
    assert.match(geo.sources.licence, /opendatacommons/)
    assert(Math.abs(geo.lat - site.lat) < 1e-4 && Math.abs(geo.lng - site.lng) < 1e-4)
    assert.doesNotMatch(text, /[0-9a-f]{8}-[0-9a-f]{4}-/)
    for (const zone of geo.zones)
      assert.deepEqual(Object.keys(zone).sort(), ['floor', 'inside', 'name', 'x', 'y', 'zone'])
  }
})

test('every room is built with a clear way in', () => {
  for (const place of venues) {
    const { rooms } = raise(place)
    assert.equal(Object.keys(rooms).length, place.geo.zones.length)
    for (const [zone, { kit, r }] of Object.entries(rooms)) {
      assert(kit.solids.length > 5, zone + ' is empty')
      if (r.door != null) assert(wayIn(kit.solids, r.door, r.d), zone + ' has something in its doorway')
    }
  }
})

test('a venue with no description of its own furnishes its rooms by rule', () => {
  for (const place of venues) {
    const { rooms } = raise({ ...place, venue: undefined })
    assert.equal(Object.keys(rooms).length, place.geo.zones.length)
    for (const [zone, { kit }] of Object.entries(rooms)) assert(kit.solids.length > 5, zone + ' is empty')
  }
})

test('a landscape and a venue never load each other’s renderer', async () => {
  const modules = async (page) => {
    const result = await build({
      configFile: false,
      logLevel: 'silent',
      publicDir: false,
      build: {
        target: 'esnext',
        write: false,
        minify: false,
        rolldownOptions: { input: resolve(page), preserveEntrySignatures: 'strict' },
      },
    })
    const chunks = [result].flat().flatMap((o) => o.output)
    return chunks.flatMap((c) => Object.keys(c.modules || {})).map((id) => id.replaceAll('\\', '/'))
  }
  // These change the shaders inside three.js as soon as they're imported.
  const engine = /\/src\/engine\/shared\.js$/,
    kit = /\/src\/kit\/look\.js$/
  const [landscape, venue] = await Promise.all([modules('src/landscape.js'), modules('src/venue.js')])
  assert(landscape.some((id) => engine.test(id)))
  assert(!landscape.some((id) => kit.test(id)))
  assert(venue.some((id) => kit.test(id)))
  assert(!venue.some((id) => engine.test(id)))
})

test('a venue gets the same sky, wind and week as a landscape', () => {
  for (const key of Object.keys(skies))
    for (const t of [0, 42, 88]) {
      const sky = outlook(weatherAt(key, t))
      assert.equal(sky.name, skies[key].label)
      for (const k of ['cloud', 'rain']) assert(sky[k] >= 0 && sky[k] <= 1, key + ' ' + k)
      assert(sky.from >= 0 && sky.from < 360 && sky.wind > 0)
    }
  assert(outlook(weatherAt('rain', 0)).rain > 0.5)
  assert.equal(outlook(weatherAt('mist', 0)).fog, true)
  // Blowing towards the north-east is a south-westerly.
  assert.equal(Math.round(outlook({ ...weatherAt('clear', 0), x: 0.7, z: -0.7 }).from), 225)
  assert.equal(weekMinutes('2026-12-21', 0), 0)
  assert.equal(weekMinutes('2026-12-19', 11), 5 * 1440 + 660)
  assert.equal(weekMinutes('2026-12-20', 23.5), 7 * 1440 - 30)
})
