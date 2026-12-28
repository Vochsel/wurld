// Distances are measured from the point on the floor under the saddle.
// Both the fixed gear and the cyclist use the same phase and spindle.
export const axle = { y: .37, z: .206, radius: .133, side: .135, pad: .015 }

// A whole stride has two stance intervals. While the foot is loaded,
// match the belt velocity exactly. A cubic swing carries the ankle back
// under the thigh and forward with continuous velocity at both contacts.
const stance = .346
export function runningStride(speed, size) {
  return size * (.72 + .46*Math.min(1.8,speed) + .307*Math.min(1,Math.max(0,speed-1.55)))
}

export function runningFoot(step, side, stride) {
  const phase = (step/(Math.PI*2) + (side>0 ? 0 : .5)) % 1
  const s = Math.max(0,(phase-stance)/(1-stance))
  const t = Math.min(1,phase/stance)
  const arc = Math.sin(Math.PI*s)
  const forward = stride*(.142-phase + s*s*(3-2*s))
  const lift = .23*arc*arc*(1.06+.59*Math.cos(Math.PI*s))
  const toe = -.129*(1-t)**7 + .574*t**4 + .625*arc*(1.08-1.5*s) - .703*s*s*(3-2*s)
  return { forward,lift,toe }
}

// The crowd clones seat reservations. The geometry and the display both
// read this shared meter, even while the machine is between users.
export function trainer(k, seat, machine) {
  const running = seat.pose === 'run'
  const seam = running && k.prop('belt_seam',machine.u,machine.v,.2,0,{solid:false})
  seat.meter = machine.meter = { running, seam, value:0, seconds:0, distance:0, v:machine.v }
}

export function workout(q, rate, dt, move) {
  const m = q.meter
  if (!m) return
  const user = q.by?.at === q ? q.by.look : null
  if (!user || user !== m.user) {
    m.user = user
    m.seconds = 0
    m.distance = 0
  }
  m.value = user ? rate : 0
  if (m.value <= .01) return
  m.seconds += dt
  m.distance += dt * (m.running ? rate : rate/60)
  if (m.seam) {
    // The seam moves towards the rear roller at the runner's belt speed.
    m.seam.v = m.v - .742 + m.distance % 1.55
    move(m.seam)
  }
}

export function cycleGear(k, seat) {
  const { u, v, y } = seat, z = v-axle.z, h = y+axle.y
  k.pole(u-.078, z, h, u+.078, z, h, .039, '#596064|steel')
  k.pole(u, v, y+.895, u, z, h, .031, '#383b40|steel')
  k.pole(u, z, h, u, z-.388, y+.311, .024, '#8e959a|steel')
  seat.gear = [1,-1].map(d => ({
    crank: k.prop('crank',u+d*.067,z,h,0,{tilt:d>0?0:Math.PI,solid:false}),
    pedal: k.prop('pedal',u+d*axle.side,z-d*axle.radius,h,0,{solid:false}),
    d,
  }))
}

export function cycle(seat, angle, move) {
  seat.phase = angle
  for (const {crank,pedal,d} of seat.gear) {
    crank.tilt = angle + (d>0 ? 0 : Math.PI)
    pedal.y = crank.y - axle.radius*Math.sin(crank.tilt)
    pedal.v = crank.v - axle.radius*Math.cos(crank.tilt)
    move(crank)
    move(pedal)
  }
}
