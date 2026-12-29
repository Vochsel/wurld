// Opens a landscape: the outdoor engine, with the viewer or a still camera.
import { settleFrame } from './engine/frames.js'
import { listenAlong } from './engine/listener.js'
import { startViewer } from './viewer/viewer.js'
import { world } from './engine/world.js'
import { shot } from './engine/track.js'

export async function open({ canvas, id, site, recipe, settings, q, number, failure }) {
  const W = (window.W = await world(canvas, id, recipe, settings))
  W.time = number('at', W.time, 0, 86400)
  const size = () => W.size(innerWidth, innerHeight)
  size()
  addEventListener('resize', size)
  W.setHour(number('hour', W.plan.start.hour, 0, 24))
  const views = recipe.views?.(W) ?? {
    places: [{ key: 'overview', name: site.name, pose: shot(W, 80, 70, 126, 0, 1, 0, 48) }],
    stops: [],
  }
  if (!q.has('still')) {
    window.app = startViewer(W, site, views, q, failure)
    return
  }
  window.views = views
  if (settings.film) {
    const { planFilm, filmPoses } = await import('./engine/film.js')
    window.filmPoses = filmPoses
    window.planFilm = (shots, cuts, fps) =>
      planFilm(W, views, shots, cuts, fps, new URLSearchParams(location.search))
  }
  window.sampleListener = (take, duration) => listenAlong(W, take, duration)
  window.settleFrame = (count) => settleFrame(W, count)
  if (site.earth)
    window.prepareGlobe = async () => {
      const { makeOrbit } = await import('./engine/orbit.js')
      return makeOrbit(W, null)
    }
  const requested = q.get('hole') || q.get('view')
  const { pose } = [...views.places, ...views.stops].find((s) => s.key === requested) || views.places[0]
  W.cam.position.copy(pose.eye)
  W.cam.fov = pose.fov
  W.cam.focus = pose.eye.distanceTo(pose.aim)
  W.cam.lookAt(pose.aim)
  W.cam.updateProjectionMatrix()
  W.frame(0)
  if (W.crowd) {
    while (W.crowd.waiting) await new Promise((resolve) => setTimeout(resolve, 40))
    W.frame(0)
  }
}
