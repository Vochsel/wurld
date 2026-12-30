import * as THREE from 'three'
import { generateStone } from './teven-stone.mjs'
import { generateTrolleys } from './teven-trolleys.mjs'
import { unpackSurvey, reader } from '../../legacy/src/engine/geo.js'
import { gradeTerrain } from '../../legacy/src/engine/ground.js'
import { sward } from '../../legacy/src/engine/sward.js'
import { forestList, populate } from '../../legacy/src/engine/plants/forest.js'
import { HABIT, KINDS } from '../../legacy/src/engine/plants/grow.js'
import { landscape } from '../../legacy/src/engine/survey.js'
import * as recipe from '../../legacy/worlds/teven/recipe.js'

export async function compile(doc, bytes) {
  const geo = unpackSurvey(doc, bytes)
  const plan = landscape(recipe.plan(geo))
  const { surface, canopy, far, play, mid } = gradeTerrain(geo, plan)
  const ground = {
    ...surface, plan,
    horizonHeight: far.linear, canopy: canopy.linear, cover: reader(geo.parts.cover).linear,
    uniforms: { uPlay: { value: play.height }, uMid: { value: mid.height } },
    open(){},
  }
  const trees = forestList(ground)
  const settings = { people: true, quality: 'high', seed: 1 }
  // The first slice is the actual two-metre maintenance map read by
  // both the blade and soil shaders, including the heading at each hole.
  ground.maintenance = sward(plan, settings.seed).image.data
  populate(trees, geo, ground, plan, { reach: 2500, seed: settings.seed })
  for (const t of plan.trees) trees.add(t.k, t.x, t.z, t.h, t.w || 1, (t.x * .137 + t.z * .071 + 99) % 1)
  const W = { id:'teven', scene: new THREE.Scene(), floor: surface.height, settings, ground, geo, plan, trees, tick: [], air: {pano: null, uniforms: {}} }
  await recipe.dress(W, console.log)
  const layers = {
    ...generateStone(W), structures: W.structures, clubhouse: W.clubhouse, gate: W.gate,
    wires: W.wires, glazing: W.glazing, cars: W.cars, trolleys: generateTrolleys(W),
  }
  for (const t of trees.ridges) trees.list.push(t)
  const views = recipe.views(W)
  const forms = KINDS.flatMap(kind => [1, 2].map(form => ({ kind, form, height: HABIT[kind].tall })))
  return { W, views, layers, forms }
}
