// Roof plant stays in the cutaway batch. Lay the equipment out in service
// rows parallel to the longest wall, leaving a path around each assembly.
import { areaOf, dice, inside } from '../geo.js'
import { at } from '../film/exterior.js'

const trim = '#adb4b3|steel', base = '#505456|steel', grille = '#252f35|steel'
const cabinet = ['#d1d0c5|paint','#a4aeae|steel','#b0afa8|paint','#cacdcb|paint']

function exhaust(k,x,y,z,r,radius) {
  const p=at(x,y,r)
  k.cyl(x,y,z-.026,radius,.118,base)
  k.cyl(x,y,z+.08,radius*.91,.031,grille)
  for (let j=-3; j<=3; j++) {
    const t=j*.234
    k.box(...p(0,radius*t),z+.101,radius*1.87*Math.sqrt(1-t*t),.027,.024,trim,{r})
  }
  k.cyl(x,y,z+.112,radius*.18,.048,trim)
}

// Bridge the two pitches underneath the cafe's existing louvred cabinet.
export function ridgeVent(k,x,y,z) {
  k.box(x,y,z-.44,1.08,1.03,.487,base)
  k.box(x,y,z+.817,1.213,1.224,.061,trim)
  exhaust(k,x,y,z+.878,0,.436)
}

function condenser(k, p, r, z, w, d, h, paint) {
  const box = (x,y,t,width,depth,height,c,detail) =>
    k.box(...p(x,y),z+t,width,depth,height,c,{ r,...detail })
  // Mounting rails, insulated body, pressed steel lid, side louvers and
  // a service cover. Embed the rails slightly to avoid coplanar caps.
  for (const s of [-1,1]) box(s*w*.34,0,-.018,.13,d,.18,base)
  box(0,0,.142,w-.16,d-.16,h-.214,paint)
  box(0,0,h-.092,w-.057,d-.048,.092,trim)
  for (const s of [-1,1]) {
    box(-w*.094,s*(d*.5-.081),.21,w*.624,.048,h-.39,base,{ board:.078 })
    box(w*.325,s*(d*.5-.078),.235,w*.105,.061,h-.44,trim)
  }
  const count = w/d > 1.5 ? 2 : 1
  const radius = Math.min(d,w/count)*.392
  for (let i=0; i<count; i++) exhaust(k,...p(w*((i+.5)/count-.5),0),z+h,r,radius)
}

function skylight(k,p,r,z,w,d) {
  k.box(...p(0,0),z-.017,w,d,.242,base,{r})
  k.box(...p(0,0),z+.213,w-.064,d-.064,.091,trim,{r})
  k.box(...p(0,0),z+.283,w-.17,d-.16,.056,'#556f7c|glaze',{r})
  const n=Math.ceil(w/.95)
  for (let i=1; i<n; i++)
    k.box(...p(w*(i/n-.5),0),z+.326,.057,d-.12,.045,trim,{r})
}

// The distance to each segment matters at re-entrant corners. Testing
// only four corners can leave a fan hanging over a light well.
function nearEdge(x,y,ring,margin) {
  return ring.some(([a,b],i) => {
    const [u,v]=ring[(i+1)%ring.length], dx=u-a, dy=v-b
    const t=Math.max(0,Math.min(1,((x-a)*dx+(y-b)*dy)/(dx*dx+dy*dy||1)))
    return (a+t*dx-x)**2+(b+t*dy-y)**2 < margin**2
  })
}

export function rooftop(k,part,edges,parts,busy,solar) {
  if (!edges.length) return
  const { ring, holes, h }=part
  const { r }=edges.reduce((a,b) => a.len>b.len ? a : b)
  const c=Math.cos(r), s=Math.sin(r)
  const U=ring.map(([x,y])=>x*c+y*s), V=ring.map(([x,y])=>y*c-x*s)
  const width=Math.max(...U)-Math.min(...U), depth=Math.max(...V)-Math.min(...V)
  const from=at(0,0,r)(Math.min(...U)+width*.5,Math.min(...V)+depth*.5)
  const point=at(...from,r)
  const obstacles=holes.concat(parts.filter(q=>q!==part && q.h>=h && q.y0<h+3).map(q=>q.ring))
  const clear=(x,y,margin)=>inside(x,y,ring) && !nearEdge(x,y,ring,margin) &&
    !obstacles.some(o=>inside(x,y,o)||nearEdge(x,y,o,margin)) && !busy(x,y,part)
  if (solar) {
    // Twin banks on paired aluminium channels below the parapet.
    for (let i=0; i<8; i++) for (const sign of [-1,1]) {
      const u=(i-3.5)*1.08, v=sign*1.044, centre=point(u,v)
      if (!clear(...centre,1.29)) continue
      for (const t of [-.59,.59]) k.box(...point(u,v+t),h-.017,1.02,.084,.228,base,{r})
      k.box(...centre,h+.194,1.048,2.04,.056,trim,{r})
      k.box(...centre,h+.237,.995,1.984,.037,'#1e2a40|photovoltaic',{r})
    }
    return
  }
  const high=h>28, area=Math.abs(areaOf(ring))-holes.reduce((a,o)=>a+Math.abs(areaOf(o)),0)
  const random=dice(1+Math.abs(Math.round(from[0]*523+from[1]*3121+h*299)))
  const limit=Math.min(10,Math.ceil(area/(high?390:214)))
  const pitch=high?6.5:4.17, rows=Math.max(1,Math.floor(depth/pitch))
  const offset=(random()-.5)*Math.max(0,depth-rows*pitch)
  const placed=[]
  for (let i=0; i<75 && placed.length<limit; i++) {
    const w=high ? 3.5+random()*1.87 : 1.67+random()*.98
    const d=high ? 2.34 : 1.365
    const radius=.5*Math.hypot(w,d)
    const u=(random()-.5)*width
    const v=offset+pitch*(Math.floor(random()*rows)-(rows-1)*.5)
    const [x,y]=point(u,v)
    if (!clear(x,y,radius+1.04) || placed.some(([a,b,t])=>Math.hypot(x-a,y-b)<radius+t+.73)) continue
    const p=at(x,y,r)
    if (placed.length && random()<.43) skylight(k,p,r,h,w,d)
    else condenser(k,p,r,h,w,d,(high?1.24:.81)+random()*.28,cabinet[Math.floor(random()*cabinet.length)])
    placed.push([x,y,radius])
  }
}
