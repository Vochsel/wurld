// Earth, as the way in and out of a place that is somewhere real. Loaded only
// when asked for. A sphere traced in a fragment shader on its own canvas over
// the scene: the day side, a drifting cloud layer and a thin rim of air.
// Pictures: public/earth, made by scripts/build-media.mjs (see credits.html).

const RADIUS = 6371000
const NEAR = 30000
const FAR = 15000000

const VERTEX = `attribute vec2 p; varying vec2 v; void main(){ v = p; gl_Position = vec4(p, 0., 1.); }`
const FRAGMENT = `precision highp float;
varying vec2 v;
uniform sampler2D day, clouds;
uniform vec2 view;      // longitude, latitude the camera is over, radians
uniform float distance; // from the centre, in radii
uniform float aspect, time, tanHalf;
uniform vec3 sun;
const float PI = 3.14159265;
vec2 lonLat(vec3 n){ return vec2(atan(n.x, n.z), asin(clamp(n.y, -1., 1.))); }
void main(){
  // The camera looks at the centre; its own axes turn with where it is over.
  float cl = cos(view.y), sl = sin(view.y), co = cos(view.x), so = sin(view.x);
  vec3 out_ = vec3(cl * so, sl, cl * co);
  vec3 east = vec3(co, 0., -so);
  vec3 north = cross(out_, east);
  vec3 eye = out_ * distance;
  vec3 ray = normalize(-out_ + (east * v.x * aspect + north * v.y) * tanHalf);
  float b = dot(eye, ray), c = dot(eye, eye) - 1.;
  float h = b * b - c;
  // How near the ray passes the surface, for the rim of air.
  float miss = sqrt(max(0., dot(eye, eye) - b * b)) - 1.;
  vec3 colour = vec3(.012, .02, .035);
  float glow = exp(-max(miss, 0.) * 46.) * .55;
  if (h > 0.) {
    vec3 n = eye + ray * (-b - sqrt(h));
    vec2 ll = lonLat(n);
    vec2 uv = vec2(ll.x / (2. * PI) + .5, .5 - ll.y / PI);
    vec3 land = texture2D(day, uv).rgb;
    float cloud = texture2D(clouds, vec2(uv.x + time * .00035, uv.y)).r;
    float light = clamp(dot(n, sun) * 1.35 + .28, .04, 1.);
    colour = mix(land, vec3(1.), cloud * .82) * light;
    float rim = pow(1. - max(0., dot(n, -ray)), 3.2);
    colour += vec3(.32, .52, .86) * rim * (.25 + .75 * light);
  } else colour += vec3(.32, .52, .86) * glow;
  gl_FragColor = vec4(pow(colour, vec3(.92)), 1.);
}`

export interface Globe {
  /** `out` rising from the place, `orbit` free above it, `in` coming back; null on the ground. */
  readonly phase: 'out' | 'orbit' | 'in' | null
  /** How much of the scene Earth hides, 0 to 1. */
  readonly opacity: number
  /** Metres above the ground. */
  readonly altitude: number
  start(out: boolean, skip: boolean): void
  /** A frame; false when on the ground. */
  tick(dt: number): boolean
}

function picture(url: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const image = new Image()
    image.onload = () => resolve(image)
    image.onerror = () => reject(new Error(`${url} did not load`))
    image.src = url
  })
}

export async function makeGlobe(canvas: HTMLCanvasElement, marker: HTMLElement, site: { lat: number; lng: number }): Promise<Globe> {
  const index = await fetch('earth/index.json').then((r) => (r.ok ? r.json() : Promise.reject(new Error('Earth pictures are missing'))))
  const [day, clouds] = await Promise.all([picture(`earth/${index.day}`), picture(`earth/${index.clouds}`)])
  const gl = canvas.getContext('webgl', { antialias: false, alpha: false })
  if (!gl) throw new Error('WebGL is unavailable')
  const compile = (type: number, source: string) => {
    const shader = gl.createShader(type)!
    gl.shaderSource(shader, source)
    gl.compileShader(shader)
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) ?? 'shader')
    return shader
  }
  const program = gl.createProgram()!
  gl.attachShader(program, compile(gl.VERTEX_SHADER, VERTEX))
  gl.attachShader(program, compile(gl.FRAGMENT_SHADER, FRAGMENT))
  gl.linkProgram(program)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program) ?? 'program')
  gl.useProgram(program)
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW)
  gl.enableVertexAttribArray(0)
  gl.bindAttribLocation(program, 0, 'p')
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0)
  const limit = gl.getParameter(gl.MAX_TEXTURE_SIZE) as number
  const texture = (unit: number, image: HTMLImageElement) => {
    // A picture wider than the GPU takes is drawn smaller first.
    let source: TexImageSource = image
    if (image.width > limit) {
      const small = document.createElement('canvas')
      small.width = limit
      small.height = limit / 2
      small.getContext('2d')!.drawImage(image, 0, 0, small.width, small.height)
      source = small
    }
    gl.activeTexture(gl.TEXTURE0 + unit)
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture())
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, source)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
    const pot = (n: number) => (n & (n - 1)) === 0
    if (!pot(source.width as number) || !pot(source.height as number)) gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
  }
  texture(0, day)
  texture(1, clouds)
  const uniform = (name: string) => gl.getUniformLocation(program, name)
  gl.uniform1i(uniform('day'), 0)
  gl.uniform1i(uniform('clouds'), 1)

  const rad = Math.PI / 180
  const home: [number, number] = [site.lng * rad, site.lat * rad]
  const TAN = Math.tan(20 * rad)
  let phase: Globe['phase'] = null
  let opacity = 0
  let altitude = NEAR
  let view: [number, number] = [...home]
  let from: { altitude: number; view: [number, number] } | null = null
  let t = 0
  let time = 0
  const pointers = new Map<number, [number, number]>()

  canvas.addEventListener('pointerdown', (e) => {
    if (phase !== 'orbit') return
    canvas.setPointerCapture(e.pointerId)
    pointers.set(e.pointerId, [e.clientX, e.clientY])
  })
  canvas.addEventListener('pointermove', (e) => {
    const p = pointers.get(e.pointerId)
    if (!p || phase !== 'orbit') return
    // A drag turns the planet under the pointer: slower when close.
    const scale = ((altitude / RADIUS) * TAN * 2) / Math.max(1, canvas.clientHeight)
    if (pointers.size === 2) {
      const other = [...pointers.values()].find((o) => o !== p)!
      const a = Math.hypot(p[0] - other[0], p[1] - other[1])
      const b = Math.hypot(e.clientX - other[0], e.clientY - other[1])
      if (a > 5 && b > 5) altitude = Math.min(FAR * 1.6, Math.max(NEAR * 4, (altitude * a) / b))
    } else {
      view[0] -= ((e.clientX - p[0]) * scale) / Math.max(0.2, Math.cos(view[1]))
      view[1] = Math.min(1.45, Math.max(-1.45, view[1] + (e.clientY - p[1]) * scale))
    }
    p[0] = e.clientX
    p[1] = e.clientY
  })
  for (const name of ['pointerup', 'pointercancel', 'lostpointercapture'] as const) canvas.addEventListener(name, (e) => pointers.delete(e.pointerId))
  canvas.addEventListener(
    'wheel',
    (e) => {
      e.preventDefault()
      if (phase === 'orbit') altitude = Math.min(FAR * 1.6, Math.max(NEAR * 4, altitude * Math.exp(Math.min(240, Math.max(-240, e.deltaY)) * 0.0016)))
    },
    { passive: false },
  )

  function draw() {
    const width = Math.round(canvas.clientWidth * Math.min(2, devicePixelRatio))
    const height = Math.round(canvas.clientHeight * Math.min(2, devicePixelRatio))
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width
      canvas.height = height
    }
    gl!.viewport(0, 0, width, height)
    gl!.uniform2f(uniform('view'), view[0], view[1])
    gl!.uniform1f(uniform('distance'), 1 + altitude / RADIUS)
    gl!.uniform1f(uniform('aspect'), width / height)
    gl!.uniform1f(uniform('tanHalf'), TAN)
    gl!.uniform1f(uniform('time'), time)
    // Lit from over the viewer's left shoulder, wherever they are.
    const [lon, lat] = [view[0] - 0.7, view[1] * 0.5 + 0.25]
    gl!.uniform3f(uniform('sun'), Math.cos(lat) * Math.sin(lon), Math.sin(lat), Math.cos(lat) * Math.cos(lon))
    gl!.drawArrays(gl!.TRIANGLES, 0, 3)

    // The place's marker: its point on the sphere seen through the same camera.
    const [cl, sl, co, so] = [Math.cos(view[1]), Math.sin(view[1]), Math.cos(view[0]), Math.sin(view[0])]
    const out = [cl * so, sl, cl * co]
    const east = [co, 0, -so]
    const north = [out[1] * east[2] - out[2] * east[1], out[2] * east[0] - out[0] * east[2], out[0] * east[1] - out[1] * east[0]]
    const n = [Math.cos(home[1]) * Math.sin(home[0]), Math.sin(home[1]), Math.cos(home[1]) * Math.cos(home[0])]
    const d = 1 + altitude / RADIUS
    const rel = [n[0] - out[0] * d, n[1] - out[1] * d, n[2] - out[2] * d]
    const depth = -(rel[0] * out[0] + rel[1] * out[1] + rel[2] * out[2])
    const facing = n[0] * out[0] + n[1] * out[1] + n[2] * out[2] > 1 / d
    const x = (rel[0] * east[0] + rel[1] * east[1] + rel[2] * east[2]) / (depth * TAN * (width / height))
    const y = (rel[0] * north[0] + rel[1] * north[1] + rel[2] * north[2]) / (depth * TAN)
    marker.hidden = !(phase === 'orbit' && facing && Math.abs(x) < 1 && Math.abs(y) < 1)
    marker.style.left = 50 + 50 * x + '%'
    marker.style.top = 50 - 50 * y + '%'
  }

  return {
    get phase() {
      return phase
    },
    get opacity() {
      return opacity
    },
    get altitude() {
      return altitude
    },
    start(out, skip) {
      canvas.hidden = false
      t = skip ? 1 : 0
      if (out) {
        phase = 'out'
        altitude = NEAR
        view = [...home]
      } else {
        phase = 'in'
        from = { altitude, view: [...view] }
      }
    },
    tick(dt) {
      if (!phase) return false
      time += dt
      const ease = (x: number) => x * x * (3 - 2 * x)
      if (phase === 'out') {
        t = Math.min(1, t + dt / 4.2)
        altitude = NEAR * Math.pow(FAR / NEAR, ease(t))
        opacity = Math.min(1, t * 5)
        if (t === 1) phase = 'orbit'
      } else if (phase === 'in' && from) {
        t = Math.min(1, t + dt / 3.6)
        const s = ease(t)
        altitude = from.altitude * Math.pow(NEAR / from.altitude, s)
        // The short way round to the place.
        let turn = home[0] - from.view[0]
        turn -= 2 * Math.PI * Math.round(turn / (2 * Math.PI))
        const k = ease(Math.min(1, t * 1.6))
        view = [from.view[0] + turn * k, from.view[1] + (home[1] - from.view[1]) * k]
        opacity = Math.min(1, (1 - t) * 5)
        if (t === 1) {
          phase = null
          opacity = 0
          canvas.hidden = true
          marker.hidden = true
        }
      } else opacity = 1
      canvas.style.opacity = String(opacity)
      if (phase) draw()
      return true
    },
  }
}
