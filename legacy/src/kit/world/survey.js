import * as THREE from 'three'
import { surveySites } from '../film/atlas.js'
const sites = surveySites
export function basis(lat, lng) {
  const a = THREE.MathUtils.degToRad(lat), b = THREE.MathUtils.degToRad(lng)
  const east = new THREE.Vector3(-Math.sin(b),0,-Math.cos(b))
  const normal = new THREE.Vector3(Math.cos(b)*Math.cos(a),Math.sin(a),-Math.sin(b)*Math.cos(a))
  const north = new THREE.Vector3().crossVectors(normal,east)
  return { east, north, normal }
}

// Several venues use one regional survey. Project the venue origin and
// its tangent vectors into that survey in double precision. The fragment
// shader then operates in local kilometres, even on a street-sized view.
export function survey(model) {
  const {normal,north,east} = basis(model.lat,model.lng)
  let closest = null, distance = 24
  for (const site of sites) {
    const frame = basis(site.lat,site.lng)
    const d = normal.angleTo(frame.normal)*6371
    if (d >= distance) continue
    closest = {
      site: { id:site.id, at:[site.lat,site.lng] },
      frame,
      span:site.id === 'melb' ? 40.96 : 24.576,
      centre: new THREE.Vector2(normal.dot(frame.east),normal.dot(frame.north)).multiplyScalar(6371),
      axes: new THREE.Vector4(east.dot(frame.east),north.dot(frame.east),east.dot(frame.north),north.dot(frame.north)),
    }
    distance = d
  }
  return closest
}
