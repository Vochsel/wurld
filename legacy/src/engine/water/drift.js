// Tracers follow the very same velocity field that carries the wave state.
// Integrate once, then sample by simulation time so retakes and still frames
// repeat exactly. The turn of each bank changes the channel coordinates.
import * as THREE from 'three'
import { clamp, dice, lerp, NOISE, soft, CLOUDSHADE } from '../shared.js'
import { RAY_SHADOW } from '../post.js'
import { fallenLeaf } from '../plants/floor.js'

function velocity(field, s, d) {
  const { data, width, dx, ds, rows, length, half } = field
  const x = (d + half) / dx,
    z = s / ds
  const i = Math.floor(x),
    j = Math.floor(z)
  if (i < 0 || j < 0 || i >= width - 1 || j >= length - 1) return
  const a = x - i,
    b = z - j
  const sample = (k) => {
    const m = 4 * (j * width + i) + k,
      n = m + 4 * width
    return lerp(lerp(data[m], data[m + 4], a), lerp(data[n], data[n + 4], a), b)
  }
  if (sample(2) < 0.039) return
  const r = rows[j],
    q = rows[j + 1]
  let tx = lerp(r.tx, q.tx, b),
    tz = lerp(r.tz, q.tz, b)
  const len = Math.hypot(tx, tz) || 1
  tx /= len
  tz /= len
  const X = sample(0),
    Z = sample(1)
  const arc = clamp(1 - (d * (r.tx * q.tz - r.tz * q.tx)) / ds, 0.38, 1.91)
  const along = (X * tx + Z * tz) / arc
  // Half the curl of the bilinearly interpolated velocity gives the spin
  // of a small floating object. It reverses on the opposite side of a wake.
  const m = 4 * (j * width + i),
    n = m + 4 * width
  const cross = (k) => lerp(data[m + 4 + k] - data[m + k], data[n + 4 + k] - data[n + k], b) / dx
  const tangent = (k) => lerp(data[n + k] - data[m + k], data[n + 4 + k] - data[m + 4 + k], a) / (ds * arc)
  const spin = 0.5 * (tx * (cross(0) - tangent(1)) + tz * (cross(1) + tangent(0)))
  return {
    x: lerp(r.x, q.x, b) - tz * d,
    z: lerp(r.z, q.z, b) + tx * d,
    y: lerp(r.y, q.y, b),
    along,
    across: Z * tx - X * tz,
    spin,
  }
}

const dt = 0.169
export function tracePath(field, station, offset, seconds = 30) {
  const steps = []
  let s = station,
    d = offset,
    turn = 0
  for (let i = 0; i * dt < seconds; i++) {
    const p = velocity(field, s, d)
    if (!p || Math.abs(p.along) < 0.002) break
    steps.push([p.x, p.y, p.z, turn])
    const q = velocity(field, s + p.along * 0.5 * dt, d + p.across * 0.5 * dt)
    if (!q) break
    s += q.along * dt
    d += q.across * dt
    turn += clamp(q.spin, -1.89, 1.89) * dt
  }
  return steps
}

export function driftPaths(fields, seed = 1) {
  const r = dice(38187 + seed)
  const chips = dice(89074 + seed)
  const paths = []
  for (const field of fields) {
    const gap = field.c.main ? 3.8 : 4.47
    for (let s = 0.41; s < field.span; s += gap * (0.59 + 0.82 * r())) {
      const offset = field.c.w * 1.32 * (r() - 0.5)
      const steps = tracePath(field, s, offset, 27 + r() * 19)
      if (steps.length < 40) continue
      const length = 0.072 + r() * 0.082
      const colour = new THREE.Color('#72401c').lerp(new THREE.Color('#b88536'), r() ** 2)
      if (r() < 0.25) colour.lerp(new THREE.Color('#81913a'), 0.78)
      paths.push({
        steps,
        length,
        width: length * (0.89 + 1.24 * r()),
        colour,
        spin: 0.79 + 0.46 * r(),
        angle: 6.283 * r(),
        phase: r(),
      })
      if (chips() < 0.81) {
        const piece = 0.019 + 0.034 * chips()
        paths.push({
          steps,
          length: piece,
          width: piece * (1.1 + 1.9 * chips()),
          colour: colour.clone().lerp(new THREE.Color('#a98550'), chips()),
          spin: 0.94 + 0.14 * chips(),
          angle: 6.283 * chips(),
          phase: chips(),
        })
      }
    }
  }
  return paths
}

export function leafDrift(paths, uniforms, sampling) {
  const mt = new THREE.ShaderMaterial({
    side: THREE.DoubleSide,
    uniforms,
    vertexColors: true,
    vertexShader: `
      ${sampling}
      varying vec3 vTone;
      void main(){
        vec4 p=instanceMatrix*vec4(position,1.);
        vec2 water=localUV(p.xz);
        p.y+=window(water)*waveHeight(water);
        vW=p.xyz;vChannel=uv;
        vTone=color*instanceColor;
        gl_Position=projectionMatrix*viewMatrix*p;
      }`,
    fragmentShader: `
      ${sampling}
      varying vec3 vTone;
      uniform vec3 uSun,uSunCol,uWind;
      uniform float uTime,uCloudy,uCeilSpan;
      uniform sampler2D tPano,uCeil;
      ${NOISE}${CLOUDSHADE}${RAY_SHADOW}
      void main(){
        vec3 n=normalize(cross(dFdx(vW),dFdy(vW)));
        if(n.y<0.)n=-n;
        vec3 eye=normalize(cameraPosition-vW);
        float rib=1.-smoothstep(.015,.1+fwidth(vChannel.x),abs(vChannel.x));
        float lit=hillShade(vW)*cloudShade(vW)*sunRay(vW,vec2(0.));
        vec3 sky=textureLod(tPano,vec2(.5,.82),5.).rgb;
        float gloss=pow(max(0.,dot(n,normalize(eye+uSun))),73.)*.051;
        float side=abs(vChannel.x);
        float vein=1.-smoothstep(.02,.079+fwidth(vChannel.y),abs(fract(vChannel.y*11.-side*.81)-.5));
        vec3 base=vTone*(.56+.41*vnoise(vChannel*vec2(4.,11.))+.26*rib+.16*vein);
        base*=1.-.38*smoothstep(.76,1.,side);
        gl_FragColor=vec4(base*(sky*.73+lit*uSunCol*max(0.,dot(n,uSun))*.31)+uSunCol*lit*gloss,1.);
      }`,
  })
  const mesh = new THREE.InstancedMesh(fallenLeaf(true), mt, Math.max(1, paths.length))
  mesh.frustumCulled = false
  mesh.renderOrder = 2
  mesh.count = 0
  mesh.visible = false
  mesh.name = 'Current tracers'
  mesh.instanceMatrix.setUsage(THREE.DynamicDrawUsage)
  const m = new THREE.Matrix4(),
    scale = new THREE.Vector3()
  function move(seconds, cam) {
    mesh.count = 0
    for (const { steps, angle, spin, phase, colour, length, width } of paths) {
      const n = steps.length - 1
      const index = (((seconds / dt + phase * n) % n) + n) % n
      const i = Math.floor(index),
        k = index - i
      const a = steps[i],
        b = steps[i + 1]
      const x = lerp(a[0], b[0], k),
        y = lerp(a[1], b[1], k),
        z = lerp(a[2], b[2], k)
      const dist = cam.position.distanceToSquared(scale.set(x, y, z))
      if (dist > 32 * 32) continue
      const part = soft(0, 11, Math.min(index, n - index)) * (1 - soft(18 * 18, 32 * 32, dist))
      if (part < 0.1) continue
      m.makeRotationY(angle + lerp(a[3], b[3], k) * spin)
      scale.set(length, 0.32 * length, width).multiplyScalar(part)
      m.scale(scale).setPosition(x, y + 0.003, z)
      mesh.setMatrixAt(mesh.count, m)
      mesh.setColorAt(mesh.count++, colour)
    }
    mesh.visible = mesh.count > 0
    if (mesh.visible)
      for (const a of [mesh.instanceMatrix, mesh.instanceColor]) {
        a.clearUpdateRanges()
        a.addUpdateRange(0, mesh.count * a.itemSize)
        a.needsUpdate = true
      }
  }
  return { mesh, move }
}
