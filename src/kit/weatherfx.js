// Two overlapping volumes of drops in world space. The near volume resolves
// individual impacts. The outer one suggests rain across the street. Both
// wrap around the eye without changing scale or travelling with the camera.
import * as THREE from 'three'
import { dice } from './geo.js'

const MAX = 12400

const vertexShader = /* glsl */ `
  attribute vec4 seed;
  uniform float time, snow;
  uniform vec2 travel, slant;
  uniform vec4 dryA;
  uniform vec2 dryB;
  varying vec2 coord;
  varying float strength;

  void main() {
    float layer = step(.615,seed.w);
    float mass = fract(seed.w*117.3);
    float span = mix(32.,103.,layer);
    float fall = mix(6.1+mass*3.88,.59+mass*.94,snow);
    vec3 path = vec3(travel.x,-time*fall,travel.y);
    path.xz += snow*vec2(sin(time*1.37+seed.y*13.),cos(time*1.57+seed.x*33.))*(.2+seed.z*.41);
    vec3 local = mod(seed.xyz*span + path - cameraPosition,span)-.5*span;
    vec3 place = cameraPosition + local;
    vec2 d = place.xz - dryA.xy;
    vec2 plane = abs(vec2(dot(d,vec2(dryA.z,-dryA.w)),dot(d,dryA.wz)));
    vec4 centre = viewMatrix*vec4(place,1.);
    float depth = -centre.z;
    if(depth<.36 || (plane.x<dryB.x && plane.y<dryB.y)){
      gl_Position=vec4(2.,2.,2.,1.);
      return;
    }

    // Limit perceived shutter travel close to the lens. The centre line
    // follows the fall vector, while its soft edge stays screen-facing.
    vec3 axis = mat3(viewMatrix)*vec3(-slant.x,fall,-slant.y);
    vec2 tangent = axis.xy + centre.xy*(axis.z/depth);
    float stretch = length(tangent);
    vec2 dir = tangent / max(.001,stretch);
    vec2 side = vec2(dir.y,-dir.x);
    float radius = mix(.00165,.013,snow)*(.77+.67*mass);
    radius += depth*mix(.00106,.00165,snow)/projectionMatrix[1][1];
    float travelLength = min(depth*.021,stretch*(.0055+.0084*mass));
    vec2 delta = side*position.x*radius + dir*position.y*mix(travelLength+radius,radius,snow);
    centre.xy += delta;
    gl_Position = projectionMatrix*centre;
    coord = position.xy;
    float range = length(local);
    strength = (1.-smoothstep(.374*span,.50*span,range)) * smoothstep(.39,2.6,range);
    strength *= mix(1.,.75*smoothstep(7.,16.,range),layer) * (.54+.46*mass);
  }
`

const fragmentShader = /* glsl */ `
  uniform float fade, snow;
  uniform vec3 col;
  varying vec2 coord;
  varying float strength;
  void main() {
    float mist = 1.-smoothstep(.04,1.,dot(coord,coord));
    float streak = (1.-smoothstep(.05,1.,abs(coord.x))) * (.73-.42*coord.y) *
      (1.-smoothstep(.61,1.,abs(coord.y)));
    gl_FragColor = vec4(col, strength * fade * mix(streak,mist,snow));
  }
`

export function weatherfx(scene, keep, air, still, { relief, sky }) {
  const random = dice(77)
  const geometry = keep(new THREE.InstancedBufferGeometry())
  geometry.setAttribute('position', new THREE.Float32BufferAttribute([-1,-1,0, 1,-1,0, 1,1,0, -1,1,0],3))
  geometry.setIndex([0,1,2, 0,2,3])
  geometry.setAttribute('seed', new THREE.InstancedBufferAttribute(Float32Array.from({length:4*MAX},random),4))
  const U = {
    dryA: { value: new THREE.Vector4(0,0,1,0) }, dryB: { value: new THREE.Vector2() },
    time: air.time, travel: { value: new THREE.Vector2() }, slant: { value: new THREE.Vector2() },
    col: { value: new THREE.Color() }, fade: { value: 0 }, snow: { value: 0 },
  }
  const material = keep(new THREE.ShaderMaterial({
    uniforms: U, transparent: true, depthWrite: false, vertexShader, fragmentShader,
  }))
  const drops = new THREE.Mesh(geometry,material)
  drops.frustumCulled = drops.visible = false
  drops.renderOrder = 7
  scene.add(drops)

  let w = null, flash = 6
  const speed = new THREE.Vector2()
  return {
    get now() { return w },
    set(next) {
      w = next
      air.rain.value = THREE.MathUtils.clamp(w?.rain || 0, 0, 1)
      const v = (w?.wind ?? 3.6) / 3.6, a = ((w?.from || 0) + 180)*Math.PI/180
      air.dir.value.set(Math.sin(a),-Math.cos(a))
      air.wind.value = still ? 0 : .03 + Math.min(.5,v*.032)
      speed.copy(air.dir.value).multiplyScalar(v*1.6)
      sky.set(w, speed.toArray())
      relief.shade.value = w ? .2*Math.max(0,1-Math.abs((w.cloud || 0)-.5)*2.1) : 0
      U.snow.value = w?.snow ? 1 : 0
      U.slant.value.copy(air.dir.value).multiplyScalar(Math.min(w?.snow ? 2 : 6,v*(w?.snow ? .29 : .42)))
      geometry.instanceCount = Math.round(MAX*(.14+.86*(w?.rain || w?.snow || 0)))
    },
    // Dry floor bounds [x, z, yaw, half-width, half-depth].
    dry(r) {
      if (!r) return U.dryB.value.set(0,0)
      U.dryA.value.set(r[0],r[1],Math.cos(r[2]),Math.sin(r[2]))
      U.dryB.value.set(r[3],r[4])
    },
    advance(dt) {
      if (!still) {
        air.time.value += dt
        U.travel.value.addScaledVector(U.slant.value,dt)
        relief.blow.value.addScaledVector(speed,dt)
      }
    },
    step(dt, eye, look, night, roof) {
      this.advance(dt)
      sky.step(still ? 0 : dt,look)
      const distance = eye.distanceTo(look)
      drops.visible = !!(w?.rain || w?.snow) && distance < 310
      if (drops.visible) {
        const strength = 1-THREE.MathUtils.smoothstep(distance,49,310)
        U.col.value.set(w.snow ? '#ffffff' : night > .5 ? '#c5d8f3' : '#b7cad9')
        U.fade.value = (w.snow ? .94 : .265 + .31*w.rain) * strength * (roof ? .69 : 1)
      }
      if (w?.storm && !still) {
        flash -= dt
        if (flash < 0) flash = 9 + Math.random()*9
        if (flash < .5) return Math.sin(flash*Math.PI*2)*.5
      }
      return 0
    },
  }
}
