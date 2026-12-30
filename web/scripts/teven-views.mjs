import { actorParams } from './teven-actors.mjs'

// Use world-space poses, including the height of decks over the terrain.
// Preserve the graph's user-facing names and lens settings. Replace just
// the parameter objects to leave the hand-written layout intact.
const names = {
  overview: 'main', crossing: 'bridge', canopy: 'poinciana', club: 'clubhouse', shop: 'pro-shop',
}
const vector = v => v.toArray().map(Math.fround)

export function syncGraph(source, views, pond, forms, layers, sites) {
  const { nodes } = JSON.parse(source)
  const placements = actorParams(nodes, sites)
  const cameras = new Map()
  for (const { key, pose } of views.places) cameras.set(names[key] ?? key, pose)
  for (const { key, pose } of views.stops) cameras.set('hole-' + key, pose)

  // A changed order would silently select the wrong forms for a whole
  // species. Require an explicit graph edit when the set of forms changes.
  const templates = nodes.trees.inputs.geometry
  if (templates.length !== forms.length || templates.some((id, i) => {
    const { kind, form, stock } = forms[i]
    const tree = nodes[id]
    if (stock !== undefined && (tree.type !== 'merge' || tree.inputs.in[0] !== templates[stock])) return true
    let template = tree
    if (stock !== undefined) {
      const local = tree.inputs.in[1]
      if (nodes[local]?.type !== 'transform') return true
      placements[local] = forms[i].local
      template = nodes[nodes[local].inputs.in]
    }
    return template?.params?.kind !== kind || template?.params?.form !== form
  })) throw new Error('Tree forms in the graph must follow the planting order')
  const parts = Object.values(nodes).filter(n => n.type === 'survey_structure').map(n => n.params.layer)
  if (parts.length !== Object.keys(layers).length || Object.keys(layers).some(name => !parts.includes(name)))
    throw new Error('Structure layers in the graph differ from the site')

  let count = 0
  for (const [key, node] of Object.entries(nodes)) {
    if (node.type !== 'scene_camera' && key !== 'pond_water' && !placements[key]) continue
    const params = node.params
    if (placements[key]) Object.assign(params, placements[key])
    else if (key === 'pond_water') params.level = Math.fround(pond.level)
    else {
      const pose = cameras.get(params.name)
      if (!pose) throw new Error('Missing camera ' + params.name)
      Object.assign(params, { position: vector(pose.eye), target: vector(pose.aim), above_ground: false, fov: pose.fov })
      count++
    }
    const start = source.indexOf('\n    "' + key + '":')
    const at = source.indexOf('"params": ', start) + 10
    const end = source.indexOf('}', at) + 1
    if (start < 0 || source[at] !== '{' || end <= at) throw new Error('Unexpected layout in ' + key)
    // Spaces belong after JSON separators, never inside a point table or expression.
    const text = JSON.stringify(params).replace(/"(?:\\.|[^"\\])*"|[:,]/g, token => token.length === 1 ? token + ' ' : token)
    source = source.slice(0, at) + text + source.slice(end)
  }
  if (JSON.stringify(JSON.parse(source).nodes) !== JSON.stringify(nodes)) throw new Error('Unexpected graph change')
  console.log(count, 'shared camera poses and', sites.length, 'stationary players and visitors')
  return source
}
