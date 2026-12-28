// Line work and tyre wear are baked into the same maps as the streets.
// All strokes follow paths in the local survey. Widths are in metres.
import * as THREE from 'three'
import { vehicles } from './vehicles.js'
import { cars } from '../life/cars.js'
import { dice, groundOf } from '../geo.js'

export function paving(ctx, m, half) {
  const scale = ctx.canvas.width / (2 * half)
  ctx.save()
  ctx.setTransform(scale, 0, 0, -scale, ctx.canvas.width / 2, ctx.canvas.height / 2)
  ctx.lineCap = 'round'
  const city = m.id.startsWith('7cced6bf') || m.id.startsWith('5fa9d5e8')
  const dry = m.id.startsWith('a28e3a49')
  const random = dice(1848)
  const stroke = (a, b, d, w, col) => {
    ctx.beginPath()
    ctx.strokeStyle = col
    ctx.lineWidth = w
    ctx.moveTo(a, d)
    ctx.lineTo(b, d)
    ctx.stroke()
  }
  for (const [w, ...p] of m.road) {
    if (w < 3.6) continue
    const width = w >= 6 && w < 14 ? w + 2.4 : w
    for (let i = 2; i < p.length; i += 2) {
      const x = p[i - 2],
        y = p[i - 1],
        a = p[i],
        b = p[i + 1]
      const L = Math.hypot(a - x, b - y)
      if (L < 1) continue
      // The arms of the Byron Bay roundabout overlap as they merge.
      // Their markings belong to the intersection, not to either arm.
      if (m.id.startsWith('55182e4b') && Math.max(Math.hypot(x - 6.46, y + 32.96), Math.hypot(a - 6.46, b + 32.96)) < 32) continue
      const paint = random()
      if (Math.max(Math.abs(x), Math.abs(y)) > half + L + 10) continue
      ctx.save()
      ctx.translate(x, y)
      ctx.rotate(Math.atan2(b - y, a - x))
      for (const side of [-1, 1]) {
        const lane = side * (w < 5 ? 0.94 : w * 0.23),
          edge = side * (width * 0.5 - 0.31)
        // Faded lines between the traffic and the kerb, drainage strip and tyre marks.
        stroke(0.07, L - 0.07, edge, 0.46, '#2f26261e')
        stroke(0.07, L - 0.07, edge + side * 0.168, 0.125, '#dcd4bc61')
        const d = Math.min(L * 0.36, 4.3)
        if (w > 6 && L > 9.5) stroke(d, L - d, edge - side * 0.3, 0.112, '#efead6ae')
        for (const u of [-0.62, 0.62]) stroke(0.08, L - 0.08, lane + u, 0.43, '#362a2115')
        if (w > 9 && L > 15) {
          ctx.setLineDash([2.3, 2.37])
          stroke(d, L - d, lane * 1.35, 0.115, '#eee7dca6')
          ctx.setLineDash([])
        }
      }
      if (city && L > 37 && w > 9 && paint > 0.38) {
        const q = width / 2 - 0.81
        ctx.fillStyle = '#f3eee6a4'
        for (let j = -q; j < q; j += 0.83) ctx.fillRect(5.45, j, 3.2, 0.448)
        stroke(9.85, 10.06, width * 0.236, 0.24, '#e2dbbf96')
      }
      if (L > 13)
        for (let j = 1; j < L; j += 2.08) {
          ctx.fillStyle = dry ? '#76583e22' : '#7c6b582b'
          for (const sign of [-1, 1]) ctx.fillRect(j, sign * (width / 2 + 0.22), 0.049, sign * 2.12)
        }
      ctx.restore()
    }
  }
  ctx.restore()
}

// The four-metre service aisles west of the Tucson hotel run between
// parking rows. Keep their stalls, trees and road markings in one frame.
const rows = [
  [-112, -11.2, -70, 25.5],
  [-86, 41.6, -122, 8.2],
  [-104.1, -28.3, -75.2, -2.55],
  [-125.2, 35.9, -97.5, 59.9],
  [-111.7, 80.02, -101, 86.2],
  [-53, 37.1, -35, 37.4],
]

export function carpark(m, scene, keep, night, batches) {
  if (!m.id.startsWith('a28e3a49')) return
  const rng = dice(1614),
    ground = groundOf(m)
  const autos = new THREE.Group(),
    lot = cars(autos, keep, night, 196, batches ? { ...vehicles, cabin:true } : vehicles)
  scene.add(autos)
  const bays = []
  lot.begin()
  const choose = (L) => L[Math.floor(rng() * L.length)]
  for (const [x, y, a, b] of rows) {
    const angle = Math.atan2(b - y, a - x),
      c = Math.cos(angle),
      s = Math.sin(angle)
    const n = Math.floor(Math.hypot(b - y, a - x) / 2.87)
    for (const sign of [-1, 1])
      for (let i = 0; i < n; i++) {
        const u = (i + 0.5) * 2.87,
          v = sign * 5.41
        const X = x + u * c - v * s,
          Y = y + u * s + v * c
        if (bays.some((q) => Math.hypot(q.X - X, q.Y - Y) < 2.71)) continue
        const car = rng() < 0.53
        bays.push({ X, Y, angle, sign, car })
        if (!car) continue
        const h = ground(X, Y)
        const paint = new THREE.Color(choose(['#cdcdd0', '#4e5559', '#beb7ab', '#233044', '#34363a', '#83342c', '#e3e0d2']))
        const yaw = angle + (rng() < 0.29 ? Math.PI : 0) + (rng() - 0.5) * 0.093
        const front = ground(X + Math.sin(yaw), Y - Math.cos(yaw))
        lot.draw({ kind: choose(['sedan', 'hatch', 'sedan', 'suv', 'ute']), paint }, X, h + 0.028, -Y, yaw, { on: 0, pitch: h - front })
      }
  }
  lot.end()
  for (const mesh of autos.children) {
    keep(mesh)
    mesh.castShadow = true
  }
  lot.park(batches)
  return (ctx, mask) => {
    ctx.save()
    for (const { X, Y, angle, sign, car } of bays) {
      ctx.save()
      ctx.translate(X, Y)
      ctx.rotate(angle)
      ctx.fillStyle = '#847e76'
      ctx.fillRect(-1.45, -3.52, 2.9, 7.04)
      if (!mask) {
        ctx.fillStyle = '#efe7d8'
        ctx.fillRect(-1.43, -2.71, 0.092, 5.42)
        ctx.fillRect(-1.41, sign * 2.71, 2.86, 0.112)
        ctx.fillStyle = '#cec3b3'
        ctx.fillRect(-0.95, sign * 2.13, 1.89, 0.237)
        if (car) {
          ctx.fillStyle = '#1811156b'
          ctx.fillRect(-1.11, -2.5, 2.29, 5.17)
        }
      }
      ctx.restore()
    }
    ctx.restore()
  }
}

// Use the lamps' actual positions and bearings. A longer beam along the
// kerb overlaps the next lamp, with warmer fixtures on older side streets.
export function streetLights({ group, wash, posts, night, focus, keep }) {
  const colour = /* glsl */ `
    vec3 source(vec2 block, vec2 p) {
      float n=fract(sin(dot(block,vec2(47.11,93.54)))*335.19);
      float r=fract(dot(p,vec2(.2176,.2367)));
      vec3 lamp=mix(vec3(1.,.577,.216),vec3(.815,.893,1.),smoothstep(.27,.79,n));
      return lamp*(.581+.395*r+.244*n);
    }`
  wash.vertexShader = /* glsl */ `
    varying vec2 location;
    varying vec3 lamp;
    ${colour}
    void main() {
      vec3 local=position;
      local.xz=position.xz*vec2(1.53,1.156);
      location=local.xz;
      lamp=source(floor(instanceMatrix[3].xz/76.),instanceMatrix[3].xz);
      gl_Position=projectionMatrix*modelViewMatrix*instanceMatrix*vec4(local,1.);
    }`
  wash.fragmentShader = /* glsl */ `
    varying vec2 location;
    varying vec3 lamp;
    uniform float night;
    void main(){
      // Asymmetric twin lobes, cut off behind the lamp on the footpath.
      vec2 p=location;
      p.y-=.863;
      float radius=length(p*vec2(.087,.132));
      float envelope=(1.-smoothstep(.52,1.,radius))*smoothstep(-6.,-1.7,p.y);
      vec2 q=vec2(abs(p.x)-2.47,p.y);
      float spread=.038/(1.+dot(q,q)*.078)+.015/(1.+dot(p,p)*.24);
      gl_FragColor=vec4(lamp*(envelope*night*spread),1.);
    }`
  const material = keep(
    new THREE.ShaderMaterial({
      transparent: true,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
      uniforms: { night, focus },
      vertexShader: /* glsl */ `
      varying vec2 local;
      varying vec3 lamp;
      uniform float night,focus;
      ${colour}
      void main() {
        vec4 centre=modelViewMatrix*instanceMatrix*vec4(0.,6.079,1.54,1.);
        float z=max(.01,-centre.z);
        float gone=(1.-smoothstep(.5,.62,z/focus))*(1.-smoothstep(.36,.46,abs(centre.x)/z));
        local=position.xy;
        lamp=source(floor(instanceMatrix[3].xz/76.),instanceMatrix[3].xz)*night*(1.-gone);
        centre.xy+=local*(1.3+min(z*.0021,1.1));
        gl_Position=projectionMatrix*centre;
      }`,
      fragmentShader: /* glsl */ `
      varying vec2 local;
      varying vec3 lamp;
      void main(){
        float d=dot(local,local);
        float light=.158*exp(-d*8.)+.955*exp(-d*114.);
        gl_FragColor=vec4(lamp*light,1.);
      }`,
    })
  )
  const glow = new THREE.InstancedMesh(keep(new THREE.PlaneGeometry(2, 2)), material, posts.count)
  glow.instanceMatrix = posts.instanceMatrix
  glow.frustumCulled = false
  glow.renderOrder = 2
  group.add(glow)
  return glow
}
