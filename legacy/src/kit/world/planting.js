// Keep existing street trees and designed gardens. Only thin trees grown
// by the scatter pass, after sizing them to fit neighbouring buildings.
// This also keeps the ground shadows and the camera's obstacle list in sync.
export function thinGroves(plants, grown, rooms) {
  const doors=Object.values(rooms||{}).filter(q=>!q.r.out && q.z.floor===0).map(({r})=>{
    const turn=r.turn*Math.PI/180
    return { x:r.at[0],z:-r.at[1],c:Math.cos(turn),s:Math.sin(turn),
      door:r.door||0, half:Math.min(6,r.w/2), depth:r.d/2 }
  })
  const bins=new Map()
  const tile=12
  // The largest generated crowns have radii below 7 m. Allow branches to
  // interleave but keep the trunks out of the adjoining tree's crown.
  const key=(i,j)=>i*65536+j
  const remember=p=>{
    if (p.r<1.25) return
    const k=key(Math.floor(p.x/tile),Math.floor(p.z/tile))
    if (!bins.has(k)) bins.set(k,[])
    bins.get(k).push(p)
  }
  for (const p of plants) if (!grown.has(p)) remember(p)
  return plants.filter(p=>{
    if (!grown.has(p)) return true
    for (const door of doors) {
      const dx=p.x-door.x,dz=p.z-door.z
      const across=dx*door.c-dz*door.s, out=dx*door.s+dz*door.c-door.depth
      if (out<-1 || out>8+p.r) continue
      if (Math.abs(across-door.door)<1.35+p.r ||
          (p.r>1.2 && Math.abs(across)<door.half+p.r*.76)) return false
    }
    if (p.r<1.25) return true
    const x=Math.floor(p.x/tile),z=Math.floor(p.z/tile)
    for (let i=x-1;i<=x+1;i++) for (let j=z-1;j<=z+1;j++) {
      const near=bins.get(key(i,j))
      if (near?.some(q=>(p.x-q.x)**2+(p.z-q.z)**2 < (.61*(p.r+q.r))**2)) return false
    }
    remember(p)
    return true
  })
}
