// A row of styling stations shares one virtual eye. Bound the off-axis
// frustum by the visible glass rather than drawing a second full viewport.
import * as THREE from 'three'

const up = new THREE.Vector3(0, 1, 0)
const V = () => new THREE.Vector3()
const vertex = /* glsl */ `
  varying vec2 edge;
  varying vec4 projected;
  uniform mat4 reflected;
  void main() {
    vec4 point = modelMatrix * vec4(position, 1.);
    projected = reflected * point;
    edge = uv * 2. - 1.;
    gl_Position = projectionMatrix * viewMatrix * point;
  }`
const fragment = /* glsl */ `
  varying vec2 edge;
  varying vec4 projected;
  uniform sampler2D silver;
  void main() {
    vec2 p = projected.xy / projected.w * .5 + .5;
    vec3 light = texture2D(silver, p).rgb;
    float bevel = smoothstep(.98, 1., max(abs(edge.x),abs(edge.y)));
    vec3 glass = light * vec3(.868,.912,.91) + vec3(.009,.013,.016);
    gl_FragColor = vec4(mix(glass, vec3(.38,.41,.4), bevel * .26), 1.);
    #include <tonemapping_fragment>
    #include <colorspace_fragment>
  }`

// x is horizontal in the reflected *image*. The eye is always behind
// the pane. Clipping just beyond the front surface excludes its backing.
export function mirrorCamera(camera, eye, normal, right, bounds) {
  const distance = eye.dot(normal) - bounds.depth
  if (distance < .04) return false
  camera.position.copy(eye).addScaledVector(normal,-2*distance)
  camera.matrixWorld.makeBasis(right,up,normal.clone().negate())
  camera.quaternion.setFromRotationMatrix(camera.matrixWorld)
  camera.updateMatrixWorld()
  const x = eye.dot(right), y = eye.y
  const near = distance + .004, scale = near / distance
  camera.near = near
  camera.far = near + 140
  camera.projectionMatrix.makePerspective(
    (bounds.left - x)*scale, (bounds.right - x)*scale,
    (bounds.top - y)*scale, (bounds.bottom - y)*scale, near, camera.far
  )
  camera.projectionMatrixInverse.copy(camera.projectionMatrix).invert()
  return true
}

function wall(room, side, keep, geometry) {
  const target = keep(new THREE.WebGLRenderTarget(1,1,{ type: THREE.HalfFloatType }))
  const reflected = new THREE.Matrix4()
  const material = keep(new THREE.ShaderMaterial({
    uniforms: { silver: { value: target.texture }, reflected: { value: reflected } },
    vertexShader: vertex, fragmentShader: fragment,
  }))
  const normal = new THREE.Vector3(-side,0,side ? 0 : 1).transformDirection(room.box.matrixWorld)
  const right = V().crossVectors(normal,up)
  const cells = room.kit.mirrors.filter(p => p.side === side).map(({x,y,z,w,h}) => {
    const glass = new THREE.Mesh(geometry,material)
    glass.visible = false
    glass.position.set(x,y,z)
    glass.rotation.y = -side * Math.PI / 2
    glass.scale.set(w,h,1)
    room.box.add(glass)
    glass.updateMatrixWorld()
    const centre = V().setFromMatrixPosition(glass.matrixWorld)
    const at = centre.dot(right)
    return {
      glass, depth: centre.dot(normal), left: at-w/2, right: at+w/2, top: centre.y+h/2, bottom: centre.y-h/2,
      box: new THREE.Box3().setFromObject(glass),
    }
  })
  return { target, reflected, normal, right, cells, age: 0, eye: V() }
}

export function mirrors(rd, scene, cam, keep) {
  const frustum = new THREE.Frustum(), vp = new THREE.Matrix4()
  const camera = new THREE.PerspectiveCamera(), cache = new WeakMap()
  const visible = []
  let geometry
  function render(row, high) {
    let left = Infinity, right = -Infinity, top = -Infinity, bottom = Infinity
    for (const cell of row.cells) {
      if (!frustum.intersectsBox(cell.box)) continue
      left = Math.min(left,cell.left)
      right = Math.max(right,cell.right)
      top = Math.max(top,cell.top)
      bottom = Math.min(bottom,cell.bottom)
    }
    if (left === Infinity) { row.age = 0; return }
    const depth = row.cells[0].depth
    if (!mirrorCamera(camera,cam.position,row.normal,row.right,{ left,right,top,bottom,depth })) return
    for (const cell of row.cells) if (cell.left >= left && cell.right <= right) visible.push(cell.glass)
    if (!high && row.age === 1 && left === row.left && right === row.end && row.eye.distanceToSquared(cam.position) < .0025) {
      row.age++
      return
    }
    row.age = 1
    row.left = left
    row.end = right
    row.eye.copy(cam.position)
    const w = right-left, h = top-bottom
    const density = Math.min(high ? 576 : 320, (high ? 1536 : 832)/Math.max(w,h))
    row.target.setSize(Math.ceil(w*density),Math.ceil(h*density))
    row.reflected.multiplyMatrices(camera.projectionMatrix,camera.matrixWorldInverse)
    rd.setRenderTarget(row.target)
    rd.render(scene,camera)
  }
  return (q, mode) => {
    for (const glass of visible) glass.visible = false
    visible.length = 0
    if (!q?.kit.mirrors || mode === 'smooth') return
    if (!cache.has(q)) {
      q.box.updateWorldMatrix(true,false)
      geometry ??= keep(new THREE.PlaneGeometry())
      const sides = new Set(q.kit.mirrors.map(p => p.side))
      cache.set(q,Array.from(sides,side => wall(q,side,keep,geometry)))
    }
    frustum.setFromProjectionMatrix(vp.multiplyMatrices(cam.projectionMatrix,cam.matrixWorldInverse))
    const target = rd.getRenderTarget(), update = rd.shadowMap.needsUpdate
    rd.shadowMap.needsUpdate = false
    try {
      // Both facing walls remain hidden until all captures have completed.
      for (const row of cache.get(q)) render(row,mode === 'high')
    } finally {
      rd.setRenderTarget(target)
      rd.shadowMap.needsUpdate = update
      for (const glass of visible) glass.visible = true
    }
  }
}
