// Cabin dimensions use the pillars and belt line of each car. All geometry
// is in vehicle space, so the seats, driver and glass lean with the body.
import * as THREE from 'three'

export function cabin(q, driverSide, add, block, tube) {
  const [,rear,front,end] = q.cab
  const floor = q.cab[0][1]
  const top = front[1]-.04
  const seat = 9, seal = 8, chrome = 5, jacket = 10, face = 11, hair = 12
  const x = q.W*.217
  const z = front[0]-(q.two ? .34 : .21)
  const wheel = Math.min(z+.48,end[0]-.28)
  const side = driverSide || -1
  function ball(x,y,z,sx,sy,sz,slot) {
    add(new THREE.SphereGeometry(1,9,6).scale(sx,sy,sz).translate(x,y,z),slot)
  }
  for (const s of [-1,1]) {
    for (const back of [false,true]) {
      const mid = back ? z-.96 : z
      if (back && (q.tray || mid < rear[0]+.06)) continue
      const t = back ? Math.min(top,rear[1]-.05) : top
      const headrest = Math.min(floor+.392,t-.112)
      const y = headrest-.135
      block(x*s,y-.205,mid-.16,.484,.419,.152,seat,.047,-.174)
      for (const offset of [-.067,.067]) block(x*s+offset,y+.026,mid-.195,.013,.094,.012,chrome)
      block(x*s,headrest,mid-.208,.259,.151,.14,seat,.045,-.079)
    }
  }
  block(0,floor+.031,end[0]-.17,q.W*.85,.135,.451,seal,.018)
  block(0,top-.076,front[0]+.055,.23,.068,.049,seal,.014)
  block(0,top-.02,front[0]+.067,.018,.096,.015,seal)
  add(new THREE.TorusGeometry(.152,.015,5,18).rotateX(-.38).translate(x*side,floor+.092,wheel),seal)
  block(x*side,floor+.092,wheel+.048,.17,.119,.114,seal,.025)
  if (!driverSide) return
  // Driving, braking and reversing share the driver's pose. The driver
  // leaves the cabin when the simulation switches to a parked vehicle.
  const u = x*side, head = top-.143
  ball(u,floor+.047,z,.228,.233,.128,jacket)
  ball(u,head-.113,z+.013,.059,.089,.054,face)
  ball(u,head,z+.031,.089,.117,.104,face)
  ball(u,head+.048,z+.009,.094,.091,.105,hair)
  for (const s of [-1,1]) {
    const grip = [u+s*.134,floor+.16,wheel-.026]
    tube([[u+s*.16,floor+.178,z],[u+s*.215,floor+.042,z+.168],grip],.048,jacket)
    ball(...grip,.042,.044,.052,face)
  }
}
