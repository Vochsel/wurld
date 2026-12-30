import * as THREE from 'three'
import { generateStone } from './teven-stone.mjs'
import { dressHedge } from './teven-hedge.mjs'
import { generateTrolleys } from './teven-trolleys.mjs'
import { unpackSurvey, reader } from '../../legacy/src/engine/geo.js'
import { dice, vnoise } from '../../legacy/src/engine/shared.js'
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
  // woodland() attaches the original seeded seasonal growth to this group.
  trees.group = new THREE.Group()
  const settings = { people: true, quality: 'high', seed: 1 }
  // The first slice is the actual two-metre maintenance map read by
  // both the blade and soil shaders, including the heading at each hole.
  ground.maintenance = sward(plan, settings.seed).image.data
  populate(trees, geo, ground, plan, { reach: 2500, seed: settings.seed })
  for (const t of plan.trees) trees.add(t.k, t.x, t.z, t.h, t.w || 1, (t.x * .137 + t.z * .071 + 99) % 1)
  const W = { id:'teven', scene: new THREE.Scene(), floor: surface.height, settings, ground, geo, plan, trees, tick: [], air: {pano: null, uniforms: {}} }
  await recipe.dress(W, console.log)
  const hedge = W.structures.getObjectByName('hedge')
  W.structures.add(dressHedge(hedge, ground.height, dice(51314), vnoise))
  const layers = {
    ...generateStone(W), structures: W.structures, clubhouse: W.clubhouse, gate: W.gate,
    wires: W.wires, glazing: W.glazing, cars: W.cars, trolleys: generateTrolleys(W),
  }
  for (const t of trees.ridges) trees.list.push(t)
  const views = recipe.views(W)
  const forms = KINDS.flatMap(kind => [1, 2].map(form => ({ kind, form, height: HABIT[kind].tall })))
  // Only the poinciana by the crossing has the extra summer flowering.
  // Keep its planting, hue and root intact. The new form joins the
  // summer stems to the stock tree in its own frame before placement.
  const bloom = trees.group.children.find(mesh => mesh.children.some(c => c.isLOD))
  if (!bloom) throw new Error('Missing summer flowering in the Teven plan')
  const { x, z } = bloom.position
  const stand = trees.list.findLast(t => t[0] === x && t[2] === z)
  if (!stand) throw new Error('Flowering tree has no matching root')
  const stock = stand[7]
  const { kind, form, height } = forms[stock]
  // WTR1 reconstructs a perpendicular Z axis for each blossom. Apply
  // the inverse anisotropic crown width only after decoding those axes.
  const sy = Math.fround(height) / Math.fround(stand[3])
  const sx = sy / Math.fround(stand[5])
  const local = { scale: [sx, sy, sx].map(Math.fround), rotate: [0, Math.fround(-stand[4] * 180 / Math.PI), 0] }
  stand[7] = forms.length
  forms.push({ kind: kind + '_bloom', form, height, stock, bloom, local })
  return { W, views, layers, forms }
}
