import * as THREE from 'three'
import { clamp } from '../engine/shared.js'

// The ground and globe both orbit a focus point. Keep local input independent
// of OrbitControls so a camera can pan and walk at a fixed terrain clearance.
export function navigation(W, manual, blocked) {
  const canvas = W.rd.domElement,
    cam = W.cam
  const focus = new THREE.Vector3(),
    delta = new THREE.Vector3(),
    sphere = new THREE.Spherical()
  const pressed = new Set(),
    pointers = new Map()
  const interactive = (target) => target.closest?.('input, select, textarea, [contenteditable]')
  function orient() {
    focus.x = clamp(focus.x, -750, 750)
    focus.z = clamp(focus.z, -750, 750)
    cam.position.y = Math.max(cam.position.y, W.floor(cam.position.x, cam.position.z) + 0.19)
    cam.focus = cam.position.distanceTo(focus)
    cam.lookAt(focus)
    cam.updateMatrixWorld()
  }
  function turn(x, y, zoom = 1) {
    sphere.setFromVector3(delta.subVectors(cam.position, focus))
    sphere.theta -= x * 0.0048
    sphere.phi = clamp(sphere.phi - y * 0.0048, 0.025, Math.PI * 0.71)
    sphere.radius = clamp(sphere.radius * zoom, 1.1, 720)
    cam.position.setFromSpherical(sphere).add(focus)
    orient()
  }
  function move(right, back, up = 0, follow = false) {
    const dx = cam.position.x - focus.x,
      dz = cam.position.z - focus.z,
      d = Math.hypot(dx, dz) || 1
    const x = (dz * right + dx * back) / d,
      z = (dz * back - dx * right) / d
    const old = cam.position
    if (Math.max(Math.abs(focus.x + x), Math.abs(focus.z + z)) > 750) return
    const height = follow ? W.floor(old.x + x, old.z + z) - W.floor(old.x, old.z) : 0
    delta.set(x, up + height, z)
    cam.position.add(delta)
    focus.add(delta)
    orient()
  }
  const metresPerPixel = () =>
    (cam.position.distanceTo(focus) * Math.tan((cam.fov * Math.PI) / 360) * 2) /
    Math.max(1, canvas.clientHeight)

  canvas.addEventListener('pointerdown', (e) => {
    if (blocked()) return
    canvas.setPointerCapture(e.pointerId)
    canvas.focus({ preventScroll: true })
    pointers.set(e.pointerId, [e.clientX, e.clientY])
    canvas.classList.add('dragging')
  })
  canvas.addEventListener('pointermove', (e) => {
    const p = pointers.get(e.pointerId)
    if (!p || blocked()) return
    const dx = e.clientX - p[0],
      dy = e.clientY - p[1]
    if (dx === 0 && dy === 0) return
    manual()
    const m = metresPerPixel()
    if (pointers.size === 2) {
      const other = [...pointers.values()].find((q) => q !== p)
      const a = Math.hypot(p[0] - other[0], p[1] - other[1])
      const b = Math.hypot(e.clientX - other[0], e.clientY - other[1])
      if (a > 5 && b > 5) turn(0, 0, a / b)
      move(-dx * m * 0.5, -dy * m * 0.5)
    } else if (e.buttons === 2 || e.buttons === 4 || e.shiftKey) move(-dx * m, -dy * m)
    else turn(dx, dy)
    p[0] = e.clientX
    p[1] = e.clientY
  })
  const release = (e) => {
    pointers.delete(e.pointerId)
    if (!pointers.size) canvas.classList.remove('dragging')
  }
  for (const event of ['pointerup', 'pointercancel', 'lostpointercapture'])
    canvas.addEventListener(event, release)
  canvas.addEventListener('contextmenu', (e) => e.preventDefault())
  canvas.addEventListener(
    'wheel',
    (e) => {
      e.preventDefault()
      if (blocked()) return
      manual()
      const speed = e.deltaMode ? 20 : e.ctrlKey ? 6 : 1
      turn(0, 0, Math.exp(clamp(e.deltaY * speed, -240, 240) * 0.00155))
    },
    { passive: false },
  )
  addEventListener('keydown', (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey || interactive(e.target) || blocked()) return
    if (/^(Key[WASDQE]|ShiftLeft|ShiftRight)$/.test(e.code)) {
      if (!e.code.startsWith('Shift')) manual()
      pressed.add(e.code)
      e.preventDefault()
    }
  })
  addEventListener('keyup', (e) => pressed.delete(e.code))
  addEventListener('blur', () => {
    pointers.clear()
    pressed.clear()
    canvas.classList.remove('dragging')
  })
  return {
    focus,
    set({ eye, aim, fov }, cut = false) {
      cam.position.copy(eye)
      focus.copy(aim)
      cam.fov = fov
      cam.updateProjectionMatrix()
      orient()
      if (cut) W.post.forget()
    },
    step(dt) {
      if (!pressed.size || blocked()) return
      const key = (name) => Number(pressed.has('Key' + name))
      const fast = pressed.has('ShiftLeft') || pressed.has('ShiftRight')
      const altitude = cam.position.y - W.floor(cam.position.x, cam.position.z)
      const speed = dt * (fast ? 4 : 1) * clamp(3.1 + 0.64 * altitude, 3.1, 90)
      move(
        (key('D') - key('A')) * speed,
        (key('S') - key('W')) * speed,
        (key('E') - key('Q')) * speed,
        altitude < 3.5,
      )
    },
  }
}
