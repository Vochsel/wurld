import * as THREE from 'three'
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js'
import { noise } from '../clouds.js'
import { earthRadius } from '../film/orbit.js'
import { basis } from './survey.js'
import { earthMaps } from './earthMaps.js'
import { vertexShader, fragmentShader } from './earthShader.js'

const UP = new THREE.Vector3(0,1,0), ORIGIN = new THREE.Vector3()
const smooth = THREE.MathUtils.smoothstep
const v = () => new THREE.Vector3()

// A map is north-up. Orbiting above it and framing a local point of
// interest are two distinct moves. Finish recentring the planet first,
// looking down the radius with local north at the top of the picture.
// Only change heading after leaving the map and lowering the gaze.
export function approach(yaw, distance, arc, out) {
  const closeup = THREE.MathUtils.clamp(Math.log(100/distance),0,5)
  const dolly = 2.45 + Math.abs(yaw)*1.08 + closeup*.26
  const descent = 5.48 + arc*1.18
  return { split:dolly/(dolly+descent), duration:(out?.704:1)*(dolly+descent) }
}

export function flight(t, low, high, reach, aspect, split=.395) {
  const width = Math.min(1,1.82/aspect)*Math.min(1900,reach)
  const end = Math.max(width*.47,low*1.12)
  const a = Math.log(end/low), b = Math.log(high/end)
  // Hermite segments in log distance with a shared derivative at the
  // handoff. Depend on normalised time so reversing a flight retraces it.
  const rate = Math.min(1.26*a/split, 12, 2*b/(1-split))
  const u = t < split ? t/split : (t-split)/(1-split)
  const s = smooth(u,0,1)
  const log = t < split
    ? a*s - rate*split*u*u*(1-u)
    : a + b*s + rate*(1-split)*u*(1-u)*(1-u)
  const height = low*Math.exp(log)
  const mix = smooth(height,end,Math.max(width*1.58,end*1.71))
  const progress = THREE.MathUtils.clamp(1-t/split,0,1)
  const tilt = 1-.74*smooth(progress,0,.68)-.26*smooth(progress,.34,1)
  const bearing = smooth(progress,.237,.977)
  const turn = smooth(t,split+.46*(1-split),1)
  return { height, mix, tilt, bearing, turn }
}

export function groundPose(ground, target, anchor, path, sample, fov) {
  const {at, yaw, elevation} = path
  const {height, tilt, bearing} = sample
  const pitch = THREE.MathUtils.lerp(elevation,Math.PI/2,tilt)
  target.copy(at).lerp(anchor,tilt)
  ground.fov = THREE.MathUtils.lerp(path.fov,fov,tilt)
  // A vertical lookAt is singular. Set a zero-roll yaw/pitch directly
  // so the ground pass agrees with the map down to a sub-pixel.
  ground.rotation.set(-pitch,yaw*bearing,0,'YXZ')
  ground.position.set(0,0,height).applyQuaternion(ground.quaternion).add(target)
}

export function earthView(rd, model, climate, night, mode, onGrab, air) {
  const { east, north, normal } = basis(model.lat,model.lng)
  const site = {
    id:model.id, at:[model.lat,model.lng], desert:climate==='dry',
    urban:climate==='city' ? .83 : .39,
  }
  let maps = earthMaps(rd,model,site,mode,night)
  let replacement
  const scene = new THREE.Scene(), cam = new THREE.PerspectiveCamera(32,1,.00001,64)
  cam.position.copy(normal).multiplyScalar(5)
  const controls = new OrbitControls(cam,rd.domElement)
  controls.addEventListener('start',onGrab)
  Object.assign(controls,{
    enabled:false, enableDamping:true, dampingFactor:.107, enablePan:false,
    minDistance:1.063, maxDistance:17, rotateSpeed:.44, zoomSpeed:1.21,
  })
  const uniforms = {
    ...maps.uniforms,
    cover: { value:.25 }, drift:air.drift, steps:{value:10},
    weather: { value:noise() }, reach:{value:Math.min(2,model.reach/1000)},
    east:{ value:east }, centre:{ value:normal }, sun:{ value:v() },
    high:{value:4}, eyeKm:{value:new THREE.Vector2()}, t:{value:0},
    px:{value:0}, pitch:{value:0}, dusk:night, opacity:{value:1}, localMix:{value:1},
    region:{value:new THREE.Vector4(site.urban,0,Number(site.desert),0)},
  }
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(2,2),new THREE.ShaderMaterial({
    uniforms,vertexShader,fragmentShader,depthTest:false,depthWrite:false,transparent:true,toneMapped:false,
  }))
  mesh.frustumCulled = false
  scene.add(mesh)

  let phase = '', elapsed = 0, path, opacity = 0, spin = 0
  const point = v(), anchor = v().set(0,model.ground,0)
  const siteDirection = new THREE.Spherical().setFromVector3(normal)
  let previousSize = 0
  const radius = () => Math.hypot(1,cam.projectionMatrix.elements[5]/(.77*Math.min(1,cam.aspect)))
  function size(width,height) {
    cam.aspect = width/height
    cam.fov = width < 600 ? 46 : 32
    cam.updateProjectionMatrix()
    const next = radius()
    if (phase === 'orbit' && previousSize) cam.position.multiplyScalar(next/previousSize)
    previousSize = next
  }
  function start(out, frame, width, height) {
    if (phase === (out ? 'in' : 'out')) {
      elapsed = Math.max(0,path.duration-elapsed)
      phase = out ? 'out' : 'in'
      return
    }
    size(width,height)
    controls.enabled = controls.autoRotate = controls.enableDamping = false
    cam.up.copy(UP)
    if (out) cam.position.copy(normal).multiplyScalar(radius())
    // Clear residual drag without nudging a held shot on the first
    // frame of the return flight.
    const startPosition = cam.position.clone()
    controls.update(0)
    cam.position.copy(startPosition)
    controls.update(0)
    controls.enableDamping = true
    phase = out ? 'out' : 'in'
    elapsed = spin = 0
    const [at, distance, elevation, yaw, fov=cam.fov] = frame
    const direction = v().copy(cam.position).normalize()
    const arc = normal.angleTo(direction)
    const altitude = (cam.position.length()-1)*earthRadius
    const orbit = new THREE.Spherical().setFromVector3(direction)
    const lon = orbit.theta-siteDirection.theta
    path = { at,distance,elevation,yaw,fov,altitude, ...approach(yaw,distance,arc,out),
      dPhi:orbit.phi-siteDirection.phi,dTheta:Math.atan2(Math.sin(lon),Math.cos(lon)) }
    maps.streets()
  }
  function advance(dt,ground,target,w,h,cinematic,held=false) {
    size(w,h)
    if (phase === 'orbit') {
      uniforms.high.value = cam.position.length()-1
      controls.enabled = true
      controls.autoRotate = cinematic && !held
      // OrbitControls still integrates angular velocity with autoRotate
      // off. Skip that step while holding, keeping a drag available.
      if (held) return
      if (cinematic) spin += dt
      controls.autoRotateSpeed = .52*Math.cos(.186*spin)
      controls.update(dt)
      cam.updateMatrixWorld()
      return
    }
    elapsed += dt
    const { distance,altitude,duration,split,dPhi,dTheta } = path
    const u = Math.min(1,elapsed/duration)
    const sample = flight(phase==='out' ? u : 1-u,distance,altitude,model.reach,cam.aspect,split)
    const { height,mix,turn } = sample
    opacity = mix
    uniforms.high.value = height/earthRadius
    if (mix>0) {
      cam.position.setFromSphericalCoords(1+height/earthRadius,
        siteDirection.phi+dPhi*turn,siteDirection.theta+dTheta*turn)
      cam.lookAt(ORIGIN)
    }
    if (mix<1) groundPose(ground,target,anchor,path,sample,cam.fov)
    if (u === 1) {
      phase = phase === 'out' ? 'orbit' : ''
      controls.enabled = phase === 'orbit'
    }
  }
  function draw(solar, time, marker, cover) {
    if (!opacity) { if(marker) marker.hidden=true; return }
    const p = cam.position
    uniforms.sun.value.copy(normal).multiplyScalar(solar.y).addScaledVector(east,solar.x).addScaledVector(north,-solar.z)
    const high = p.length()-1
    uniforms.cover.value = cover ?? .24
    uniforms.steps.value = mode === 'high' ? 16 : mode === 'smooth' ? 5 : 10
    uniforms.t.value = time
    uniforms.high.value = high
    uniforms.eyeKm.value.set(p.dot(east)*6371,p.dot(north)*6371)
    uniforms.pitch.value = 2/(cam.projectionMatrix.elements[5]*rd.domElement.height)
    uniforms.px.value = high*6371*uniforms.pitch.value
    uniforms.opacity.value = opacity
    const clear = rd.autoClear
    rd.autoClear = opacity === 1
    try { rd.render(scene,cam) } finally { rd.autoClear = clear }
    if (marker) {
      cam.updateMatrixWorld()
      point.copy(normal).project(cam)
      const visible = phase==='orbit' && p.dot(normal)>1 && Math.max(Math.abs(point.x),Math.abs(point.y))<.96
      marker.hidden = !visible
      if (visible) {
        marker.style.left = (50+50*point.x)+'%'
        marker.style.top = (50-50*point.y)+'%'
      }
    }
  }
  return {
    start,advance,draw,
    get mode() { return mode },
    get phase(){return phase},
    get opacity(){return opacity},
    get altitude(){return uniforms.high.value*earthRadius},
    async quality(next) {
      replacement?.dispose()
      replacement = null
      if (next===mode) return
      const candidate = replacement = earthMaps(rd,model,site,next,night)
      try {
        await candidate.load()
        if (candidate!==replacement) return
        maps.dispose()
        maps = candidate
        Object.assign(uniforms,maps.uniforms)
        replacement = null
        mode = next
      } catch (err) {
        candidate.dispose()
        if (candidate===replacement) {
          replacement = null
          console.warn('Keeping the previous Earth detail level',err)
        }
      }
    },
    skip(){if (path && phase !== 'orbit') elapsed = path.duration},
    prepare(){
      rd.compile(scene,cam)
      return maps.load()
    },
    dispose(){
      controls.dispose()
      replacement?.dispose()
      replacement = null
      maps.dispose()
      mesh.geometry.dispose()
      mesh.material.dispose()
    },
  }
}
