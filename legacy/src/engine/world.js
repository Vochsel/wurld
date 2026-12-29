// Puts a place together from its survey and its recipe.
import * as THREE from 'three'
import { skies, siteDay, weatherAt } from './conditions.js'
import { G, soft } from './shared.js'
import { landscape } from './survey.js'
import { loadGeo } from './geo.js'
import { makeGround } from './ground.js'
import { sky as makeSky } from './sky.js'
import { sunAt } from './sun.js'
import { sunlight } from './light.js'
import { picture } from './post.js'
import { forest, populate } from './plants/forest.js'
import { grass } from './grass.js'
import { waters } from './water.js'

export async function world(canvas, id, recipe, options = {}) {
  const settings = { people: true, quality: 'auto', seed: 1, ...options }
  const { say = () => {}, ratio, quality } = settings
  const smooth = quality === 'smooth',
    high = quality === 'high'
  const rd = new THREE.WebGLRenderer({
    canvas,
    antialias: false,
    powerPreference: 'high-performance',
    preserveDrawingBuffer: true,
  })
  if (!rd.extensions.has('EXT_color_buffer_float') || !rd.extensions.has('OES_texture_float_linear')) {
    rd.dispose()
    throw new Error(
      'This world requires WebGL 2 with floating point textures. Enable hardware acceleration and reload.',
    )
  }
  rd.toneMapping = THREE.NoToneMapping
  rd.shadowMap.enabled = true
  rd.shadowMap.type = THREE.PCFShadowMap
  rd.setPixelRatio(1)
  rd.info.autoReset = false
  const scene = new THREE.Scene(),
    cam = new THREE.PerspectiveCamera(42, 1, 0.15, 14000),
    pause = () => new Promise((r) => setTimeout(r, 0))
  await say(recipe.survey ? 'Drawing the landscape' : 'Reading the survey')
  const geo = await (recipe.survey ? recipe.survey(settings) : loadGeo(id))
  const plan = landscape(recipe.plan?.(geo, settings))
  plan.start = siteDay(plan.start, settings.day)
  await say('Shaping the ground')
  await pause()
  const ground = makeGround(geo, plan, settings.seed, quality, settings.film)
  scene.add(ground.mesh)
  const air = makeSky(rd, quality),
    sun = sunlight(scene, {
      film: settings.film,
      ...(smooth ? { sizes: [1024, 1536, 2048], interval: 0.107 } : high ? { interval: 0.031 } : {}),
    })
  const post = picture(rd, air, {
    sun,
    quality,
    roofs: plan.roofs,
    film: settings.film,
    fstop: settings.fstop ?? (smooth ? 0 : 2.1),
  })
  ground.uniforms.uFront = air.uniforms.uFront
  await say('Growing the trees')
  await pause()
  const trees = forest(rd, ground, {
    sun,
    film: settings.film,
    ...(smooth ? { near: 29, mid: 88, pixels: 128 } : high ? { near: 56, mid: 157, pixels: 224 } : {}),
  })
  populate(trees, geo, ground, plan, { reach: smooth ? 1800 : 2500, seed: settings.seed })
  for (const t of plan.trees) trees.add(t.k, t.x, t.z, t.h, t.w || 1, (t.x * 0.137 + t.z * 0.071 + 99) % 1)
  const blades = grass(ground, quality, settings.seed, settings.film)
  scene.add(blades.group)
  sun.onCascade((i) => {
    trees.cascade(i)
    ground.mesh.visible = i < 2
  })
  scene.add(trees.group)
  const W = {
    id,
    settings,
    rd,
    crowd: null,
    floor: ground.height,
    scene,
    cam,
    geo,
    plan,
    ground,
    air,
    sun,
    post,
    trees,
    tick: [],
    time: 0,
  }
  await recipe.dress?.(W, say)
  trees.plant()
  await say('Following the streams')
  W.water = waters(ground, air, post.common, {
    quality,
    film: settings.film,
    seed: settings.seed,
    maxSize: rd.capabilities.maxTextureSize,
    prepare(reflecting, mirror) {
      // The shadow pass leaves the forest in cascade order. Restore the
      // viewer geometry before using the same scene from below the water.
      trees.after()
      if (reflecting) trees.reflect(mirror)
      ground.mesh.visible = true
      blades.group.visible = !reflecting
    },
  })
  W.waterScene = W.water
  W.prepareFilm = (poses) => {
    trees.prepareFilm?.(poses)
    W.crowd?.prepareFilm?.(poses)
    scene.traverse((object) => object.userData.prepareFilm?.(poses))
    sun.refresh()
    post.forget()
  }
  W.weather = Object.hasOwn(skies, settings.weather) ? settings.weather : 'coastal'
  W.lightVersion = 0
  post.mist.uFarH.value = ground.uniforms.uFar.value
  post.mist.uFarSpan.value = ground.uniforms.uFarSpan.value
  let when = 0,
    weatherTime
  const valley = []
  for (let z = -300; z <= 300; z += 50) for (let x = -300; x <= 300; x += 50) valley.push(ground.height(x, z))
  valley.sort((a, b) => a - b)
  post.mist.uGroundY.value = valley[Math.floor(valley.length * 0.095)]

  function weather(reset = false) {
    weatherTime = G.uTime.value = W.time
    const sky = (W.conditions = weatherAt(W.weather, W.time))
    G.uWind.value.set(sky.x, sky.z, sky.wind)
    G.uDrift.value.set(sky.driftX, sky.driftZ)
    G.uAdvection.value.set(sky.vx, sky.vz)
    G.uRain.value = sky.rain
    G.uWet.value = sky.wet
    G.uCloudy.value = sky.cloud
    if (reset) {
      trees.shade()
      air.update(scene, ground.shadeHills(), sky)
    } else air.weather(scene, sky)
    post.mist.uMist.value = W.mist ?? sky.mist + sky.morning * soft(0.42, 0.06, G.uSun.value.y) ** 2
  }
  W.setTime = (date) => {
    when = date
    G.uSun.value.copy(sunAt(date, geo.lat, geo.lng))
    const y = G.uSun.value.y
    weather(true)
    sun.refresh()
    W.lightVersion++
    // cool still mornings hold mist on the flat; the lens opens as the light goes
    post.finish.uExposure.value = 0.56 * (1 + 2.1 * soft(0.42, 0.02, y) + 7 * soft(0.03, -0.14, y))
    post.forget()
  }
  W.setConditions = ({ day, weather, hour = W.hour }) => {
    if (day) plan.start = siteDay(plan.start, day)
    if (Object.hasOwn(skies, weather)) W.weather = weather
    W.setHour(hour)
  }
  W.setHour = (h) => {
    if (!Number.isFinite(h)) throw new Error('Expected a local hour')
    W.hour = h
    W.setTime(Date.parse(plan.start.day + 'T00:00:00Z') + (h - plan.start.offset) * 36e5)
  }
  W.view = (x, up, z, X, UP, Z, fov = 42) => {
    cam.fov = fov
    cam.position.set(x, ground.height(x, z) + up, z)
    const aim = new THREE.Vector3(X, ground.height(X, Z) + UP, Z)
    cam.focus = cam.position.distanceTo(aim)
    cam.lookAt(aim)
    cam.updateProjectionMatrix()
    post.forget()
  }
  W.refresh = () => W.setTime(when)
  W.size = (w, h, r = ratio) => {
    const pixels = smooth ? 920000 : high ? 4200000 : 1950000
    const scale = r ?? Math.min(devicePixelRatio, high ? 2 : 1.55, Math.sqrt(pixels / (w * h)))
    const width = Math.max(2, Math.round(w * scale)),
      height = Math.max(2, Math.round(h * scale))
    rd.setSize(width, height, false)
    cam.aspect = width / height
    cam.updateProjectionMatrix()
    post.size(width, height)
  }
  const look = new THREE.Vector3(),
    was = new THREE.Vector3(),
    wq = new THREE.Quaternion()
  W.frame = (dt, target = null) => {
    G.uViewportHeight.value = target?.height || rd.domElement.height
    W.time += dt
    rd.info.reset()
    if (weatherTime !== W.time) weather()
    air.shadow.move()
    const up = Math.max(0.3, cam.position.y - ground.height(cam.position.x, cam.position.z)),
      n = Math.min(4, Math.max(0.12, up * 0.05))
    if (settings.film || Math.abs(cam.near / n - 1) > 0.1) cam.near = n
    cam.updateProjectionMatrix()
    cam.updateMatrixWorld()
    cam.getWorldDirection(look)
    for (const f of W.tick) f(dt, W)
    ground.update(cam)
    blades.update(cam, up)
    trees.update(cam, Math.min(2.4, 0.9 / Math.tan((cam.fov * Math.PI) / 360) / 2.2))
    sun.update(cam.position, look, ground.height, Math.min(3, Math.max(1, up / 22)), post.fresh)
    if (post.fresh) W.water.userData.mirror.invalidate()
    const still = was.distanceTo(cam.position) < 0.002 && Math.abs(wq.dot(cam.quaternion)) > 0.999999
    was.copy(cam.position)
    wq.copy(cam.quaternion)
    // shadows change which trees they need as they're drawn; put the viewer's back before the picture
    trees.after()
    ground.mesh.visible = true
    post.draw(scene, W.waterScene, cam, { still, frozen: dt === 0, target })
  }
  return W
}
