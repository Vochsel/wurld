// Get on a bed from its long side. Settle on the edge, swing the feet up,
// then roll the weight onto the mattress. The same path works on departure.
import { MathUtils } from 'three'

const { smoothstep, clamp } = MathUtils

export function recline(q, down, from) {
  const sit = smoothstep(down,0,.39)
  const turn = smoothstep(down,.416,.817)
  const flat = smoothstep(down,.52,1)
  const lift = smoothstep(down,.315,.685)
  const entry = from && ((from[0]-q.u)*Math.cos(q.r)+(from[1]-q.v)*Math.sin(q.r))
  const edge = q.pose === 'recline' ? .177 : .287
  return {
    sit,
    shift: (1-sit)+sit*(1-turn)*Math.min(.66,edge/Math.max(.25,Math.abs(entry || .68))),
    swivel: Math.sign(entry || 1)*1.34*smoothstep(down,0,.278)*(1-turn),
    tilt: -Math.PI*.5*flat,
    back: q.pose === 'recline' ? .514 : .087,
    flat, lift, height:q.h, treatment:!!q.station,
  }
}

// Calibrate from the dressed mesh. The same offsets would let a shirt
// float while a long jacket penetrates the padding beneath it.
export function supportDepth(m) {
  const [,,z] = m.rest[0].t
  const p = m.pos, scale = m.hi.map((v,i) => (v-m.lo[i])/65535)
  let depth = 0
  for (let i=0;i<p.length;i+=3) {
    if (Math.abs(m.lo[1]+p[i+1]*scale[1]-m.rest[0].t[1]) > .133) continue
    if (Math.abs(m.lo[0]+p[i]*scale[0]) > .165) continue
    depth = Math.max(depth,z-m.lo[2]-p[i+2]*scale[2])
  }
  return clamp(depth-.009,.112,.178)
}

// Retain just the upper back, shoulder and sleeve. Packed positions and
// weights use the same bind pose and units as the live vertex shader.
function shoulderVertices(m) {
  const pts = [], p = m.pos, step = m.hi.map((v,i) => (v-m.lo[i])/65535)
  for (let i=0; i<m.kind.length; i++) {
    const b = m.bone[4*i]
    if (b > 3 && (b < 14 || b > 15)) continue
    const x = m.lo[0]+p[i*3]*step[0], y = m.lo[1]+p[i*3+1]*step[1], z = m.lo[2]+p[i*3+2]*step[2]
    if (x < .028 || x > .604 || y < m.rest[0].t[1]+.15) continue
    pts.push(x,y,z)
    for (let j=i*4;j<i*4+4;j++) pts.push(m.bone[j]*12,m.weight[j]/255)
  }
  return new Float32Array(pts)
}

// Read two small contact patches in bed coordinates. The rounded pad of
// each palm meets the first vertex under it, including the client's shirt.
export function shoulders(p,m,data,at,x0,y0,z0,angle) {
  const vertices = m.shoulders ||= shoulderVertices(m)
  const c = Math.cos(angle), sn = Math.sin(angle)
  const pads = p.shoulders ||= [{},{}]
  const size = p.look.size
  for (let i=0;i<2;i++) {
    pads[i].x = (i ? .142 : .173)*size*p.look.wide
    pads[i].z = (i ? -.421 : -.291)*size
    pads[i].y = .79
  }
  for (let i=0;i<vertices.length;i+=11) {
    const x = vertices[i], y = vertices[i+1], z = vertices[i+2]
    let dx=-x0, dy=-y0, dz=-z0
    for (let j=i+3;j<i+11;j+=2) {
      const b = at+vertices[j], w = vertices[j+1]
      if (!w) continue
      dx += (data[b]*x+data[b+1]*y+data[b+2]*z+data[b+3])*w
      dy += (data[b+4]*x+data[b+5]*y+data[b+6]*z+data[b+7])*w
      dz += (data[b+8]*x+data[b+9]*y+data[b+10]*z+data[b+11])*w
    }
    const u=dx*c-dz*sn, v=dx*sn+dz*c
    for (const pad of pads) {
      const h = dy-8*(u-pad.x)**2-12*(v-pad.z)**2
      if (h>pad.y) pad.y=h
    }
  }
}
