// Heights in metres above sea level. The two layers have independent
// coverage: a field of convective clouds and a much lower rain deck.
export const skies = {
  clear: {
    label: 'Clear',
    cloud: 0.14,
    haze: 0.78,
    wind: 0.24,
    wet: 0.06,
    mist: 0.009,
    morning: 0.041,
    base: 1680,
    depth: 970,
    cirrus: 0.16,
  },
  coastal: {
    label: 'Scattered cloud',
    cloud: 0.387,
    haze: 1,
    wind: 0.36,
    wet: 0.09,
    mist: 0.017,
    morning: 0.218,
    base: 1350,
    depth: 1620,
    cirrus: 0.64,
  },
  mist: {
    label: 'Valley mist',
    cloud: 0.225,
    haze: 1.13,
    wind: 0.13,
    wet: 0.46,
    mist: 0.486,
    morning: 0.537,
    base: 1150,
    depth: 980,
    cirrus: 0.32,
  },
  overcast: {
    label: 'Overcast',
    cloud: 0.72,
    haze: 1.3,
    wind: 0.41,
    wet: 0.17,
    mist: 0.036,
    morning: 0.173,
    base: 770,
    depth: 1280,
    cirrus: 0.38,
    deck: 0.824,
  },
  passing: {
    label: 'Passing shower',
    cloud: 0.462,
    haze: 1.11,
    wind: 0.52,
    wet: 0.19,
    mist: 0.038,
    morning: 0.153,
    base: 1060,
    depth: 1860,
    cirrus: 0.57,
  },
  rain: {
    label: 'Steady rain',
    cloud: 0.78,
    haze: 1.38,
    wind: 0.54,
    wet: 0.96,
    mist: 0.081,
    morning: 0.187,
    base: 640,
    depth: 1450,
    cirrus: 0.28,
    deck: 0.99,
  },
  showers: {
    label: 'After rain',
    cloud: 0.655,
    haze: 1.15,
    wind: 0.54,
    wet: 0.91,
    mist: 0.043,
    morning: 0.127,
    base: 926,
    depth: 1400,
    cirrus: 0.18,
    deck: 0.681,
  },
}

const ease = (a, b, x) => {
  const t = Math.max(0, Math.min(1, (x - a) / (b - a)))
  return t * t * (3 - 2 * t)
}

// A condensed passage of a shower. The deck arrives before the drops.
// Surfaces stay wet well into the sunny interval. No state accumulates
// between frames, so a seek or an offline exposure gives the same result.
export const shower = { period: 126, onset: 17, end: 71, ramp: 20, delay: 0.026, spread: 0.042 }
const phase = (seconds) => seconds - shower.period * Math.floor(seconds / shower.period)
const pulse = (t, rate) =>
  rate * ease(shower.onset, shower.onset + shower.ramp, t) * ease(shower.end, shower.end - shower.ramp, t)

// Match the precipitation at the camera to the band in the sky, on
// the water and between trees. A ridge upwind gets the shower first.
export function rainAt(state, position) {
  if (!position || state.front < 0) return state.rain
  const lag = (0.8 * position.x + 0.6 * position.z) * shower.delay
  return pulse(phase(state.front - lag / (1 + shower.spread * Math.abs(lag))), state.rate)
}

export function weatherAt(key, seconds) {
  if (!Object.hasOwn(skies, key)) key = 'coastal'
  const profile = skies[key]
  let { wet, deck = 0 } = profile,
    rain = 0,
    front = -1,
    rate = 0
  if (profile === skies.passing) {
    const t = phase(seconds),
      angle = (t * 2 * Math.PI) / shower.period
    deck = ease(1, 29, t) * ease(88, 58, t)
    front = t
    rate = 0.85 + 0.11 * Math.sin(angle * 7) + 0.04 * Math.cos(angle * 18)
    rain = pulse(t, rate)
    wet += 0.79 * ease(18, 36, t) * ease(125, 67, t)
  }
  if (profile === skies.rain)
    rain = 0.71 + 0.12 * Math.sin(seconds * 0.128) + 0.065 * Math.cos(seconds * 0.45)

  // Integrate a prevailing wind with a slow veer and a gust component
  // analytically. Multiplying an instantaneous direction by elapsed time
  // would make far clouds and shadows jump backwards as the breeze turns.
  const t = seconds,
    speed = 3.6 + profile.wind * 15
  const a = t * 0.047,
    b = t * 0.164,
    c = t * 0.39
  let cross = 0.158 * Math.sin(a) + 0.044 * Math.sin(b)
  let along = 1 + 0.118 * Math.sin(b) + 0.053 * Math.sin(c)
  let side = (0.158 * (1 - Math.cos(a))) / 0.047 + (0.044 * (1 - Math.cos(b))) / 0.164
  let ahead = t + (0.118 * (1 - Math.cos(b))) / 0.164 + (0.053 * (1 - Math.cos(c))) / 0.39
  if (front >= 0) {
    // A squall arrives a little ahead of peak rain. Its excess speed
    // and change in bearing integrate to zero over a whole cycle.
    const omega = (2 * Math.PI) / shower.period,
      phi = omega * front
    along += 0.346 * Math.sin(phi)
    cross += 0.104 * Math.cos(phi)
    ahead += (0.346 * (1 - Math.cos(phi))) / omega
    side += (0.104 * Math.sin(phi)) / omega
  }
  const scale = Math.hypot(cross, along)
  const vx = speed * (0.8 * along - 0.6 * cross),
    vz = speed * (0.6 * along + 0.8 * cross)
  return {
    ...profile,
    key,
    wet,
    deck,
    rain,
    front,
    rate,
    wind: profile.wind * scale,
    speed: speed * scale * 0.33,
    vx,
    vz,
    x: vx / (speed * scale),
    z: vz / (speed * scale),
    driftX: speed * (0.8 * ahead - 0.6 * side),
    driftZ: speed * (0.6 * ahead + 0.8 * side),
  }
}

// A world can provide either a fixed solar offset or an IANA time zone.
// Daylight is evaluated in local civil time at the site, even when viewed
// on a machine in another time zone.
export function siteDay(start, value) {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) return { ...start }
  const time = Date.parse(value + 'T12:00:00Z')
  if (!Number.isFinite(time) || new Date(time).toISOString().slice(0, 10) !== value) return { ...start }
  let offset = start.offset
  if (start.zone) {
    const fmt = new Intl.DateTimeFormat('en-GB', { timeZone: start.zone, timeZoneName: 'longOffset' })
    const text = fmt.formatToParts(time).find((p) => p.type === 'timeZoneName')?.value
    const parts = /^GMT([+-])(\d\d):(\d\d)$/.exec(text)
    if (parts) offset = (+parts[2] + parts[3] / 60) * (parts[1] === '-' ? -1 : 1)
    else if (text === 'GMT') offset = 0
  }
  return { ...start, day: value, offset }
}

// The same conditions as src/kit/scene.js takes them: one figure for cloud, and
// the wind as km/h and the bearing it comes from. The local z axis points south.
export function outlook(state) {
  return {
    name: skies[state.key].label,
    temp: 22,
    cloud: Math.min(1, state.cloud * 0.9 + state.deck * 0.5),
    rain: state.rain,
    snow: 0,
    fog: state.key === 'mist',
    storm: false,
    wind: state.speed * 3.6,
    from: ((Math.atan2(-state.x, state.z) * 180) / Math.PI + 360) % 360,
  }
}

// Minutes since Monday began. It decides who is in a venue.
export const weekMinutes = (day, hour) =>
  ((new Date(day + 'T00:00:00Z').getUTCDay() + 6) % 7) * 1440 + hour * 60
