// A lofted body, greenhouse and trim around the traffic simulation's
// wheelbase. Keep wheel centres and slots identical to the live model.
import * as THREE from 'three'
import { cabin } from '../world/cabin.js'
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js'

const { sin, cos, abs, PI, max } = Math
const lerp = (a, b, t) => a + (b - a) * t
const signs = [-1, 1]

function build(q, add, glazed, driverSide) {
  const L = q.L / 2,
    W = q.W / 2,
    [a, b, c, d] = q.cab
  const van = q.two,
    truck = q.tray,
    touring = !truck && q.r > 0.35
  const paint = 0,
    glass = 1,
    rubber = 2,
    head = 3,
    tail = 4,
    trim = 5,
    enamel = 6,
    rim = 7,
    seal = 8
  const profile = van ? enamel : paint
  function block(x, y, z, w, h, l, material, r = 0, angle = 0, hub) {
    const g = r ? new RoundedBoxGeometry(w, h, l, 1, r) : new THREE.BoxGeometry(w, h, l)
    add(g.rotateX(angle).translate(x, y, z), material, hub)
  }
  function tube(path, r, material) {
    const pts = path.map((p) => new THREE.Vector3(...p))
    add(new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts), Math.max(3, path.length * 2), r, material === paint ? 7 : 5), material)
  }
  // Consecutive patches share boundary positions. Surface normals are
  // smoothed within each panel, with hard creases only at the joins.
  function patch(m, n, sample, material, reverse = false) {
    const coords = [],
      ix = []
    for (let j = 0; j <= n; j++)
      for (let i = 0; i <= m; i++) {
        coords.push(...sample(i / m, j / n, i))
        if (j === n || i === m) continue
        const a = j * (m + 1) + i,
          b = a + m + 1
        if (reverse) ix.push(a, b, a + 1, a + 1, b, b + 1)
        else ix.push(a, a + 1, b, a + 1, b + 1, b)
      }
    const g = new THREE.BufferGeometry()
    g.setAttribute('position', new THREE.Float32BufferAttribute(coords, 3))
    g.setIndex(ix)
    g.computeVertexNormals()
    add(g, material)
  }

  const waist = (z) => a[1] - 0.033 - 0.095 * (z / L) ** 8 - 0.12 * max(0, z / L) ** 4 + 0.013 * cos(z * 2.2)
  const span = (z) => W * (0.975 - 0.046 * (z / L) ** 8 - 0.123 * (z / L) ** 34)
  const low = 0.189
  const flank = (z, y) => {
    const v = (y - low) / (waist(z) - low)
    return span(z) + 0.034 * sin(v * PI * 1.09) - 0.049 * (1 - v) ** 2 + 0.008 * sin(v * PI * 3)
  }
  const shoulder = (u, z) => waist(z) + 0.058 * (1 - u ** 12) + 0.032 * (1 - u * u)
  const deck = (u, z) => [u * flank(z, waist(z)), shoulder(u, z), z]
  const foot = q.r + 0.047
  const edge = [
    [-L, low],
    [-L + 0.061, low],
    [-L + 0.192, low],
  ]
  for (const z of [-q.axle, q.axle]) {
    edge.push([z - foot - 0.085, low], [z - foot, low])
    for (let i = 0; i <= 16; i++) {
      const t = (PI * i) / 16
      edge.push([z - cos(t) * foot, q.r + sin(t) * foot])
    }
    edge.push([z + foot, low], [z + foot + 0.085, low])
  }
  edge.push([L - 0.192, low], [L - 0.061, low], [L, low])
  for (const s of signs) {
    patch(
      edge.length - 1,
      6,
      (_, v, i) => {
        const [z, h] = edge[i],
          y = lerp(h, waist(z), v)
        return [s * flank(z, y), y, z]
      },
      paint,
      s > 0
    )
    // Rolled sill, body line, cut lines and recessed door handles.
    const run = q.axle - foot
    block(s * (W - 0.016), low + 0.054, 0, 0.043, 0.086, run * 2 - 0.056, seal, 0.016)
    tube(
      Array.from({ length: 13 }, (_, i) => {
        const z = (i / 6 - 1) * (L - 0.18)
        return [s * flank(z, waist(z)), waist(z), z]
      }),
      0.012,
      profile
    )
    for (const z of [a[0] + 0.19, q.bars.at(-1), d[0] - 0.113]) {
      const lower = abs(z) > run ? q.r + 0.055 + Math.sqrt(max(0, foot ** 2 - (abs(z) - q.axle) ** 2)) : low + 0.1
      const h = waist(z)
      if (h > lower)
        tube(
          [lower, (h + lower) * 0.5, h].map((y) => [s * flank(z, y), y, z]),
          0.0055,
          seal
        )
      if (z >= d[0] - 0.13) continue
      block(s * flank(z + 0.18, h - 0.079), h - 0.079, z + 0.18, 0.036, 0.03, 0.177, rim, 0.013)
    }
    for (const z of [-q.axle, q.axle]) {
      const points = Array.from({ length: 17 }, (_, i) => {
        const t = (i * PI) / 16,
          u = z - cos(t) * foot,
          y = q.r + sin(t) * foot
        return [s * flank(u, y), y, u]
      })
      tube(points, touring || van ? 0.021 : 0.013, touring ? seal : paint)
      // Return the lip all the way to the liner. A flat inner disc alone
      // leaves a strip of daylight at oblique angles, especially on slopes.
      const liner = s*(W-.275)
      const sill = u => [s*flank(u,low),low,u]
      points.unshift(sill(z-foot))
      points.push(sill(z+foot))
      patch(points.length-1, 1, (_,v,i) => {
        const [x,h,u] = points[i]
        return [lerp(x,liner,v),h,u]
      }, seal, s<0)
      patch(16,1,(_,v,i) => {
        const [,h,u] = points[i+1]
        return [liner,lerp(low,h,v),u]
      }, seal, s>0)
    }
  }

  if (glazed) cabin(q,driverSide,add,block,tube)
  // Roof and curved glass, with a narrower crown than sill.
  function window(u, v, s) {
    const r = lerp(a[0], b[0], v),
      f = lerp(d[0], c[0], v),
      z = lerp(r, f, u)
    const top = lerp(b[1], c[1], u) + 0.025 * sin(PI * u)
    const x = span(z) - 0.036 - v * (van ? 0.065 : 0.159) + 0.033 * sin(v * PI)
    const y = lerp(shoulder(0.951, z) - 0.012, top, v)
    return [s * x, y, z]
  }
  const panes = van ? [0, 0.278, 0.58, 0.806, 1] : truck ? [0, 0.4, 1] : touring ? [0, 0.198, 0.551, 1] : [0, 0.537, 1]
  for (const side of signs) {
    patch(16, 6, (u, v) => window(u, v, side), glass, side > 0)
    for (const t of panes) {
      const end = t === 0 || t === 1
      const radius = end ? (t === 0 ? 0.064 : 0.037) : 0.034
      tube(
        Array.from({ length: 6 }, (_, i) => window(t, i / 5, side)),
        radius,
        end ? profile : seal
      )
    }
    for (const h of [0.014, 0.99])
      tube(
        Array.from({ length: 13 }, (_, i) => window(i / 12, h, side)),
        0.018,
        h === 0.99 ? profile : rim
      )
    const x = side * (W + 0.046),
      y = waist(d[0]) + 0.163,
      z = d[0] - 0.159
    block(x, y, z, 0.204, 0.116, 0.147, paint, 0.049)
    block(x, y, z - 0.074, 0.161, 0.086, 0.015, glass, 0.006)
    block(x - side * 0.114, y - 0.052, z, 0.177, 0.044, 0.065, seal, 0.016)
    if (touring || van) {
      const rack = Array.from({ length: 8 }, (_, i) => {
        const [x, y, z] = window(0.05 + (0.9 * i) / 7, 1, side)
        return [x * 0.866, y + 0.093, z]
      })
      tube(rack, 0.024, trim)
      for (const [x, y, z] of [rack[0], rack.at(-1)]) block(x, y - 0.026, z, 0.056, 0.073, 0.132, seal, 0.013)
    }
  }
  for (const side of signs) {
    const edge = side > 0 ? 1 : 0
    patch(
      14,
      6,
      (u, v) => {
        const [x, y, z] = window(edge, v, 1),
          w = 2 * u - 1
        return [x * w, y + (0.026 + 0.033 * v) * (1 - w * w), z + side * 0.073 * (1 - w * w) * (1 - v)]
      },
      glass,
      side < 0
    )
  }
  function crown(u, v) {
    const [x, y, z] = window(v, 1, 1),
      w = u * 2 - 1
    return [x * w, y + 0.059 * (1 - w * w) + 0.031 * (1 - w ** 16) + 0.024 * sin(v * PI), z]
  }
  patch(18, 10, crown, profile, true)
  if (touring || q.L === 4.7)
    patch(
      10,
      6,
      (u, v) => {
        const [x, y, z] = crown(0.126 + 0.748 * u, 0.411 + 0.491 * v)
        return [x, y + 0.003, z]
      },
      glass,
      true
    )
  if (glazed) {
    for (const [back, front, material] of [[-L,a[0],paint],[a[0],d[0],seal],[d[0],L,paint]])
      patch(18,8,(u,v) => deck(2*u-1,lerp(back,front,v)),material,true)
  } else patch(18,22,(u,v) => deck(2*u-1,L*(2*v-1)),paint,true)
  if (truck) {
    block(0, a[1] + 0.034, (a[0] - L) / 2, W * 1.747, 0.046, L + a[0] - 0.19, seal, 0.02)
    for (let i = -6; i <= 6; i++) block(i * 0.112, a[1] + 0.061, (a[0] - L) / 2, 0.037, 0.014, L + a[0] - 0.25, trim)
  }

  // Fascias and lamps wrap around the front corners.
  for (const s of signs) {
    const z = s * L,
      y = waist(z),
      nose = s > 0
    // The front and rear panels meet the bonnet and side panels along
    // their actual edges. All brightwork is offset along the curved face.
    function face(x,h,lift=0) {
      const w = Math.min(1,abs(x)/flank(z,Math.min(y,h)))
      const v = Math.min(1,(h-low)/(shoulder(w,z)-low))
      return [x,h,z + s*(lift + (1-w*w)*(.048*sin(PI*v)+.043*(1-v)))]
    }
    patch(18, 8, (u,v) => {
      const w = u*2-1
      const h = lerp(low, shoulder(w,z),v)
      return face(w*flank(z,Math.min(h,y)),h)
    }, paint, !nose)
    const solid = touring || van || truck
    const half = W*(solid ? .48 : .425)
    function grille(centre, width, height, lower) {
      const shape = (u,v,lift) => {
        const w = 2*u-1
        const h = centre + (v-.5)*height*(1-.37*w**12) + w*w*.015
        return face(w*width*(.936+.064*(lower ? 1-v : v)),h,lift)
      }
      patch(14,3,(u,v) => shape(u,v,.013),seal,!nose)
      const n = lower ? 2 : solid ? 4 : 3
      for (let i=1;i<=n;i++)
        tube(Array.from({length:7},(_,j) => shape(.024+.952*j/6,i/(n+1),.021)), lower ? .006 : .008, trim)
      for (const h of [0,1])
        tube(Array.from({length:11},(_,j) => shape(j/10,h,.022)),.009,lower ? seal : rim)
    }
    if (nose) {
      grille(y-.072,half,solid ? .181 : .136,false)
      grille(low+.095,W*.61,.146,true)
      block(0,y-.066,z+.066,.089,.048,.021,rim,.01)
    } else {
      for (const h of [low+.104,y-.221])
        tube(Array.from({length:15},(_,i) => face((i/7-1)*W*.75,h,.011)),.008,seal)
      block(0,y-.083,z-.045,.19,.039,.028,trim,.009)
    }
    // The number plate is rigid, set just proud of its curved recess.
    const plate = nose ? (y+low)*.5-.014 : y-.314
    const centre = face(0,plate,.013)[2]
    block(0,plate,centre,.429,.118,.026,seal,.011)
    block(0,plate,centre+s*.012,.413,.105,.014,enamel,.006)
    for (const j of signs) {
      const slot = nose ? head : tail
      const inner = nose ? half+.009 : W*.45
      const path = (u,v,lift) => {
        const length = nose ? .205 : .259
        const depth = length*(max(0,u-.49)/.51)**2
        const along = z-s*depth
        const h = y-.07 + (nose ? .117 : .078)*u*u + (v-.5)*(.136-.048*u-.035*u**8)
        const t = Math.min(1,u/.53)
        const x = lerp(inner,flank(along,h),t)
        const p = face(j*x,h,lift)
        // Blend into the front wing once we round the edge of the hood.
        p[2] -= s*(depth+lift*(1-Math.cos(t*PI*.5)))
        p[0] += j*lift*Math.sin(t*PI*.5)
        return p
      }
      patch(16,3,(u,v) => path(u,v,.014),nose ? seal : tail, s*j<0)
      for (const [h,r,mat] of [[.05,.008,trim],[.841,.014,slot]]) {
        tube(Array.from({length:15},(_,i) => path(i/14,h,.026)),r,mat)
      }
      if (nose) {
        for (const t of [.17,.373]) {
          const [x,h,depth] = path(t,.421,.033)
          add(new THREE.SphereGeometry(1,10,6).scale(.047,.037,.016).translate(x,h,depth),trim)
          add(new THREE.SphereGeometry(1,10,6).scale(.032,.027,.014).translate(x,h,depth+.012),head)
        }
        const [x,h,depth] = face(j*W*.665,low+.141,.017)
        block(x,h,depth,.154,.084,.042,seal,.019)
        block(x,h,depth+.023,.093,.018,.015,head,.006)
      } else {
        tube(Array.from({length:9},(_,i) => path(.07+.066*i,.434,.026)),.012,enamel)
      }
    }
  }
  block(0, low, 0, 1.19, 0.097, 2 * L - 0.37, seal)
  // The hub attribute lets the motion shader turn only the steered wheels.
  for (const s of signs)
    for (const z of [-q.axle, q.axle]) {
      const x = s * (W - 0.123),
        y = q.r,
        hub = [x, y, z, z > 0 ? 2 : 1]
      function disk(r, h, offset, mat) {
        const g = new THREE.CylinderGeometry(r, r, h, 28).rotateZ(PI / 2)
        add(g.translate(x + s * offset, y, z), mat, hub)
      }
      disk(y, 0.206, 0, rubber)
      disk(y * 0.698, 0.013, 0.101, seal)
      disk(y * 0.54, 0.012, 0.111, trim)
      disk(y * 0.179, 0.026, 0.127, rim)
      for (const [r, w, mat] of [
        [0.852, 0.088, rubber],
        [0.653, 0.043, rim],
      ]) {
        add(new THREE.TorusGeometry(r * y, w * y, 6, 28).rotateY(PI / 2).translate(x + s * 0.108, y, z), mat, hub)
      }
      const count = van ? 7 : truck ? 6 : 5
      for (let i = 0; i < count; i++) {
        const a = (i * PI*2) / count
        const fork = touring || q.L > 4.6
        for (const t of fork ? signs : [0]) {
          const b = a+t*.134
          block(x+s*.126,y+y*.387*cos(b),z+y*.387*sin(b),.02,y*.548,fork ? .019 : .047,rim,0,b+t*.109,hub)
        }
        block(x+s*.142,y+y*.11*cos(a),z+y*.11*sin(a),.009,.014,.014,seal,0,a,hub)
      }
    }
}

function finish(sh, glazed = false) {
  if (glazed) sh.defines.CABIN = 1
  sh.fragmentShader = sh.fragmentShader
    .replace(
      '#include <metalnessmap_fragment>',
      /* glsl */ `
      #include <metalnessmap_fragment>
      #ifdef CABIN
      if(vS>9.5 && vP.a<.5) discard;
      if(vS>8.5){
        float finish=fract(dot(vP.rgb,vec3(43.12,17.047,93.81)));
        roughnessFactor=.71;
        diffuseColor.rgb = vS<9.5 ? mix(vec3(.026,.025,.024),vec3(.148,.107,.076),finish*finish) :
          vS<10.5 ? mix(vec3(.024,.046,.073),vec3(.204,.191,.158),finish) :
          vS<11.5 ? mix(vec3(.237,.103,.063),vec3(.506,.249,.152),finish) : vec3(.024,.015,.011);
      } else
      #endif
      if(vS>7.5) {
        diffuseColor.rgb=vec3(.012,.014,.016);
        roughnessFactor=.44;
      } else if(vS>6.5 || (vS>4.5 && vS<5.5)) {
        metalnessFactor=.78;
        roughnessFactor=.24;
        if(vS>6.5) diffuseColor.rgb *= .55 + .29*fract(vP.r*32.+vP.g*10.);
      } else if(vS<.5) {
        metalnessFactor=.26;
        roughnessFactor=.197;
      }
    `
    )
    .replace(
      '#include <opaque_fragment>',
      /* glsl */ `
      if(vS<1.5) {
        vec3 v=normalize(vViewPosition);
        vec3 ray=inverseTransformDirection(reflect(-v,normal),viewMatrix);
        float fresnel=pow(1.-clamp(dot(normal,v),0.,1.),4.);
        // Clear coat picks up pavement at low angles and the open sky
        // above a broken horizon. Keep reflection directions world-locked.
        float ridge=.07+.083*sin(ray.x*11.+ray.z*19.)+.044*sin(ray.z*26.-ray.x*9.);
        float horizon=smoothstep(ridge-.064,ridge+.054,ray.y);
        float clouds=.5+.3*sin(dot(ray,vec3(6.,28.,11.)))+.18*sin(ray.z*41.+ray.x*12.);
        vec3 sky=mix(vec3(.473,.572,.623),vec3(.126,.264,.391),smoothstep(.12,.76,ray.y));
        sky+=.121*clouds;
        vec3 ground=mix(vec3(.072,.068,.064),vec3(.024,.044,.028),smoothstep(-.31,.0,ray.y));
        vec3 light=mix(ground,sky,horizon)*(1.-night*.92);
        if(vS>.5) {
          outgoingLight=outgoingLight*.26+light*(.214+fresnel*.823);
          #ifdef CABIN
          diffuseColor.a=gl_FrontFacing ? .578+.386*fresnel : .413;
          #endif
        } else outgoingLight+=light*(.053+fresnel*.474);
      }
      #include <opaque_fragment>
    `
    )
}

export const vehicles = { build, finish }
