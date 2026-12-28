// Fit the building to the lens, including the small arc of the opening
// shot. A fixed standoff makes a neighbourhood shop disappear among
// roofs, and it can put the camera behind the trees across the street.
export function buildingFrame(aim, ground, parts, angle, lift, width, height, clear, front) {
  const aspect = width / height
  const lens = Math.tan((width < 600 ? 46 : 32)*Math.PI/360)
  const base = ground-aim.y
  const corners = []
  let radius=0, top=0
  for (const part of parts) {
    top=Math.max(top,part.h)
    for (const [u,v] of part.ring) {
      const x=u-aim.x, z=-v-aim.z
      radius=Math.max(radius,Math.hypot(x,z))
      corners.push([x,z,base+part.h+Math.max(1.26,(part.look?.para||0)+.59)])
    }
  }
  const eye=aim.clone(), target=aim.clone()
  let frame, best=Infinity
  // Climbing over a neighbour can reveal a low shop. On a tall tower
  // the same steep angle hides most of the face behind its own roof.
  const tower = Math.min(1,top/Math.max(22,radius))
  const level = Math.min(lift,.72-.14*tower)
  const tilts = [level,level*.72,level+.18,level+.34,1.17]
  const offset = [0,.34,-.34,.68,-.68,1.02,-1.02,1.44,-1.44,1.96,-1.96,2.54,-2.54,Math.PI]
  for (const up of tilts) for (const da of offset) {
    const a = angle+da, rise=Math.sin(up), run=Math.cos(up)
    let cost = Math.abs(da)+Math.abs(up-level)*2.34+
      Math.max(0,up-.7)*(4+6*tower)
    // A sight line to the roof can be clear while the chosen shopfront
    // is hidden by street trees. Keep its wall facing the camera.
    if (front) cost += 7*Math.max(0,.64-Math.cos(a+.1-front.angle))
    if (cost >= best) continue
    let d=Math.max(39,2.67*radius,2.44*top)
    for (const yaw of [a,a+.2]) {
      const C=Math.cos(yaw), S=Math.sin(yaw)
      for (const [x,z,roof] of corners) {
        const along = x*S+z*C, side = Math.abs(x*C-z*S)/(.81*aspect)
        for (const h of [base-.35,roof]) {
          const vertical = Math.abs(h*run-along*rise)/.774
          d=Math.max(d,along*run+h*rise+Math.max(side,vertical)/lens)
        }
      }
    }
    d/=.95
    for (const t of [0,1]) {
      const C=Math.cos(a+t*.2), S=Math.sin(a+t*.2)
      const distance=d*(1-.05*t)
      eye.set(aim.x+S*distance*run,aim.y+distance*rise,aim.z+C*distance*run)
      if (front) for (const [i,p] of front.spots.entries()) {
        if (!clear(eye,p)) cost+=(i===1 ? 1.67 : .64)*(1-.63*tower)
      }
      if (cost>=best) break
      for (const side of [0,-1,1]) {
        const x = side*radius*.38
        target.set(aim.x+C*x,aim.y,aim.z-S*x)
        if (!clear(eye,target)) cost+=side===0 ? 3.8 : 1.16
      }
    }
    if (cost<best) { frame=[aim,d,up,a]; best=cost }
  }
  return frame
}

// Find an opening angle for an orbiting cutaway. Keep the whole floor and
// the tops of the low walls in view. A clear line to the centre alone can
// leave a whole row of chairs behind a street tree.
export function cutaway({ r, aim, angle, dist }, width, height, crowns) {
  const aspect = width / height
  const lens = Math.tan((width < 600 ? 46 : 32) * Math.PI / 360)
  const turn = r.turn * Math.PI / 180
  const c = Math.cos(turn), s = Math.sin(turn)
  const nearby = crowns.filter(([x,z,radius,lo,hi]) =>
    hi > aim.y && Math.hypot(x-aim.x,z-aim.z) < dist + radius)
  const targets = []
  if (nearby.length) for (let u=-2; u<=2; u++) for (let v=-2; v<=2; v++) {
    const x = u*r.w*.211, z = v*r.d*.211
    targets.push([aim.x+x*c-z*s, aim.z-x*s-z*c, 1.5-.14*(Math.abs(u)+Math.abs(v))])
  }
  function blocked(x,y,z) {
    let cost = 0
    for (const [a,b,weight] of targets) {
      const u = x-a, v = z-b, d2 = u*u+v*v
      for (const [tx,tz,radius,lo,hi] of nearby) {
        // Project the ray segment within the height of the crown onto
        // the ground, then compare it with a disc in that plane.
        const low = Math.max(0,(lo-aim.y)/y)
        if (low > 1) continue
        const t = Math.max(low,Math.min(1,(hi-aim.y)/y,((tx-a)*u+(tz-b)*v)/Math.max(.001,d2)))
        const dx = a+u*t-tx, dz = b+v*t-tz
        if (dx*dx+dz*dz < (radius+.25)**2) { cost += weight; break }
      }
    }
    return cost
  }
  let best = Infinity, frame
  for (const up of [.86,1.01,1.155]) for (const da of [0,-.32,.32,-.62,.62,-.86,.86,-1.2,1.2]) {
    const a = angle+da, C = Math.cos(a-turn), S = Math.sin(a-turn)
    const rise = Math.sin(up), run = Math.cos(up)
    let distance = dist * (width < 600 ? 1.04 : 1)
    for (const u of [-r.w/2,r.w/2]) for (const v of [-r.d/2,r.d/2]) {
      const across = u*C + v*S, along = u*S - v*C
      for (const h of [-.6,1.15]) {
        const side = Math.abs(across)/(.91*aspect)
        const vertical = Math.abs(h*run-along*rise)/.865
        distance = Math.max(distance, along*run+h*rise+Math.max(side,vertical)/lens)
      }
    }
    const cost = Math.abs(da)*1.3+(up-.86)*5+(distance/dist-1)*4.8 +
      blocked(aim.x + distance*run*Math.sin(a),distance*rise,aim.z + distance*run*Math.cos(a))
    if (cost < best) {
      best = cost
      frame = [aim,distance,up,a]
    }
  }
  return frame
}

// A pergola belongs above the lens when the camera is at a table.
// An open pool deck needs a wider, elevated route around the water.
export const walkIn = room => !!room && (!room.r.out || room.r.type === 'terrace')
