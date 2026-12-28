// North is up on both the course drawing and the survey. Cache all the layers
// except the little view bearing so moving the camera can't trigger a redraw.
export function courseMap(W, stops) {
  const plan = W.plan
  const span = 680,
    radius = span / 2
  const map = document.getElementById('mini')
  const sheet = document.getElementById('sheet')
  const bearing = document.getElementById('bearing')
  const pins = document.getElementById('map-pins')
  const paper = document.createElement('canvas')
  paper.width = paper.height = 1024
  const ctx = paper.getContext('2d')
  ctx.scale(paper.width / span, paper.height / span)
  ctx.translate(radius, radius)
  ctx.lineCap = 'round'
  ctx.lineJoin = 'round'

  function draw(line, colour, width = 0) {
    ctx.beginPath()
    line.forEach(([x, z], i) => (i ? ctx.lineTo(x, z) : ctx.moveTo(x, z)))
    if (width) {
      ctx.strokeStyle = colour
      ctx.lineWidth = width
      ctx.stroke()
    } else {
      ctx.fillStyle = colour
      ctx.fill()
    }
  }
  for (const [x, , z, h, , w] of W.trees.list) {
    if (Math.abs(x) > radius || Math.abs(z) > radius) continue
    ctx.fillStyle = 'rgba(125,164,124,.14)'
    ctx.beginPath()
    ctx.arc(x, z, h * w * 0.53, 0, Math.PI * 2)
    ctx.fill()
  }
  if (plan.lawnArea) draw(plan.lawnArea, 'rgba(142,180,102,.35)')
  for (const { l } of plan.fairways) draw(l, '#8fad69')
  for (const { l } of plan.beds) draw(l, '#486642')
  for (const { l } of plan.greens) draw(l, '#d6dc9c')
  for (const { l } of plan.tees) draw(l, '#c0d589')
  for (const { l } of plan.bunkers) draw(l, '#fff3c9')
  for (const { l } of plan.ponds) draw(l, '#74a6ac')
  for (const { l, w } of plan.creeks) draw(l, '#7aaeb3', Math.max(w * 2, 4))
  for (const { l, w } of plan.roads) draw(l, 'rgba(237,228,203,.5)', 2 * w)
  for (const { l } of plan.paths) draw(l, 'rgba(248,240,211,.65)', 2.8)
  const labels = []
  for (const { key, name } of stops) {
    // Put numbers in the middle of each fairway, away from shared tees.
    const b = document.createElement('button')
    b.dataset.view = key
    labels.push(b)
    b.setAttribute('aria-label', name)
    b.textContent = key
    pins.appendChild(b)
  }
  // Opposing fairways on a small phone can put two buttons on top of
  // one another. Distribute the overlap without moving the actual map.
  function layout() {
    if (!pins.clientWidth) return
    const gap = ((labels[0].offsetWidth + 4) * span) / pins.clientWidth
    const points = labels.map((b, i) => {
      const { tee, pin } = stops[i].hole
      return { b, x: (tee[0] + pin[0]) / 2, z: (tee[1] + pin[1]) / 2 }
    })
    for (let step = 0; step < 8; step++)
      for (const [i, p] of points.entries()) {
        for (const q of points.slice(i + 1)) {
          const dx = p.x - q.x,
            dz = p.z - q.z,
            d = Math.hypot(dx, dz)
          if (d >= gap) continue
          const x = ((d ? dx / d : 1) * (gap - d)) / 2,
            z = ((d ? dz / d : 0) * (gap - d)) / 2
          p.x += x
          p.z += z
          q.x -= x
          q.z -= z
        }
      }
    for (const { b, x, z } of points) {
      b.style.left = 50 + (100 * x) / span + '%'
      b.style.top = 50 + (100 * z) / span + '%'
    }
  }
  new ResizeObserver(layout).observe(pins)
  const select = (stop) => {
    for (const canvas of [map, sheet]) {
      const g = canvas.getContext('2d')
      g.clearRect(0, 0, canvas.width, canvas.height)
      g.drawImage(paper, 0, 0, canvas.width, canvas.height)
      if (!stop.hole) continue
      g.save()
      g.scale(canvas.width / span, canvas.height / span)
      g.translate(radius, radius)
      const { tee, pin } = stop.hole
      g.strokeStyle = '#fff9e6'
      g.fillStyle = '#fff9e6'
      g.lineWidth = 4
      g.setLineDash([7, 6])
      g.beginPath()
      g.moveTo(...tee)
      g.lineTo(...pin)
      g.stroke()
      g.beginPath()
      g.arc(...pin, 10, 0, 2 * Math.PI)
      g.fill()
      g.restore()
    }
  }
  let last
  function update(focus) {
    const { x, z } = W.cam.position
    const s = Math.min(1, (radius - 34) / (Math.hypot(x, z) || 1))
    const yaw = Math.atan2(focus.x - x, z - focus.z)
    const style = [
      (50 + (100 * x * s) / span).toFixed(2),
      (50 + (100 * z * s) / span).toFixed(2),
      yaw.toFixed(3),
    ]
    if (last === String(style)) return
    last = String(style)
    bearing.style.left = style[0] + '%'
    bearing.style.top = style[1] + '%'
    bearing.style.transform = 'translate(-50%,-50%) rotate(' + style[2] + 'rad)'
  }
  return { layout, select, update }
}
