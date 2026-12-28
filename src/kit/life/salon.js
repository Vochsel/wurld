// The chair and station face the same mirror. Work in chair space so
// the same brush pass works on both sides of the room, on any floor.
import { Euler, Vector3 } from 'three'

function hairline(m) {
  const xyz = [], step = m.hi.map((v,i) => (v-m.lo[i])/65535)
  for (let i=0; i<m.kind.length; i++) {
    if (m.bone[4*i] !== 5) continue
    const y = m.lo[1]+m.pos[3*i+1]*step[1]
    if (y < m.hi[1]-.178) continue
    xyz.push(m.lo[0]+m.pos[3*i]*step[0],y,m.lo[2]+m.pos[3*i+2]*step[2])
  }
  return Float32Array.from(xyz)
}

// Record the posed head transform before the shared palette is reused.
export function headFrame(p,m,data,at,x,y,z,a) {
  const head = p.crown ||= { points:m.hairline ||= hairline(m), frame:new Float32Array(12) }
  const f = head.frame, c = Math.cos(a), s = Math.sin(a)
  at += 5*12
  for (let i=0;i<4;i++) {
    const dx=data[at+i]-(i===3 ? x : 0), dz=data[at+8+i]-(i===3 ? z : 0)
    f[i] = dx*c-dz*s
    f[i+4] = data[at+4+i]-(i===3 ? y : 0)
    f[i+8] = dx*s+dz*c
  }
}

// Find the tangent plane on the *outside* of the hair. Average the
// points close to the plane to avoid jumping between individual tufts.
function touch(station,normal,axisOfBrush=null,size=1) {
  const chair=station?.client, head=chair?.by?.crown
  if (!head?.points.length) return !axisOfBrush
    ? new Vector3(0,1.12,.58).addScaledVector(normal,.102)
    : new Vector3(-.06,1.414+(station?.rise || 0),.508).addScaledVector(normal,.118)
  const { frame:f, points:v } = head
  const axis = i => normal.x*f[i]+normal.y*f[i+4]+normal.z*f[i+8]
  const a=axis(0), b=axis(1), c=axis(2)
  let top=-Infinity
  for (let i=0;i<v.length;i+=3) top=Math.max(top,v[i]*a+v[i+1]*b+v[i+2]*c)
  let x=0,y=0,z=0,sum=0
  for (let i=0;i<v.length;i+=3) {
    const distance=top-(v[i]*a+v[i+1]*b+v[i+2]*c)
    if (distance>.055) continue
    const weight=Math.exp(-distance*135)
    x+=v[i]*weight; y+=v[i+1]*weight; z+=v[i+2]*weight; sum+=weight
  }
  const at = i => (x*f[i]+y*f[i+1]+z*f[i+2])/sum+f[i+3]
  const pt = new Vector3(at(0),at(4),at(8))
  pt.addScaledVector(normal,top-(x*a+y*b+z*c)/sum)
  if (axisOfBrush) {
    // A flat plane can bridge a parting or a ponytail. Roll the short
    // cylinder into the hollow until its bristles meet the nearest lock.
    const r=.019*size, delta=new Vector3()
    let height=-.019
    const posed = (i,j) => f[j]*v[i]+f[j+1]*v[i+1]+f[j+2]*v[i+2]+f[j+3]
    for (let i=0;i<v.length;i+=3) {
      const depth=top-(v[i]*a+v[i+1]*b+v[i+2]*c)
      if (depth>=r-height) continue
      delta.set(posed(i,0),posed(i,4),posed(i,8)).sub(pt)
      const along=Math.max(-.045*size,Math.min(.045*size,delta.dot(axisOfBrush)))
      const d2 = delta.addScaledVector(axisOfBrush,-along).lengthSq()-depth*depth
      // Continue the circle on its tangent, avoiding abrupt changes
      // when a lock moves past the side of the barrel.
      const lift = d2<.75*r*r ? Math.sqrt(r*r-d2) : 2*r-Math.sqrt(3*d2)
      height=Math.max(height,lift-depth)
    }
    pt.addScaledVector(normal,height)
  }
  const u=chair.u-station.u, v0=chair.v-station.v
  const C=Math.cos(station.r), S=Math.sin(station.r)
  return pt.add(new Vector3(u*C+v0*S,chair.y-station.y,u*S-v0*C))
}

export function dry(t, station, size=1, wide=1) {
  const beat=t*2.35, pass=Math.sin(beat), lift=Math.sin(beat-.49)
  const sweep=.128+.257*Math.sin(t*.73)
  const tilt=.449+.493*pass, spin=-sweep, roll=1.265-.163*Math.cos(beat)
  const angle = new Euler(tilt,spin,roll,'YXZ')
  const normal = new Vector3(0,0,-1).applyEuler(angle)
  const along = new Vector3(0,1,0).applyEuler(angle)
  const barrel = touch(station,normal,along,size)
  // Props inherit the hand's non-uniform scale. Undo its width before
  // the contact solver measures the palm-to-barrel offset.
  barrel.x/=wide; barrel.z/=wide
  const origin = barrel.clone().addScaledVector(along,-.16*size)
  const dryer = new Vector3(-.297+.034*sweep,barrel.y+.116+.039*lift,Math.max(.235,barrel.z-.191+.026*pass))
  const jet = barrel.clone().sub(dryer)
  const down = Math.atan2(-jet.y,Math.hypot(jet.x,jet.z)), towards = Math.atan2(jet.x,jet.z)
  const handle = new Vector3(0,-.081,-.041).applyEuler(new Euler(down,towards,0,'YXZ'))
  return {
    L:origin.clone().addScaledVector(along,.055*size).toArray(),
    R:dryer.clone().addScaledVector(handle,size).toArray(),
    hold:[
      { name:'dryer',at:dryer.toArray(),tilt:down,spin:towards },
      { name:'brush',at:origin.toArray(),tilt,spin,roll },
    ],
    bow:.147+.027*pass,look:-.09+.17*sweep,nod:.112-.046*lift,
  }
}

export function wash(t, station, size=1, wide=1) {
  const r=t*3.13, lift=Math.sin(t*1.52)
  const wrist = side => {
    const normal = new Vector3(side*.72+.13*Math.sin(r),.44+.17*Math.cos(r)*side,-.82+.23*lift).normalize()
    const pt=touch(station,normal).addScaledVector(normal,.012*size)
    return [pt.x/wide,pt.y+.029*size,pt.z/wide-.074*size]
  }
  return { L:wrist(1), R:wrist(-1), bow:.364+.034*lift, nod:.27, look:.055*Math.cos(r*.33) }
}
