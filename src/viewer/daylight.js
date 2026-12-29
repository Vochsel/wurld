import { rainAt, siteDay } from '../engine/conditions.js'
import { sunAt } from '../engine/sun.js'
import { clamp } from '../engine/curves.js'

export function clockLabel(minutes) {
  const hour = Math.floor(minutes / 60) % 24
  return (hour % 12 || 12) + ':' + String(minutes % 60).padStart(2, '0') + (hour < 12 ? ' am' : ' pm')
}

const bearings = [
  'N',
  'NNE',
  'NE',
  'ENE',
  'E',
  'ESE',
  'SE',
  'SSE',
  'S',
  'SSW',
  'SW',
  'WSW',
  'W',
  'WNW',
  'NW',
  'NNW',
]
export function weatherLabel(state, position) {
  // Wind names describe its source. The local z axis points south.
  const index = Math.round((Math.atan2(-state.x, state.z) * 8) / Math.PI)
  const wind = bearings[(index + 16) % 16] + ' wind · ' + Math.round(state.speed * 3.6) + ' km/h'
  const amount = rainAt(state, position)
  let rain = 'No rain'
  if (amount > 0.008) rain = 'Rain · ' + (amount * 12).toFixed(1) + ' mm/h'
  else if (state.front >= 0)
    rain = state.front < 38 ? 'Shower approaching' : state.front < 88 ? 'Clearing' : 'Sunbreak'
  return [wind, rain]
}

export function daylightBounds({ day, offset }, lat, lng) {
  const t = Date.parse(day + 'T00:00:00Z') - offset * 36e5
  let start = 1440,
    end = 0,
    top = -1,
    noon = 720
  for (let m = 0; m < 1440; m += 3) {
    const y = sunAt(t + m * 6e4, lat, lng).y
    if (y > top) {
      noon = m
      top = y
    }
    if (y < 0.002) continue
    start = Math.min(m, start)
    end = m
  }
  if (end - start < 6) return [0, 720, 1439]
  return [start, noon, end]
}

// night: let the slider run round the clock. A landscape without the sun is
// dark, while a street has its lamps.
export function daylight(W, onChange, { night = false } = {}) {
  const slider = document.getElementById('hour')
  const clock = document.querySelector('#clock time')
  const output = document.querySelector('#day output')
  const calendar = document.getElementById('calendar')
  const sky = document.getElementById('weather')
  const panel = sky.closest('.panel')
  const wind = document.getElementById('wind'),
    rain = document.getElementById('rain')
  calendar.value = W.plan.start.day
  sky.value = W.weather
  let pending,
    last = -Infinity,
    reading = -Infinity,
    min,
    max,
    presets
  function resetRange() {
    const date = siteDay(W.plan.start, calendar.value)
    const [rise, noon, set] = daylightBounds(date, W.geo.lat, W.geo.lng)
    slider.min = min = night ? 0 : rise
    slider.max = max = night ? 1439 : set
    // Evening is the last warm light over land, and just after lighting-up time in a street.
    presets = [Math.min(rise + 94, noon), noon, night ? Math.min(set + 24, 1439) : Math.max(noon, set - 58)]
  }
  function label(value) {
    output.value = clock.textContent = clockLabel(value)
    slider.setAttribute('aria-valuetext', clockLabel(+slider.value))
    slider.style.setProperty('--pct', (100 * (slider.value - min)) / (max - min) + '%')
  }
  resetRange()
  const minutes = Math.round(W.hour * 60) % 1440
  slider.value = clamp(minutes, min, max)
  label(minutes)
  const change = (m) => {
    slider.value = m
    label(m)
    pending = m / 60
  }
  document.querySelectorAll('#times button').forEach((b, i) => (b.onclick = () => change(presets[i])))
  slider.oninput = () => change(+slider.value)
  calendar.onchange = () => {
    if (!calendar.validity.valid) {
      calendar.value = W.plan.start.day
      return
    }
    const hour = pending ?? W.hour
    resetRange()
    if (hour * 60 < min || hour * 60 > max) change(clamp(Math.round(hour * 60), min, max))
    else {
      pending = hour
      label(Math.round(hour * 60))
    }
  }
  // The slider only displays minutes. Changing weather must preserve the
  // exact hour, including a scripted value outside the daylight interval.
  sky.onchange = () => {
    pending ??= W.hour
  }
  return function apply(now, force = false) {
    if (!panel.hidden && (now - reading > 350 || pending != null)) {
      const state = weatherLabel(W.conditions, W.cam.position)
      wind.textContent = state[0]
      rain.textContent = state[1]
      reading = now
    }
    // Updating the sky regenerates the specular environment. Coalesce rapid
    // inputs and always render the last value, even after the panel closes.
    if (pending == null || (!force && now - last < 75)) return
    last = now
    const hour = pending,
      time = hour !== W.hour
    pending = undefined
    const day = calendar.value,
      weather = sky.value
    const changed = day !== W.plan.start.day,
      conditions = weather !== W.weather
    W.setConditions({ hour, day: changed ? day : undefined, weather })
    reading = -Infinity
    if (time) onChange('hour', Number(W.hour.toFixed(5)))
    if (changed) onChange('day', W.plan.start.day)
    if (conditions) onChange('weather', W.weather)
  }
}
