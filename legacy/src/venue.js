// Opens a venue: one building, its rooms and the streets round it, drawn by
// src/kit/scene.js. That renderer and the outdoor engine each change the
// shaders inside three.js, so nothing imported here may reach src/engine/shared.js.
import { build } from './kit/scene.js'
import { outlook, siteDay, skies, weatherAt, weekMinutes } from './engine/conditions.js'
import { startVenue } from './viewer/venue.js'

async function readMap(id) {
  const response = await fetch(`${import.meta.env.BASE_URL}worlds/${id}/geo.json`)
  if (!response.ok) throw new Error('Missing venue map for ' + id)
  return response.json()
}

export async function open({ canvas, id, site, recipe, settings, q, number }) {
  await settings.say('Reading the street map')
  const geo = await readMap(id)
  await settings.say('Building the street')
  const still = q.has('still'),
    box = document.createElement('div')
  box.id = 'venue'
  canvas.replaceWith(box)
  box.append(canvas)
  canvas.ariaLabel = `3D view of ${site.name}. Drag to orbit and scroll to zoom. Press question mark for controls.`
  let onMode = () => {}
  const scene = build(
    box,
    { ...geo, id, name: site.name, lat: site.lat, lng: site.lng, venue: recipe.venue },
    {
      canvas,
      country: site.country,
      quality: settings.quality,
      ratio: settings.ratio,
      still: still || matchMedia('(prefers-reduced-motion: reduce)').matches,
      onHover() {},
      onPick() {},
      onMode: (filming) => onMode(filming),
      onLost() {}, // main.js says so on the page. This stops the drawing.
    },
  )
  // The views list opens the rooms, so the kit's own labels and outlines stay off.
  scene.clean(true)

  const W = (window.W = {
    id,
    kind: 'venue',
    settings,
    scene,
    geo,
    rd: scene.perf.rd,
    cam: scene.cam,
    plan: { start: siteDay(recipe.start, settings.day) },
    time: number('at', 0, 0, 86400),
    weather: Object.hasOwn(skies, settings.weather) ? settings.weather : 'coastal',
    onMode: (call) => (onMode = call),
  })
  let told
  // New weather lights the whole street again. Pass on only what you could see change.
  W.air = () => {
    const state = (W.conditions = weatherAt(W.weather, W.time)),
      next = outlook(state)
    if (
      told?.name === next.name &&
      told.rain > 0 === next.rain > 0 &&
      Math.abs(told.rain - next.rain) < 0.12 &&
      Math.abs(told.cloud - next.cloud) < 0.1
    )
      return
    told = next
    scene.weather(next)
  }
  W.setHour = (hour) => {
    if (!Number.isFinite(hour)) throw new Error('Expected a local hour')
    W.hour = hour
    const { day, offset } = W.plan.start
    scene.light(Date.parse(day + 'T00:00:00Z') + (hour - offset) * 36e5)
    scene.clock(weekMinutes(day, hour))
  }
  W.setConditions = ({ day, weather, hour = W.hour }) => {
    if (day) W.plan.start = siteDay(W.plan.start, day)
    if (Object.hasOwn(skies, weather)) W.weather = weather
    W.air()
    W.setHour(hour)
  }
  W.show = (place) => {
    if (place.pose) scene.pose(place.pose)
    else scene.go(place.room ? 1 : 0, place.room || null)
  }
  // The same arguments as a landscape's, with heights above the ground floor.
  W.view = (x, up, z, X, UP, Z, fov = 42) => scene.pose({ eye: [x, -z, up], aim: [X, -Z, UP], fov })
  W.frame = (dt) => {
    W.time += dt
    W.air()
    return scene.frame(dt)
  }

  W.air()
  W.setHour(number('hour', W.plan.start.hour, 0, 24))
  const views = recipe.views(W)
  if (still) {
    const { places } = (window.views = views)
    W.show(places.find((s) => s.key === q.get('view')) || places[0])
    window.settleFrame = async (count) => {
      for (let i = 0; i < count; i++) {
        W.frame(0)
        await new Promise((resolve) => setTimeout(resolve, 0))
      }
      W.frame(0)
    }
  } else window.app = startVenue(W, site, views, q)
  await settings.say('Opening the doors')
  while (!scene.ready()) await new Promise((resolve) => setTimeout(resolve, 40))
  W.frame(0)
}
