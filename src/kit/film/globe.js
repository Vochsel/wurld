// The travelling globe. Longitudes increase eastward around the y axis.
import { noise } from '../clouds.js'
import { aerial } from './aerial.js'
import { approach } from './approach.js'
import { atlas } from './atlas.js'
import { planet } from './planet.js'
import * as THREE from 'three'

const R = Math.PI / 180,
  V3 = (x, y, z) => new THREE.Vector3(x, y, z)
export const spot = (lat, lng, r = 1) =>
  V3(Math.cos(lat * R) * Math.cos(lng * R) * r, Math.sin(lat * R) * r, -Math.cos(lat * R) * Math.sin(lng * R) * r)
export function globe(w, h, ratio) {
  const surveys = new Map(),
    maps = atlas()
  const aerialMap = { value: null },
    reach = { value: 0 }
  let tile
  const rd = new THREE.WebGLRenderer({ antialias: true, alpha: true, powerPreference: 'high-performance' }),
    scene = new THREE.Scene(),
    cam = new THREE.PerspectiveCamera(30, w / h, 0.005, 60),
    sun = V3(0, 0, 1),
    t = { value: 0 },
    U = {
      aerialMap,
      ...maps.uniforms,
      reach,
      sun: { value: sun },
      t,
      weather: { value: noise() },
      eyeKm: { value: new THREE.Vector2() },
      high: { value: 4 },
      localMix: { value: 0 },
      dusk: { value: 0 },
      centre: { value: V3() },
      east: { value: V3() },
      region: { value: new THREE.Vector4() },
      px: { value: 0 },
    }
  rd.setPixelRatio(ratio)
  rd.setSize(w, h)
  scene.background = new THREE.Color(0.004, 0.009, 0.02)
  rd.outputColorSpace = THREE.LinearSRGBColorSpace
  const VERT = `
    varying vec3 vP;
    varying vec3 vDir;
    void main() {
      vec4 mv=modelViewMatrix*vec4(position,1.);
      vDir=(vec4(mv.xyz,0.)*viewMatrix).xyz;
      vP=position;
      gl_Position=projectionMatrix*mv;
    }`
  scene.add(
    new THREE.Mesh(
      new THREE.SphereGeometry(1, 512, 320),
      new THREE.ShaderMaterial({ uniforms: U, vertexShader: VERT, fragmentShader: planet }),
    ),
  )
  scene.add(
    new THREE.Mesh(
      new THREE.SphereGeometry(1.042, 256, 128),
      new THREE.ShaderMaterial({
        side: THREE.BackSide,
        transparent: true,
        depthWrite: false,
        blending: THREE.AdditiveBlending,
        uniforms: { sun: { value: sun } },
        vertexShader: VERT,
        fragmentShader: `
          uniform vec3 sun;
          varying vec3 vDir;
          void main(){
            vec3 d=normalize(vDir);
            vec3 nearest=cameraPosition-dot(cameraPosition,d)*d;
            float b=length(nearest);
            float dSun=dot(nearest,sun);
            float solar=smoothstep(-.36,.46,dSun);
            vec3 colour=mix(vec3(.034,.069,.158),vec3(.245,.53,.87),solar);
            colour+=vec3(.61,.229,.096)*exp(-abs(dSun-.04)*8.);
            float air=.68*exp(-max(.0,b-1.)*226.)+.13*exp(-max(.0,b-1.)*74.);
            gl_FragColor=vec4(colour*air*(1.-smoothstep(1.021,1.041,b)),1.);
          }`,
      }),
    ),
  )
  {
    const P = [],
      K = []
    let s = 11
    const r = () => (s = (s * 16807) % 2147483647) / 2147483647
    for (let i = 0; i < 5900; i++) {
      const y = r() * 2 - 1,
        a = r() * 6.2832,
        q = Math.sqrt(1 - y * y),
        k = 0.05 + 0.67 * r() ** 9
      P.push(q * Math.cos(a) * 40, y * 40, q * Math.sin(a) * 40)
      K.push(k, k * 0.97, k * (0.86 + 0.14 * r()))
    }
    const g = new THREE.BufferGeometry()
    g.setAttribute('position', new THREE.Float32BufferAttribute(P, 3))
    g.setAttribute('color', new THREE.Float32BufferAttribute(K, 3))
    scene.add(new THREE.Points(g, new THREE.PointsMaterial({ size: 1.32 * ratio, sizeAttenuation: false, vertexColors: true })))
  }
  // the way from one venue to the next, drawn as the camera follows it
  const line = new THREE.Mesh(
    new THREE.BufferGeometry(),
    new THREE.ShaderMaterial({
      transparent: true,
      depthWrite: false,
      uniforms: { to: { value: 0 }, ink: { value: 1 }, slim: { value: 1 } },
      vertexShader: `
    uniform float slim, to;
    varying float u, facing;
    void main(){
      u=uv.x;
      // An illuminated leading edge and a fine trailing line.
      float head=1.-smoothstep(.0,.038,abs(u - to));
      float width=slim*(.86+.45*head);
      vec3 p=position-normal*.0032*(1.-width);
      facing=dot(normal,normalize(cameraPosition-p));
      gl_Position=projectionMatrix*modelViewMatrix*vec4(p,1.);
    }`,
      fragmentShader: `
    uniform float to, ink;
    varying float u, facing;
    void main(){
      float edge=1.-smoothstep(to-.013,to,u);
      float trail=.61+.39*smoothstep(to-.53,to,u);
      float core=smoothstep(.72,.949,facing);
      float head=smoothstep(to-.064,to-.008,u);
      vec3 gold=mix(vec3(.544,.202,.014),vec3(1.,.774,.202),core);
      vec3 col=mix(gold,vec3(1.,.97,.811),head*core);
      float a=edge*trail*smoothstep(0.,.022,u)*(.32+.68*core);
      gl_FragColor=vec4(col,ink*a);
    }`,
    }),
  )
  line.frustumCulled = false
  line.visible = false
  scene.add(line)
  const it = {
    survey(m) {
      surveys.set(m.id, m)
    },
    prepare: maps.prepare,
    clouds: approach(rd, w / h),
    canvas: rd.domElement,
    route(a, b) {
      line.visible = !!(a && b)
      if (!line.visible) return
      const A = spot(...a),
        B = spot(...b),
        w = A.angleTo(B)
      if (w < 0.00001) {
        line.visible = false
        return
      }
      const pts = Array.from({ length: 64 }, (_, i) => {
        const k = i / 63,
          s = Math.sin(w),
          p = A.clone()
            .multiplyScalar(Math.sin((1 - k) * w) / s)
            .addScaledVector(B, Math.sin(k * w) / s)
        return p.multiplyScalar(1.004 + 0.11 * w * Math.sin(k * Math.PI) * 0.6)
      })
      line.geometry.dispose()
      line.geometry = new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts), 120, 0.0032, 8)
    },
    // where: the point under the camera; high: how far above the ground, in Earth radii; k: how much of the route is drawn; lean: tilts the view towards the horizon
    draw({ where, high, roll = 0, time, k = 0, ink = 1, sunAt, lean = 0, site, local, night, offset }) {
      maps.use(site)
      t.value = time
      sun.copy(sunAt)
      line.visible = line.geometry.attributes.position != null && ink > 0.001
      line.material.uniforms.to.value = k
      line.material.uniforms.ink.value = ink
      line.material.uniforms.slim.value = Math.min(2.2, high * 0.653)
      const n = where.clone().normalize()
      const east = V3(0, 1, 0).cross(n).normalize(),
        north = n.clone().cross(east)
      cam.position
        .copy(n)
        .multiplyScalar(1 + high)
        .addScaledVector(north, -lean * high)
      cam.up.copy(north).applyAxisAngle(n, roll)
      if (high < 0.025) {
        const key = site.id + '-' + site.night
        if (key !== tile) {
          aerialMap.value?.dispose()
          const model = surveys.get(site.id)
          aerialMap.value = aerial(model, site)
          reach.value = Math.min(2, model.reach / 1000)
          tile = key
        }
      }
      cam.lookAt(n)
      if (offset) cam.setViewOffset(w, h, offset[0], offset[1], w, h)
      else if (cam.view?.enabled) cam.clearViewOffset()
      cam.near = high * 0.2
      cam.updateProjectionMatrix()
      cam.updateMatrixWorld()
      U.high.value = cam.position.length() - 1
      U.px.value = (high * 6371 * 0.536) / h
      U.localMix.value = local
      U.dusk.value = night
      U.centre.value.copy(spot(...site.at))
      U.east.value.set(0, 1, 0).cross(U.centre.value).normalize()
      const siteNorth = U.centre.value.clone().cross(U.east.value)
      U.eyeKm.value.set(cam.position.dot(U.east.value) * 6371, cam.position.dot(siteNorth) * 6371)
      U.region.value.set(site.urban ?? 0.47, site.shore || 0, Number(!!site.desert), Number(!!site.harbour))
      rd.render(scene, cam)
      return rd.domElement
    },
    // where a place shows on the picture, 0 to 1, or null when it's round the back
    at(lat, lng) {
      const p = spot(lat, lng),
        v = cam.position.clone().sub(p)
      const facing = v.normalize().dot(p)
      if (facing <= 0) return null
      p.project(cam)
      return [(p.x + 1) / 2, (1 - p.y) / 2, facing]
    },
  }
  return it
}
