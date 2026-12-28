// A loaded bar needs a longer path through the front rack. Both
// picking it up and lowering it have to finish before the next step.
export const toolRate = use => use === 'press' ? .56 : use === 'shake' ? .94 : 0

// Workstations host one member of staff at a time. Start with a mix of
// customer service and preparation, then fill neighbouring stations.
export function stations(stands, count) {
  const open = new Set(stands.filter(q => !q.client || q.client.by)), used = new Set(), assigned = []
  const priority = { coffee: .91, till: .66, pull: .8, shake: .83, cut: .84, cook: .59, plate: .55 }
  for (let i=0; i<count && open.size; i++) {
    let best, high = -Infinity
    for (const q of open) {
      let d = Infinity
      for (const p of assigned) d = Math.min(d, Math.hypot(q.u-p.u,q.v-p.v,q.y-p.y))
      const unique = q.use && !used.has(q.use)
      const score = (q.client ? 2.05 : 0) + 1-q.order + (unique ? 1.23 : 0) + (priority[q.use] ?? .35)
        + Math.min(2.5, d)*.18 - (d < .82 ? 4 : 0)
      if (score > high) { high = score; best = q }
    }
    open.delete(best)
    used.add(best.use)
    assigned.push(best)
  }
  return assigned
}

// During a conversation prefer a face in front, on the same floor. A
// listener glances up in response, then returns to the meal or view.
export function neighbour(p, people, talking) {
  const sin = Math.sin(p.a), cos = Math.cos(p.a)
  let target, best = 0
  for (const o of people) {
    if (p === o || !o.at || o.path || o.swim || o.off || o.k < .4 || o.staff !== p.staff) continue
    if (p.at && Math.abs(o.at.y-p.at.y) > .6) continue
    const x = o.u-p.u, z = p.v-o.v, d = Math.hypot(x,z)
    if (d < .28 || d > 2.18) continue
    const towards = (sin*x + cos*z)/d
    if (towards < -.31) continue
    const facing = -(Math.sin(o.a)*x + Math.cos(o.a)*z)/d
    if (facing < -.56) continue
    const score = (2.36-d) + .55*towards + .36*facing + (o.act === talking ? .45 : 0)
    if (score > best) { best = score; target = o }
  }
  return target
}


// Reservations begin across the room. Raise the hands only after the
// customer settles and allow a full second to release before they move.
export function seatedClient(q) {
  const seat = q?.client, p = seat?.by
  return p && p.at === seat && p.down > .96 && p.until > 1.18 && !p.path && !p.off ? p : null
}
