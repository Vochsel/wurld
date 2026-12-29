// A small reflection probe for indirect light. Rebuild only on a room change
// or at dusk. The front wall faces local +Z, with the same turn as the room.
// PBR materials pick a mip level according to the polish of each surface.
import * as THREE from 'three'
import { RectAreaLightUniformsLib } from 'three/examples/jsm/lights/RectAreaLightUniformsLib.js'
import { floorLighting } from '../film/contact.js'
import { mirrors } from './mirrors.js'
import { mirror } from '../film/photography.js'

const up = new THREE.Vector3(0, 1, 0)
const { smoothstep } = THREE.MathUtils
const roomSky = /* glsl */ `
  varying vec3 ray;
  uniform vec3 floorTint, wallTint, lampTint;
  uniform float daylight, warmth;
  void main() {
    vec3 d = normalize(ray);
    vec3 side = mix(wallTint, floorTint, smoothstep(.12,.62,-d.y));
    vec3 colour = mix(side, vec3(.51,.45,.37), smoothstep(.07,.58,d.y));
    // Broad windows, thin mullions and a sill, reflected in the glassware.
    vec2 q = d.xy / max(.1,d.z);
    vec2 edge = abs(q) - vec2(1.3,.375);
    float windows = (1.-smoothstep(-.02,.02,max(edge.x,edge.y))) * step(.1,d.z);
    windows *= smoothstep(.015,.058,abs(fract(q.x*2.1)-.5));
    colour += mix(vec3(.075,.121,.24),vec3(1.72,2.02,2.36),daylight) * windows;
    // Indirect highlights from strips, pendants and sconces.
    vec2 ceiling = d.xz/max(.03,d.y);
    vec2 grid = abs(fract(ceiling*vec2(.59,.51))-.5);
    float strip = 1.-smoothstep(.045,.09,grid.y);
    float lamps = (1.-smoothstep(.026,.09,length(grid))) + .28*strip;
    colour += lampTint*lamps*4.5*smoothstep(.22,.5,d.y);
    float shelf = (1.-smoothstep(.03,.11,abs(d.y-.16))) * smoothstep(.22,.8,-d.z);
    colour += lampTint*shelf*(.57+warmth);
    gl_FragColor = vec4(colour, 1.);
  }`
function probe(rd, keep) {
  const stage = new THREE.Scene(), gen = keep(new THREE.PMREMGenerator(rd))
  const u = {
    floorTint: { value: new THREE.Color() }, wallTint: { value: new THREE.Color() },
    lampTint: { value: new THREE.Color() }, daylight: { value: 1 }, warmth: { value: 1 },
  }
  const shell = new THREE.Mesh(keep(new THREE.BoxGeometry(6,6,6)), keep(new THREE.ShaderMaterial({
    side: THREE.BackSide, uniforms: u, fragmentShader: roomSky,
    vertexShader: 'varying vec3 ray; void main(){ ray=position; gl_Position = projectionMatrix * modelViewMatrix * vec4(position,1.); }',
  })))
  stage.add(shell)
  let target, last, sun
  keep({ dispose() { target?.dispose() } })
  function tint(c, s, fallback) {
    c.set(typeof s === 'string' && s.startsWith('#') ? s.split('|')[0] : fallback)
    c.lerp(new THREE.Color(.25,.25,.25), .3)
  }
  return (q, turn, daylight, warm, lamp) => {
    const phase = Math.round(daylight * 4)
    if (q !== last || phase !== sun) {
      last = q; sun = phase
      shell.rotation.y = turn
      tint(u.floorTint.value, q.r?.floor, '#a4795c')
      tint(u.wallTint.value, q.r?.walls, warm ? '#926c4b' : '#cabfae')
      u.lampTint.value.set(lamp)
      u.daylight.value = warm ? phase * .07 : phase / 4
      u.warmth.value = warm ? 1 : 0
      target?.dispose()
      target = gen.fromScene(stage, .016, .1, 20, { size: 64 })
    }
    return target.texture
  }
}

// Use exactly two soft emitters, even across changes of room and time.
// Changing the number of lights would recompile every lit material.
export function lighting({ rd, scene, cam, keep, air, night, fit, suit, glint, G, venue }) {
  RectAreaLightUniformsLib.init()
  const lamps = fit?.bulbs || suit?.lamps || []
  // Use the same doorway and orientation as the arrival paths. Prefer a
  // public lobby when several rooms share the ground floor.
  const doors = Object.values(suit?.rooms || {}).filter(o =>
    !o.r.out && o.z.floor === 0 && suit.ahead(o) < 3)
  const front = doors.find(o => o.r.type === 'lobby') || doors.find(o => o.view) || doors[0]
  const window = new THREE.RectAreaLight(), counter = new THREE.RectAreaLight()
  scene.add(window, counter)
  const indirect = probe(rd, keep), contact = floorLighting(keep, air.mirror, G, 960)
  const glass = mirrors(rd, scene, cam, keep)
  const bounce = mirror(keep, rd, scene, cam, air)
  const pools = (suit?.pools || []).map(([ring,y]) => {
    const bounds = new THREE.Box3()
    for (const [x,z] of ring) bounds.expandByPoint(new THREE.Vector3(x,G+y,-z))
    return bounds
  })
  const frustum = new THREE.Frustum(), vp = new THREE.Matrix4()
  const omit = [], lastEye = new THREE.Vector3(), lastDir = new THREE.Quaternion()
  let last, level, lastWhole, lastSun, floor, count = 0, mirrorHeight
  function light(q, whole, n, dark) {
    const upper = !!fit?.upper && n === 2
    if (q !== last || n !== level) contact(q || fit, upper)
    const type = q?.r?.type || fit?.kind
    const bar = /^(marble|bar|pub|lounge|spa)$/.test(type)
    const bright = /^(gym|shop|salon|lobby|retail)$/.test(type)
    const lamp = q?.r.lampTint ?? (bar ? '#ffc181' : bright ? '#ffead0' : '#ffdaab')
    const T = fit ? fit.rot : q ? THREE.MathUtils.degToRad(q.r.turn) : 0
    scene.environment = whole ? indirect(q || fit, T, 1-dark, bar, lamp) : glint.sky
    if (q === last && whole === lastWhole && level === n && dark === lastSun) return
    count = 0
    last = q; lastWhole = whole; level = n; lastSun = dark
    floor = null
    window.intensity = counter.intensity = 0
    for (const l of lamps) l.intensity = 0
    const outside = !whole && !n && !q
    const centre = fit ? fit.near[0].clone() : (q || front)?.aim.clone() || new THREE.Vector3()
    centre.y = G + (fit ? upper ? 3.65 : fit.floor : q ? q.y + .03 : 0)
    function point(x,y,z,t=T,base=centre) {
      return new THREE.Vector3(x,y,z).applyAxisAngle(up,t).add(base)
    }
    function area(l, pos, w,h, color, power, pitch, yaw=T) {
      l.position.copy(pos)
      l.quaternion.setFromEuler(new THREE.Euler(pitch, yaw, 0, 'YXZ'))
      l.color.set(color); l.intensity = power
      l.width = w; l.height = h
    }
    function bulb(l, p, color, power, radius) {
      l.position.copy(l.parent.worldToLocal(p))
      l.color.set(color); l.intensity = power
      l.distance = radius; l.decay = 2
    }
    if (outside) {
      if (!dark) return
      // At night the brightest surfaces from the street should be the
      // threshold and soffit. Both emitters are directional, so the roof
      // above the canopy stays dark. The two bulbs pick up nearby people.
      const down = -Math.PI/2, glow = '#ffcc86'
      if (fit) {
        if (fit.kind === 'cafe') {
          area(window,fit.spot(5.44,-10.72,2.52),3.17,1.47,glow,6.45*dark,down,fit.rot)
          area(counter,fit.spot(9.21,-7.15,2.34),3.78,.87,'#ffddad',4.74*dark,down,fit.rot+Math.PI/2)
          bulb(lamps[0],fit.spot(3.61,-10.945,2.07),glow,4.64*dark,6.3)
          bulb(lamps[1],fit.spot(7.64,-7.945,2.18),'#ffd6a0',6.4*dark,6.7)
        } else {
          const [u,v] = fit.door
          area(window,fit.spot(u,v-.8,3.03),5.2,1.72,glow,6.18*dark,down,fit.rot)
          area(counter,fit.spot(21.5,-17.93,3.25),13.3,1.57,'#ffd398',3.18*dark,down,fit.rot)
          lamps.forEach((l,i) => bulb(l,fit.spot(...fit.lamps[i]),glow,13.2*dark,11))
        }
      } else if (venue.startsWith('a28e3a49')) {
        // Deep porte-cochère at the base of the canyon.
        area(window,point(13,4.12,105.8),21.4,4,glow,4.7*dark,down,0)
        area(counter,point(13,3.23,92.5),16.2,3.7,'#ffbd76',3.84*dark,down,0)
        lamps.forEach((l,i) => bulb(l,point(3+i*20,2.86,108.08),glow,14*dark,12))
      } else if (suit?.evening) {
        // the venue says where its own lights hang: two soft panels facing down, two bulbs
        const { panels, bulbs } = suit.evening, put = ({ at: [x,y], h }) => new THREE.Vector3(x,G+h,-y)
        panels.forEach((p,i) => area([window,counter][i],put(p),p.w,p.d,p.tint || glow,p.power*dark,down,THREE.MathUtils.degToRad(p.turn)))
        bulbs.forEach((p,i) => lamps[i] && bulb(lamps[i],put(p),p.tint || glow,p.power*dark,p.reach))
      } else if (front) {
        const {at,turn,w,d,door} = front.r, a = THREE.MathUtils.degToRad(turn)
        const threshold = new THREE.Vector3(at[0],G+front.y,-at[1])
        const atDoor = (x,y,z) => point((door||0)+x,y,d/2+suit.ahead(front)+z,a,threshold)
        const span = Math.min(w*.68,7.4)
        const tint = front.r.lampTint || glow
        area(window,atDoor(0,2.7,1.01),span,1.27,tint,6.44*dark,down,a)
        area(counter,atDoor(0,1.86,.28),span*.88,1.86,'#ffe0b8',1.85*dark,Math.PI,a)
        lamps.forEach((l,i) => bulb(l,atDoor((i-.5)*span,2.32,.855),tint,6.85*dark,8))
      }
      return
    }
    if (!fit && !q) return
    if (q?.r.out) {
      const hut = q.r.hut
      if (hut) {
        const [u,v,a] = hut, base = point(u,0,-v), angle = T+a
        const at = (x,y,z) => point(x,y,z,angle,base)
        area(window, at(0,1.59,-.86), 5.15,.81,'#ffcb88',1.6+dark,Math.PI,angle)
        area(counter, at(0,2.22,1.27), 5.8,.31,'#ffe2a7',3.9+dark,-Math.PI/2,angle)
        lamps.forEach((l,i) => bulb(l,at((i-.5)*3.7,1.98,1),'#ffd48b',.65+dark,4.3))
      } else {
        lamps.forEach((l,i) => bulb(l,point((i-.5)*q.r.w*.44,3.77,0),lamp,.9+dark*12,14))
      }
      return
    }
    const cafe = fit?.kind === 'cafe'
    const w = q?.r.w ?? (cafe ? 8.4 : 17.7), d = q?.r.d ?? (cafe ? 7.8 : 14.9)
    const h = q?.r.H ?? (cafe ? 2.62 : 3.2)
    if (whole) floor = centre.y
    const inside = whole || (fit ? n > 0 : !!q)
    // lit: a room we know to be brighter than most of its kind
    const lit = q?.r.lit || 1, strength = (whole ? 1 : inside ? .4 + .42*dark : .24 + .6*dark) * lit
    const sun = (1-dark) * (bar ? .4 : 2.06) * lit
    if (cafe) {
      // Top Shop has a glazed return and side hatch beside the pastry case.
      area(window,point(3.95,1.4,-.63),3.42,1.56,'#fff4dc',.14+sun*1.66,0,T+Math.PI/2)
      area(counter,point(1.91,1.71,.4),1.51,.59,'#ffebc2',4.65*strength,-Math.PI/2)
    } else {
      area(window,point(0,h*.49,d*.49),w*.87,h*.8,bar ? '#ffbd85' : '#d5e9ff',.15+sun,0)
      area(counter,point(0,h-.35,-d*.24),w*.72,Math.min(2.1,d*.2),lamp,(bar ? 1.45 : 1.04)*strength,-Math.PI/2)
    }
    lamps.forEach((l,i) => {
      const p = fit ? fit.spot(...fit.lamps[i]) : point((i-.5)*w*.48,Math.min(3,h-.63),d*.09)
      const power = cafe ? 2.15+dark*2.4 : bar ? 2.1+dark*1.74 : 2.8+dark*3.25
      bulb(l,p,lamp,power*strength,cafe ? 6.3 : 10)
    })
  }
  function reflect(distance, whole) {
    const mode = air.film.quality, high = mode === 'high'
    const U = air.mirror
    let height = floor, fade = 1
    if (!whole && pools.length && distance < 147) {
      frustum.setFromProjectionMatrix(vp.multiplyMatrices(cam.projectionMatrix,cam.matrixWorldInverse))
      let nearest = Infinity
      for (const b of pools) {
        if (b.min.y >= cam.position.y || !frustum.intersectsBox(b)) continue
        const d = b.distanceToPoint(cam.position)
        if (d < nearest) { height = b.min.y; nearest = d }
      }
      fade = 1-smoothstep(nearest,73,135)
    }
    if (mode === 'smooth' || height == null || fade === 0 || cam.position.y < height+.06) {
      bounce(null); U.reflectivityFade.value = 0; count = 0
      return
    }
    U.reflectivityFade.value = fade
    // The matrix belongs to the reflected frame. Retaining it reprojects
    // the last image as the eye moves between refreshes in Auto.
    if (!high && height === mirrorHeight && count && count++ < 3 &&
        lastEye.distanceToSquared(cam.position) < .08 && lastDir.angleTo(cam.quaternion) < .026) return
    count = 1; mirrorHeight = height
    lastEye.copy(cam.position); lastDir.copy(cam.quaternion)
    const update = rd.shadowMap.needsUpdate
    rd.shadowMap.needsUpdate = false
    scene.traverseVisible(o => {
      if (!o.isMesh || o.isSkinnedMesh) return
      const g = o.geometry, a = g.attributes
      if (a.hub || (a.sway && (whole || !high)) ||
          (a.tintA && g.boundingSphere?.radius < (high ? .18 : .48)) ||
          (whole && (a.profile || a.mid || a.uv && a.color && !a.mat))) {
        omit.push(o)
        o.visible = false
      }
    })
    try {
      bounce(height, Math.floor((high ? 960 : 480)*Math.min(1,cam.aspect)))
    } finally {
      for (const o of omit) o.visible = true
      omit.length = 0
      rd.shadowMap.needsUpdate = update
    }
  }
  return {
    reset() { last = undefined; count = 0 },
    render(q, whole, distance, n) {
      light(q, whole, n, night.value)
      glass(whole ? q : null, air.film.quality)
      reflect(distance, whole)
    },
  }
}
