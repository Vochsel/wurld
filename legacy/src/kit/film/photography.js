// Sky and mirror shared by the viewport and the offline camera. Distances in metres.
import * as THREE from 'three'
import { floorLighting } from './contact.js'
import { RectAreaLightUniformsLib } from 'three/examples/jsm/lights/RectAreaLightUniformsLib.js'

const V = (x, y, z) => new THREE.Vector3(x, y, z)
const skyShader = /* glsl */ `
  uniform vec3 towards;
  uniform float dark, cloudCover, evening, rain;
  uniform vec2 drift;
  varying vec3 ray;
  float rnd(vec2 p) {
    vec3 p3 = fract(p.xyx * .1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
  }
  float noise2(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    f = f*f*(3.-2.*f);
    return mix(mix(rnd(i),rnd(i+vec2(1.,0.)), f.x),mix(rnd(i+vec2(0.,1.)),rnd(i+1.), f.x), f.y);
  }
  float skyNoise(vec2 p) {
    float sum = 0., weight = .52;
    float footprint = max(length(dFdx(p)),length(dFdy(p)));
    for(int i=0;i<6;i++) {
      sum += mix(noise2(p),.5,smoothstep(.36,1.25,footprint))*weight;
      footprint *= 2.068;
      p = mat2(1.7,1.17,-1.17,1.7)*p + 1.2;
      weight *= .5;
    }
    return sum;
  }
  void main() {
    vec3 dir = normalize(ray);
    float h = max(0.,dir.y), sun = max(0., dot(dir,towards));
    vec3 rim = mix(vec3(.76,.91,1.05), vec3(1.25,.79,.49), evening);
    vec3 zenith = mix(vec3(.075,.29,.68),vec3(.12,.24,.50),evening);
    vec3 sky = mix(rim,zenith,1.-exp(-h*3.7));
    sky += vec3(1.,.78,.5)*(pow(sun,8.)*.36+pow(sun,85.)*1.2+pow(sun,1200.)*4.);
    sky = mix(sky,vec3(.78,.84,.92),cloudCover*.4);
    vec3 after = mix(vec3(.088,.061,.102),vec3(.003,.012,.044),1.-exp(-h*8.));
    after += vec3(.025,.041,.088)*pow(sun,6.);
    sky = mix(sky,after,dark);
    if(h>.002) {
      // Project onto a high cloud deck. Offset is integrated wind travel
      // in metres, shared with moving shadows and independent of camera zoom.
      vec2 p = (dir.xz/(h+.041)-drift/3650.)*vec2(1.86,2.56) + vec2(0.,3.);

      float s = skyNoise(p + .9*skyNoise(p*.47));
      float a = smoothstep(.635-cloudCover*.254,.784-cloudCover*.191,s);
      float deck = smoothstep(.71,.99,cloudCover);
      a = mix(a, .882+.118*a, deck);
      float b = smoothstep(.49,.8,skyNoise(p*vec2(.27,1.6)));
      vec3 mist = mix(vec3(.82,.90,.99)+vec3(.85,.78,.69)*s,vec3(.095,.113,.18),dark);
      vec3 base = mix(vec3(.34,.414,.51),vec3(.059,.068,.095),dark);
      mist = mix(mist,base*(.76+s*.36),clamp(rain*.75+deck*.28+.18*(1.-s),0.,1.));
      mist += vec3(.22,.12,.063)*evening*(1.-dark)*pow(sun,3.);
      sky = mix(sky,mist,min(1.,a*.884+b*.21)*smoothstep(.006,.163,h));
      sky = mix(sky,base*(.91+.27*s),rain*.51);
      sky += vec3(19.,16.,12.)*smoothstep(.999976,.999992,sun)*(1.-a)*(1.-dark);
    }
    gl_FragColor=vec4(sky,1.);
  }`

export function dome(scene, keep, air) {
  const U = { towards: { value: V(0, 1, 0) }, dark: { value: 0 }, evening: { value: 0 }, cloudCover: { value: 0 }, drift: air.drift || { value: new THREE.Vector2() }, rain: air.rain || { value: 0 } }
  const sky = new THREE.Mesh(
    keep(new THREE.SphereGeometry(1, 48, 24)),
    keep(
      new THREE.ShaderMaterial({
        side: THREE.BackSide,
        uniforms: U,
        depthWrite: false,
        vertexShader:
          'varying vec3 ray; void main(){ ray=position; gl_Position=(projectionMatrix*vec4(mat3(viewMatrix)*position,1.)).xyww; }',
        fragmentShader: skyShader,
      })
    )
  )
  sky.frustumCulled = false
  sky.renderOrder = 9
  scene.add(sky)
  return {
    sky,
    size() {},
    set(_, sun) {
      U.towards.value.copy(sun)
      U.evening.value = 1 - THREE.MathUtils.smoothstep(sun.y, 0.02, 0.46)
    },
    weather(dark, cloud) {
      U.dark.value = dark
      U.cloudCover.value = cloud
    },
  }
}

// A planar reflection in linear light. Clip at the actual waterline or finished
// floor, so submerged walls, other storeys and the reflector itself cannot leak in.
export function mirror(keep, rd, scene, cam, air) {
  const rt = keep(
    new THREE.WebGLRenderTarget(1, 1, {
      type: THREE.HalfFloatType,
      generateMipmaps: true,
      minFilter: THREE.LinearMipmapLinearFilter,
    })
  )
  const other = new THREE.PerspectiveCamera(),
    up = V(0, 1, 0),
    plane = new THREE.Plane()
  const dir = V(),
    p = new THREE.Vector4(),
    q = new THREE.Vector4()
  const U = air.mirror
  return (height, limit = 1536) => {
    U.reflection.value = null
    U.waterline.value = -1e5
    if (height == null || cam.position.y <= height + 0.05) return
    const width = Math.max(1, Math.min(limit, Math.floor(rd.domElement.width * 0.7)))
    rt.setSize(width, Math.max(1, Math.round(width / cam.aspect)))
    other.position.copy(cam.position)
    other.position.y = 2 * height - cam.position.y
    other.up.setFromMatrixColumn(cam.matrixWorld, 1).reflect(up)
    other.lookAt(cam.getWorldDirection(dir).reflect(up).add(other.position))
    other.updateMatrixWorld()
    other.projectionMatrix.copy(cam.projectionMatrix)
    U.projectMirror.value.multiplyMatrices(cam.projectionMatrix, other.matrixWorldInverse)
    plane.set(up, -height - 0.012).applyMatrix4(other.matrixWorldInverse)
    p.set(...plane.normal.toArray(), plane.constant)
    const e = other.projectionMatrix.elements
    q.set(Math.sign(p.x) / e[0], Math.sign(p.y) / e[5], -1, (1 + e[10]) / e[14])
    p.multiplyScalar(2 / p.dot(q))
    e[2] = p.x
    e[6] = p.y
    e[10] = p.z + 1
    e[14] = p.w
    other.projectionMatrixInverse.copy(other.projectionMatrix).invert()
    const prev = rd.getRenderTarget()
    try {
      rd.setRenderTarget(rt)
      rd.render(scene, other)
    } finally {
      rd.setRenderTarget(prev)
    }
    U.reflection.value = rt.texture
    U.waterline.value = height
  }
}

export const reflectionUniforms = () => ({
  floorLight: { value: null },
  floorOrigin: { value: new THREE.Vector4(0, 0, 0, 0) },
  floorBasis: { value: new THREE.Vector4() },
  reflection: { value: null },
  reflectivityFade: { value: 0 },
  waterline: { value: -1e5 },
  projectMirror: { value: new THREE.Matrix4() },
})

export function photography({ rd, scene, cam, keep, air, night, fit, suit, G }) {
  RectAreaLightUniformsLib.init()
  const bounce = mirror(keep, rd, scene, cam, air)
  const emitters = Array.from({ length: 4 }, () => new THREE.RectAreaLight(0xffffff, 0))
  scene.add(...emitters)
  // Re-use the room's point lights for practicals. Keep the count fixed between shots.
  const bulbs = []
  scene.traverse((o) => {
    if (o.isPointLight) bulbs.push(o)
  })
  const contacts = floorLighting(keep, air.mirror, G)
  const probes = new WeakMap(),
    capture = keep(new THREE.PMREMGenerator(rd))
  let current,
    floor,
    daylight = 0,
    skyLight,
    currentWhole
  // A low resolution, prefiltered cube of the actual room supplies indirect
  // colour and catches highlights on metal, glass and polished furniture.
  function environment(room, position) {
    if (!skyLight) skyLight = scene.environment
    scene.environment = skyLight
    if (!room) return
    if (!probes.has(room)) {
      air.mirror.reflection.value = null
      air.mirror.waterline.value = -1e5
      const image = keep(capture.fromScene(scene, 0, 0.26, 65, { size: 128, position }))
      probes.set(room, image.texture)
    }
    scene.environment = probes.get(room)
  }
  function light(room, whole) {
    const r = room?.r,
      d = night.value
    if (current === room && daylight === d && currentWhole === whole) return
    currentWhole = whole
    current = room
    daylight = d
    floor = null
    for (const l of [...emitters, ...bulbs]) l.intensity = 0
    contacts(room)
    if (!whole) {
      environment(null)
      const pool = r?.hut
      if (pool) {
        const [u, v, a] = pool
        const T = (r.turn * Math.PI) / 180
        const centre = V(u, 0, -v)
          .applyAxisAngle(V(0, 1, 0), T)
          .add(room.aim)
        centre.y = G + room.y
        const t = T + a
        const front = (x, y, z) =>
          V(x, y, z)
            .applyAxisAngle(V(0, 1, 0), t)
            .add(centre)
        // The shelf lights face out. A filtered strip above the counter faces down.
        for (const [i, y, z, angle, w, h, power] of [
          [0, 1.61, -0.9, Math.PI, 5.23, 0.85, 2.4],
          [1, 2.28, 1.29, -Math.PI / 2, 5.9, 0.34, 4.5],
          [2, 1.98, 2.22, 0, 6.72, 1.41, 1.07],
        ]) {
          const l = emitters[i]
          l.position.copy(front(0, y, z))
          l.quaternion.setFromEuler(new THREE.Euler(angle, t, 0, 'YXZ'))
          l.color.set(i === 2 ? '#ffe9c7' : '#ffc782')
          l.width = w
          l.height = h
          l.intensity = power
        }
        bulbs.forEach((l, i) => {
          l.position.copy(l.parent.worldToLocal(front((i - 0.5) * 3.6, 1.967, 1)))
          l.color.set('#ffcb88')
          l.intensity = 0.41
          l.distance = 3.4
          l.decay = 2
        })
      } else if (suit?.pools.some(([, h]) => h > 100)) {
        // Pool uplight on the bronze arch.
        const R = (26 * Math.PI) / 180
        const p = (x, y, z) =>
          V(x, y, z)
            .applyAxisAngle(V(0, 1, 0), R)
            .add(V(-4.9, G + 118.1, 1.2))
        bulbs.forEach((l, i) => {
          l.position.copy(l.parent.worldToLocal(p(-13.5 + (i - 0.5) * 8, 2.33, 4.14)))
          l.color.set('#ff9d49')
          l.intensity = 23
          l.distance = 14
          l.decay = 1.91
        })
        for (const [i, x, w, color] of [
          [0, 4, 23, '#60d6e8'],
          [1, -13, 7, '#ffc582'],
        ]) {
          const l = emitters[i]
          l.position.copy(p(x, 0.73, 5.2))
          l.quaternion.setFromEuler(new THREE.Euler(Math.PI / 2, R, 0, 'YXZ'))
          l.color.set(color)
          l.width = w
          l.height = 3.75
          l.intensity = i ? 1.87 : 0.79
        }
      }
      return
    }
    const cafe = !!fit,
      bar = r?.type === 'marble',
      reception = r?.type === 'lobby'
    const w = r?.w || 8,
      depth = r?.d || 7,
      h = r?.H || 3
    const T = cafe ? fit.rot : (r.turn * Math.PI) / 180
    const centre = cafe ? fit.near[0].clone() : room.aim.clone()
    centre.y = floor = G + (cafe ? fit.floor : room.y + 0.03)
    const pos = (x, y, z) =>
      V(x, y, z)
        .applyAxisAngle(V(0, 1, 0), T)
        .add(centre)
    function area(i, x, y, z, a, b, colour, power, direction) {
      const l = emitters[i]
      l.position.copy(pos(x, y, z))
      l.quaternion.setFromEuler(new THREE.Euler(direction, T, 0, 'YXZ'))
      l.width = a
      l.height = b
      l.color.set(colour)
      l.intensity = power
    }
    // Window bounce, back bar or desk light, two soft strips above the tables.
    area(
      0,
      0,
      h * 0.5,
      depth * 0.49,
      w * 0.92,
      h * 0.8,
      bar ? '#ffa664' : d > 0.5 ? '#9cbdfd' : '#d1e9ff',
      bar ? 0.48 : 0.24 + (1 - d) * 2.5,
      0
    )
    area(1, 0, 1.69, -depth * 0.5 + 0.45, w * 0.7, reception ? 1.6 : 1.05, '#ffcb87', bar ? 2.1 : reception ? 0.96 : 1.35, Math.PI)
    area(2, 0, h - 0.32, -depth * 0.27, w * 0.78, 1.25, '#ffd59a', bar ? 1.3 : 1.42, -Math.PI / 2)
    area(3, 0, h - 0.32, depth * 0.22, w * 0.76, 1.6, '#ffe2b8', bar ? 0.44 : 1.15, -Math.PI / 2)
    bulbs.forEach((l, i) => {
      l.position.copy(l.parent.worldToLocal(pos((i - 0.5) * w * 0.45, h - (bar ? 0.68 : 1.02), bar ? -depth * 0.24 : -0.27)))
      l.color.set(bar ? '#ffb365' : '#ffcf98')
      l.intensity = bar ? 1.24 : 1.24 + 1.83 * d
      l.distance = 8
      l.decay = 2
    })
    if (cafe) {
      area(1, 2.29, 1.71, 1.12, 1.21, 0.44, '#fff0d2', 3.85, -Math.PI / 2)
      area(2, 3.61, 1.45, -0.47, 2.8, 1.31, '#fdf4dc', 3.22, 0)
      emitters[2].quaternion.setFromEuler(new THREE.Euler(0, T + Math.PI / 2, 0, 'YXZ'))
    }
    if (r?.windowInset) {
      // Pool of light on the window table under its own pendant.
      area(3, 6.3, 1.97, 6, 0.57, 0.53, '#ffdb9e', 15, -Math.PI / 2)
    }
    environment(room, pos(0, 1.62, 0.34))
  }
  return {
    reset() {
      current = undefined
    },
    render(room, whole, distance) {
      light(room || fit, whole)
      // Select the basin nearest to the camera in height, including rooftop pools.
      let h = floor
      const strength = whole ? 1 : 1 - THREE.MathUtils.smoothstep(distance, 105, 158)
      air.mirror.reflectivityFade.value = strength
      if (!whole && strength > 0) {
        for (const [, y] of suit?.pools || []) if (G + y < cam.position.y && (h == null || h < G + y)) h = G + y
      }
      bounce(h)
    },
  }
}
