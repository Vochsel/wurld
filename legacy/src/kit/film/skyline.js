// Distant districts beyond the range of the detailed building footprints.
// Cluster a few taller silhouettes along avenues, with roof plant and setbacks.
import * as THREE from 'three'
import { dice } from '../geo.js'

// A separate, cheaper window calculation for the outer kilometre. Mix
// every distant cell down to its expected brightness before it is subpixel.
const tower = /* glsl */ `
  varying vec3 dims, n, world;
  varying vec2 st;
  varying float code;
  uniform float night;
  float roll(vec2 f) {
    vec3 p=fract(vec3(f,floor(code))*.1031);
    p+=dot(p,p.yzx+33.33);
    return fract((p.x+p.y)*p.z);
  }
  float stripe(float d,float r,float w) {
    float x=max(.00001,w);
    return clamp((min(d+.5*x,r)-max(d-.5*x,-r))/x,.0,1.);
  }
  void main() {
    float dist=distance(cameraPosition,world);
    float depth=smoothstep(659.,2640.,dist);
    float style=roll(vec2(14.,17.));
    float tone=roll(vec2(7.,34.));
    float openForWork=roll(vec2(9.,71.));
    float office=step(.42,style);
    float width=abs(n.z)>.5?dims.x:dims.z;
    vec2 q=st*max(vec2(1.),floor(vec2(width/(2.3+1.56*tone-.72*office),dims.y/(2.91+.84*style))+.5));
    vec2 id=floor(q), f=fract(q)-.5, pixel=fwidth(q)+.0001;
    float side=19.*n.x+57.*n.z;
    float fade=smoothstep(.254,.953,max(pixel.x,pixel.y));
    float block=roll(vec2(1.,id.y));
    float bay=roll(vec2(id.x+side,23.7));
    vec2 inset=vec2(.21+.175*tone+.092*office,.266+.144*style);
    if(style>.75) inset=vec2(.479,.255);
    if(style<.15) f.x+=(mod(id.x+id.y,2.)-.5)*.215;
    vec2 pane=clamp(.5+(inset-abs(f))/pixel,0.,1.);
    float window=mix(pane.x*pane.y,4.*inset.x*inset.y,fade);
    float h=roll(id+vec2(side,0.));
    float room=roll(vec2(floor((id.x+side)/(1.+office*3.)),id.y)+7.);
    float occupancy=clamp(.061+.449*openForWork+(block-.5)*(.19+.32*office),.025,.78);
    float tenant=step(1.-occupancy,room)*(.175+.438*h+.54*block);
    float darkCore=1.-step(.926,bay)*office;
    float lights=mix(tenant*window,4.*inset.x*inset.y*occupancy*.595,fade)*darkCore;
    vec3 warm=mix(vec3(1.,.426,.186),vec3(1.,.825,.552),tone);
    vec3 cool=mix(vec3(.432,.716,1.),vec3(.982,.918,.75),tone);
    vec3 bulb=mix(warm,cool,mix(h*.37,.51+.346*block,office));
    vec3 base=mix(vec3(.005,.011,.021),vec3(.041,.033,.047),tone)*(1.-.24*abs(n.z));
    base*=1.-.332*window;
    bool plant=abs(n.y)>.5 || dims.y<12. || width<4.;
    float crown=stripe((1.-st.y)*dims.y-1.64,.34,pixel.y*3.5);
    float rail=stripe(min(st.x,1.-st.x)*width-.7,.162,pixel.x*2.4);
    vec3 trim=mix(vec3(1.,.365,.079),vec3(.093,.492,.876),step(.431,tone));
    float outline=step(.891,style)*crown*.417+step(.963,style)*rail*.203;
    vec3 lit=plant ? vec3(.0) : bulb*lights*(.111+.142*tone)+trim*outline;
    vec3 fog=mix(vec3(.025,.027,.069),vec3(.105,.073,.122),depth);
    vec3 result=mix(base+lit,fog,.146+.711*depth);
    result=mix(vec3(.38,.41,.43)+.21*depth,result,night);
    gl_FragColor=vec4(result,1.);
  }`

export function skyline(m, scene, night, keep) {
  const bangkok = m.id.startsWith('7cced6bf')
  if (!bangkok && !m.id.startsWith('5fa9d5e8')) return
  const random = dice(bangkok ? 73 : 219),
    items = []
  let turn = 0
  const add = (x, z, h, w, d, b = 0) => items.push([x, m.ground + b + h / 2, z, w, h, d, turn])
  const detail = dice(bangkok ? 82231531 : 9620441)
  for (let a = -32; a <= 32; a++)
    for (let b = -32; b <= 32; b++) {
      const x = a * 74 + (random() - 0.5) * 21,
        z = b * 74 + (random() - 0.5) * 22
      const dist = Math.hypot(x, z)
      if (dist < 905 || dist > 2440 || random() < 0.17) continue
      const w = 24 + random() * 39,
        d = 24 + random() * 33
      const angle = Math.atan2(z, x),
        group = 0.4 + 0.33 * Math.sin(angle * 7) + 0.27 * Math.sin(angle * 16)
      const h = 21 + random() ** 2.48 * (89 + 104 * group) + (random() < 0.041 ? 79 : 0)
      // Allow the street grid to turn between neighbourhoods. Keep all
      // sections of a tower in the same frame, including its penthouse.
      turn = (bangkok ? 0.43 : -0.04) + 0.248 * Math.sin(0.012 * x + 0.0041 * z) + 0.097 * Math.cos(0.0067 * z)
      const variant = detail()
      const cap = h > 82 && variant > 0.57 ? h * (0.08 + 0.173 * detail()) : 0
      add(x, z, h - cap, w, d, -6)
      if (cap) {
        add(x, z, cap, w * 0.742, d * 0.819, h - cap - 6)
        if (variant > 0.828) add(x, z, cap * 0.62, w * 0.491, d * 0.412, h - 6)
      } else if (variant < 0.285 && h > 64) {
        add(x + 0.41 * w * Math.cos(turn), z - 0.41 * w * Math.sin(turn), h * 0.751, w * 0.534, d * 0.681, -6)
      }
      add(x, z, 4.5 + random() * 6, w * 0.49, d * 0.65, h - 6)
      if (h > 172) {
        add(x, z, 12 + random() * 27, w * 0.73, d * 0.74, h - 5)
        add(x, z, 36 + random() * 30, 1.1, 1.1, h - 1)
      }
    }
  const mat = keep(
    new THREE.ShaderMaterial({
      uniforms: { night },
      vertexShader: `varying vec3 dims, n, world; varying vec2 st; varying float code;
    void main(){
      vec4 p=instanceMatrix*vec4(position,1.);
      world=p.xyz; dims=vec3(length(instanceMatrix[0].xyz),length(instanceMatrix[1].xyz),length(instanceMatrix[2].xyz));
      n=normal; st=uv; code=float(gl_InstanceID)+.8;
      gl_Position=projectionMatrix*modelViewMatrix*p;
    }`,
      fragmentShader: tower,
    }),
  )
  const o = new THREE.Object3D(),
    group = keep(new THREE.InstancedMesh(keep(new THREE.BoxGeometry()), mat, items.length))
  items.forEach(([x, y, z, w, h, d, rotation], i) => {
    o.position.set(x, y, z)
    o.rotation.y = rotation
    o.scale.set(w, h, d)
    o.updateMatrix()
    group.setMatrixAt(i, o.matrix)
  })
  scene.add(group)
  return group
}

// Street lighting has to read even when the lamp posts are subpixel.
// Mark the real street network, with points of light at intervals down it.
export function boulevard(m, keep) {
  if (!m.id.startsWith('7cced6bf') && !m.id.startsWith('5fa9d5e8')) return
  const random = dice(317),
    S = 3072,
    scale = S / (2 * m.r)
  const c = new OffscreenCanvas(S, S).getContext('2d')
  c.fillStyle = 'black'
  c.fillRect(0, 0, S, S)
  c.setTransform(scale, 0, 0, -scale, S / 2, S / 2)
  c.globalCompositeOperation = 'lighter'
  c.lineCap = c.lineJoin = 'round'
  for (const [w, ...path] of m.road) {
    if (w < 4.5) continue
    const main = w > 7,
      strength = 0.61 + random() * 0.39
    c.beginPath()
    c.moveTo(path[0], path[1])
    for (let i = 2; i < path.length; i += 2) c.lineTo(path[i], path[i + 1])
    for (const [a, b] of [
      [1.53, 0.027],
      [0.79, 0.048],
      [0.24, 0.071],
    ]) {
      c.lineWidth = w * a
      c.strokeStyle = 'rgba(239,119,44,' + strength * b * (main ? 1 : 0.49) + ')'
      c.stroke()
    }
    const cool = random() < 0.42
    let offset = random() * 20
    for (let i = 2; i < path.length; i += 2) {
      const x = path[i - 2],
        y = path[i - 1],
        dx = path[i] - x,
        dy = path[i + 1] - y
      const len = Math.hypot(dx, dy)
      while (offset < len) {
        const side = (random() > 0.5 ? 1 : -1) * w * 0.45
        const u = x + (offset * dx - side * dy) / len,
          v = y + (offset * dy + side * dx) / len
        const g = c.createRadialGradient(u, v, 0, u, v, main ? 5.2 : 4.36)
        g.addColorStop(0, cool ? '#d4dfff' : '#ffcb80')
        g.addColorStop(0.165, cool ? '#97beff47' : '#ffa95e66')
        g.addColorStop(1, '#da8c3900')
        c.fillStyle = g
        c.fillRect(u - 10, v - 10, 20, 20)
        offset += (main ? 13 : 17) + random() * 10
      }
      offset -= len
    }
  }
  const map = keep(new THREE.CanvasTexture(c.canvas))
  map.anisotropy = 4
  return map
}
