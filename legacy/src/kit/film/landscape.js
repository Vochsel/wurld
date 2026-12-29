// Ground cover, planting and weathered surfaces. World space is
// east/up/south in Three. Map paths are [east, north] in metres.
import * as THREE from 'three'
import { mergeVertices } from 'three/examples/jsm/utils/BufferGeometryUtils.js'
import { plantIsland, yards } from './yards.js'
import { carpark, paving } from './streets.js'
import { dice, groundOf, pairs } from '../geo.js'
import { boulevard, skyline } from './skyline.js'
import { mountains } from './relief.js'
import { thinGroves } from '../world/planting.js'

const palette = {
  dry: { land: '#a98262', yard: '#bd9a75', wash: '#b19676', path: '#b9946f', road: '#6c6a66', kerb: '#b7a38c', lake: '#586f67' },
  garden: { land: '#728152', yard: '#aaa486', road: '#585856', kerb: '#b1ada3' },
  city: { land: '#817f75', yard: '#a29b90', road: '#535352', kerb: '#b0aca3' },
}

function path(c, ring) {
  c.moveTo(...ring[0])
  for (let j = 1; j < ring.length; j++) c.lineTo(...ring[j])
  c.closePath()
}

// A single survey mask keeps the new canopies off houses, paths, pool decks
// and roads. The first layer also checks old planting that passes through roofs.
function survey(m, fit, suit, parking) {
  const size = 4096,
    res = 2
  const c = new OffscreenCanvas(size, size).getContext('2d', { willReadFrequently: true })
  c.setTransform(res, 0, 0, res, size / 2, size / 2)
  c.lineJoin = c.lineCap = 'round'
  const poly = (rings, surround) => {
    c.beginPath()
    for (const r of rings) path(c, r)
    c.fill('evenodd')
    if (surround) {
      c.lineWidth = 2 * surround
      c.stroke()
    }
  }
  const read = () => {
    const { data } = c.getImageData(0, 0, size, size)
    return (x, y) => {
      const a = Math.floor(size * 0.5 + x * res),
        b = Math.floor(size * 0.5 + y * res)
      return a >= 0 && b >= 0 && a < size && b < size && data[(b * size + a) * 4 + 3] > 65
    }
  }
  for (const q of [...m.wide.water, ...m.area.water, ...m.area.pool]) poly(q.map(pairs), 0.42)
  for (const b of m.buildings) poly([pairs(b.slice(3))], 0.54)
  if (fit) poly([fit.ring], 0.4)
  for (const p of suit?.parts || []) poly([p.ring, ...p.holes], 0.48)
  // a venue's own grounds are laid out by hand
  for (const q of suit?.clear || []) poly([q], 0.3)
  parking?.(c, true)
  const occupied = read()
  for (const q of [...m.area.pitch, ...m.area.plaza, ...m.area.sand]) poly(q.map(pairs), 1.1)
  for (const p of [...m.road, ...m.wide.road, ...m.rail]) {
    c.beginPath()
    const pts = pairs(p.slice(1))
    c.moveTo(...pts[0])
    for (let j = 1; j < pts.length; j++) c.lineTo(...pts[j])
    c.lineWidth = p[0] + (p[0] < 3 ? 1.7 : 5.9)
    c.stroke()
  }
  for (const q of m.area.pool) poly(q.map(pairs), 4.3)
  for (const room of Object.values(suit?.rooms || {})) {
    const { out, at, turn, w, d } = room.r
    if (!out) continue
    c.save()
    c.translate(...at)
    c.rotate((turn * Math.PI) / 180)
    c.fillRect(-w / 2 - 1.3, -d / 2 - 1.3, w + 2.6, d + 2.6)
    c.restore()
  }
  if (fit) {
    c.beginPath()
    c.arc(fit.mid.x, -fit.mid.z, 22, 0, Math.PI * 2)
    c.fill()
  }
  const reserved = read()
  return { occupied, reserved }
}

function rockGarden(scene, keep, stones, random, batches) {
  if (!stones.length) return
  const material = keep(new THREE.MeshStandardMaterial({ roughness: 0.88, vertexColors: true }))
  material.onBeforeCompile = (sh) => {
    sh.fragmentShader = sh.fragmentShader.replace(
      '#include <color_fragment>',
      /* glsl */ `
      #include <color_fragment>
      vec3 local=cameraPosition+(vec4(-vViewPosition,0.)*viewMatrix).xyz;
      vec3 q=local*vec3(2.3,4.8,2.3);
      float layers=grain(q*.79)*.32+grain(q*1.81)*.42+grain(q*6.96)*.26;
      float crevices=abs(grain(q*.41+.067*layers)-.42);
      float grit=grain(q*23.)-.48;
      diffuseColor.rgb*=clamp(.59+layers*.72+grit*.41+.14*smoothstep(.008,.028,crevices),.44,1.5);
      diffuseColor.rgb=mix(diffuseColor.rgb,diffuseColor.rgb*vec3(.57,.43,.39),smoothstep(.55,.69,layers));
    `,
    )
  }
  const o = new THREE.Object3D(),
    c = new THREE.Color()
  const stonesByKind = []
  for (let n = 0; n < 10; n++) {
    const near = n < 5
    const source = new THREE.IcosahedronGeometry(1, near ? 7 : 2)
    source.deleteAttribute('normal')
    source.deleteAttribute('uv')
    const g = keep(mergeVertices(source)),
      p = g.attributes.position,
      rgb = []
    source.dispose()
    for (let i = 0; i < p.count; i++) {
      const x = p.getX(i),
        y = p.getY(i),
        z = p.getZ(i)
      const a =
        1 +
        Math.sin(x * 4 + y * 3 + n) * Math.cos(z * 6 - y * 4) * 0.146 +
        Math.sin(z * 7 + x * 2 - n) * 0.076 +
        (random() - 0.5) * 0.073
      p.setXYZ(i, x * a, Math.min(0.72, y * a) + x * 0.15, z * a)
      const v = 0.67 + 0.26 * y + 0.09 * a + random() * 0.13
      rgb.push(v, v * (1 - 0.04 * y), v * (1 - 0.08 * y))
    }
    g.setAttribute('color', new THREE.Float32BufferAttribute(rgb, 3))
    g.computeVertexNormals()
    const items = stones.filter(([x, , z, r], i) => i % 5 === n % 5 && (r > 0.54 && Math.hypot(x, z) < 178) === near)
    const batch = keep(new THREE.InstancedMesh(g, material, items.length))
    items.forEach(([x, y, z, s], i) => {
      o.position.set(x, y + s * 0.12, z)
      o.rotation.set((random() - 0.5) * 0.68, random() * 6.28, (random() - 0.5) * 0.58)
      o.scale.set(s * 1.27, s * (0.5 + random() * 0.6), s * (0.74 + random() * 0.39))
      o.updateMatrix()
      batch.setMatrixAt(i, o.matrix)
      batch.setColorAt(i, c.set(['#b18c74', '#805a45', '#c79d79', '#a78976', '#8e6b59'][n % 5]).multiplyScalar(0.82 + random() * 0.37))
    })
    batch.castShadow = batch.receiveShadow = true
    scene.add(batch)
    stonesByKind.push({ batch, radii: items.map(o => o[3]) })
  }
  if (batches) stonesByKind.forEach(({ batch, radii }, i) => {
    let coarse
    if (i < 5 && batch.count) {
      coarse = keep(new THREE.InstancedMesh(stonesByKind[i+5].batch.geometry, material, batch.count))
      coarse.receiveShadow = true
      coarse.setColorAt(0, c)
      scene.add(coarse)
    }
    batches.batch(batch, coarse, radii, 27)
  })
}

function populate(m, site, fit, suit, scene, keep, green, parking, batches) {
  const random = dice(1003 + Math.abs(Math.round(m.lat * 911)))
  const dry = site === 'dry',
    city = site === 'city',
    tropical = Math.abs(m.lat) < 29
  const { occupied, reserved } = survey(m, fit, suit, parking)
  const ground = groundOf(m),
    stones = [],
    [ox, oy] = m.centre
  const choose = (list) => list[Math.floor(random() * list.length)]
  const species = dry
    ? ['mesquite', 'saguaro', 'mesquite', 'sage', 'prickly', 'agave', 'sage']
    : tropical
      ? ['fig', 'palm', 'coconut', 'paperbark', 'broad', 'bangalow', 'fig']
      : ['gum', 'fig', 'plane', 'broad']
  const plants = green.filter((p) => p.own || !occupied(p.x, -p.z))
  const byron = m.id.startsWith('55182e4b')
  const florida = m.id.startsWith('574f3d08')
  const put = (k, x, y, r, h = 1) => {
    const dist = Math.hypot(x - ox, y - oy)
    plants.push({ k, x, z: -y, y: ground(x, y) - 0.026, r, h, near: dist < 91 || (dist < 135 && dry) })
  }
  const stone = (x, y, r) => stones.push([x, ground(x, y), -y, r])
  const cluster = (x, y, tall) => {
    const k = choose(species),
      a = Math.hypot(x - ox, y - oy)
    const r = dry ? (k === 'mesquite' ? 1.78 : 0.55) : city ? 1.89 : byron ? 2.41 : 2.78
    put(k, x, y, r * (0.74 + random() * 0.76) * tall * (suit?.grow || 1), 0.76 + random() * 0.47)
    if (a > 223 || city) return
    const n = 1 + Math.floor(random() * (dry ? 6 : 3))
    for (let j = 0; j < n; j++) {
      const u = x + (random() - 0.5) * 5,
        v = y + (random() - 0.5) * 5
      if (reserved(u, v)) continue
      if (dry && random() < 0.42) stone(u, v, 0.14 + random() * 0.78)
      else put(choose(dry ? ['sage', 'agave', 'prickly'] : ['shrub', 'bird', 'fern']), u, v, 0.38 + random() * 0.74)
    }
  }
  // Stand density falls off towards the edge, with groves instead of a grid.
  const first=plants.length
  for (let i = 0; i < (dry ? 1450 : city ? 880 : 1830); i++) {
    const theta = random() * Math.PI * 2,
      dist = 17 + Math.pow(random(), 1.48) * 837
    const a = ox + dist * Math.cos(theta),
      b = oy + dist * Math.sin(theta)
    const n = city || byron || florida ? 3 : dry ? 4 : 5
    for (let j = 0; j < n; j++) {
      const x = a + (random() - 0.5) * 31,
        y = b + (random() - 0.5) * 31
      if (reserved(x, y) || reserved(x + 1.4, y) || reserved(x, y - 1.4)) continue
      if (florida && x > -34 && x < 19 && y < -6 && y > -70) continue
      if (byron && dist < 125 && random() < 0.62) continue
      cluster(x, y, 1 + Math.min(1, dist / 490) * 0.58)
    }
  }
  const grown=batches && new Set(plants.slice(first))
  // Framing plants for the courtyard, and rock outcrops along the desert drive.
  function bed(ax, ay, bx, by, n, breadth, palms) {
    for (let i = 0; i < n; i++) {
      const t = (i + random()) / n
      const x = ax + (bx - ax) * t + (random() - 0.5) * breadth,
        y = ay + (by - ay) * t + (random() - 0.5) * breadth
      if (occupied(x, y)) continue
      if (palms && i % 8 === 1) put(dry ? 'date' : choose(['bangalow', 'palm', 'coconut']), x, y, 1.64 + random() * 1.22)
      else if (dry && i % 4 === 2) stone(x, y, 0.3 + random() * 1.02)
      else
        put(
          choose(dry ? ['agave', 'prickly', 'sage', 'sage'] : ['fern', 'bird', 'shrub', 'fern', 'bird']),
          x,
          y,
          0.52 + random() * 0.78,
        )
    }
  }
  if (byron) {
    bed(-14, 7, -14, -8, 35, 1.25, false)
    bed(-15, 5, -10, 14, 24, 2.7, false)
    bed(-7.5, -15, -6, -7, 20, 1.6, false)
  }
  if (m.id.startsWith('c507028f')) {
    bed(7.2, 12.1, 31.6, 11.4, 44, 2.4, true)
    bed(8, 13, 7.2, 46, 56, 1.75, true)
    bed(8, 46, 40, 46, 48, 2.4, true)
    bed(46, 3, 41, 42, 66, 2.35, true)
    bed(30, 10, 12, 7, 34, 4, true)
    bed(8, -38, 10, 11, 49, 1.9, true)
  }
  if (dry) {
    bed(38, 20, 41, -18, 69, 3.7, true)
    bed(44, -18, 72, -19, 55, 3.2, true)
    bed(75, -14, 74, 18, 55, 3, true)
    bed(41, 19, 76, 18, 53, 2.7, true)
    bed(-39, -95, -1, -99, 62, 3.8, false)
    bed(30, -100, 78, -90, 67, 3.6, false)
    bed(-38, -85, -11, -92, 48, 3.41, false)
    bed(34, -88, 48, -72, 37, 4.12, true)
    bed(-39, -102, 10, -112, 43, 3.07, false)
    // Talus fans at the foot of the slopes carry a range of sizes.
    for (let i = 0; i < 1730; i++) {
      const x = (random() - 0.5) * 835,
        y = (random() - 0.36) * 763
      if (reserved(x, y)) continue
      const scale = 0.38 + random() ** 3 * (Math.hypot(x, y) > 130 ? 5.49 : 2.38)
      stone(x, y, scale)
      if (scale < 1) continue
      for (let n = 1; n <= 6; n++) {
        const X = x + (random() - 0.5) * scale * 4,
          Y = y + (random() - 0.5) * scale * 3
        if (!reserved(X, Y)) stone(X, Y, (scale * (0.15 + 0.92 * random())) / Math.sqrt(n))
      }
    }
    for (let i = 0; i < 690; i++) {
      const x = -155 + random() * 317,
        y = -162 + random() * 88
      if (reserved(x, y)) continue
      if (random() > 0.65) put(choose(['mesquite', 'saguaro', 'sage', 'sage', 'agave']), x, y, 0.714 + random() * 1.53)
      else stone(x, y, 0.22 + random() ** 2 * 1.27)
    }
  }
  if (florida) {
    bed(-28, -4, -28, -64, 87, 1.75, true)
    bed(-26, -62, 13, -63, 54, 1.62, true)
    bed(-20, -29, 0, -24, 37, 1.2, false)
    bed(14, -33, 14, -56, 35, 1.5, false)
  }
  if (byron) plantIsland(plants, ground)
  rockGarden(scene, keep, stones, random, batches)
  // Desert species have very different crown widths. Give each a plausible scale
  // even when the generic street or park planting supplied a broad tree radius.
  if (dry)
    for (const t of plants) {
      const limit = { saguaro: 1.08, prickly: 1.17, sage: 1.42 }[t.k]
      if (limit) t.r = Math.min(t.r, limit)
    }
  // Clear the trunk and lower crown, including the lean of palms. Some
  // overhang at branches is natural. Keep the ground map in sync with it.
  if (!batches) return plants
  const angles = Array.from({length:12}, (_,i) => [Math.sin(i*Math.PI/6), Math.cos(i*Math.PI/6)])
  const clear=plants.filter(t => {
    if (t.r < .84 || t.own) return true  // own: placed from a photo
    const palm = /^(palm|coconut|bangalow|date)$/.test(t.k)
    const overlap = s => angles.some(([dx,dy]) => occupied(t.x+dx*s,-t.z+dy*s))
    const reach = t.r*(palm ? .67 : .74)
    if (!overlap(reach)) return true
    if (overlap(reach*.58)) return false
    t.r *= .76
    return true
  })
  return thinGroves(clear,grown,suit?.rooms)
}

function shade(c, half, plants, m, parking, wet) {
  // The water mask is separate from the painted road. Where a road runs
  // above a canal, its pavement has to interrupt the reflection too.
  if (wet && half <= m.r) {
    const s = wet.canvas.width / (2 * half)
    wet.save()
    wet.setTransform(s, 0, 0, -s, s * half, s * half)
    wet.lineCap = wet.lineJoin = 'round'
    // Preserve G for the water boundary. B marks the extent of hard paving.
    wet.strokeStyle = '#ffff00'
    for (const [w, ...line] of m.road) {
      if (w < 3) continue
      wet.lineWidth = w + (w >= 6 && w < 14 ? 2.4 : 0) + 1.68
      wet.beginPath()
      wet.moveTo(line[0], line[1])
      for (let i = 2; i < line.length; i += 2) wet.lineTo(line[i], line[i + 1])
      wet.stroke()
    }
    wet.restore()
  }
  if (half <= m.r) paving(c, m, half)
  const res = c.canvas.width / (2 * half)
  c.save()
  c.setTransform(res, 0, 0, -res, half * res, half * res)
  c.lineJoin = 'round'
  parking?.(c, false)
  // Baked contact darkening still reads from high above, where individual
  // objects are smaller than a pixel in the sun shadow map.
  c.beginPath()
  for (const b of [...m.buildings, ...m.hero.map((h) => [0, 0, 0, ...h.ring])]) {
    if (Math.max(Math.abs(b[3]), Math.abs(b[4])) > half + 90) continue
    path(c, pairs(b.slice(3)))
  }
  for (const [width, alpha] of [
    [5, 0.08],
    [2.5, 0.12],
    [0.8, 0.18],
  ]) {
    c.lineWidth = width
    c.strokeStyle = 'rgba(31,20,12,' + alpha + ')'
    c.stroke()
  }
  const stamp = new OffscreenCanvas(72, 72),
    ctx = stamp.getContext('2d')
  const g = ctx.createRadialGradient(36, 36, 0, 36, 36, 36)
  g.addColorStop(0, 'rgba(23,20,10,.53)')
  g.addColorStop(0.42, 'rgba(28,26,11,.27)')
  g.addColorStop(1, 'rgba(26,24,8,0)')
  ctx.fillStyle = g
  ctx.fillRect(0, 0, 72, 72)
  for (const { x, z, r } of plants)
    if (Math.max(Math.abs(x), Math.abs(z)) < half + 8) {
      const q = r * 1.47
      c.drawImage(stamp, x - q, -z - q, 2 * q, 2 * q)
    }
  c.restore()
}

function surface(sh, dry, lamps, relief) {
  if (lamps) {
    sh.uniforms.tLamps = { value: lamps }
    sh.fragmentShader =
      'uniform sampler2D tLamps;\n' +
      sh.fragmentShader.replace(
        '#include <emissivemap_fragment>',
        /* glsl */ `#include <emissivemap_fragment>
        // Resolve the arterial grid to individual pools of street light
        // as the camera enters the neighbourhood.
        float altitude=smoothstep(161.,1040.,cameraPosition.y-vUp);
        vec3 lane=texture2D(tLamps,vMapUv).rgb;
        vec3 haze=texture2D(tLamps,vMapUv,2.51).rgb;
        totalEmissiveRadiance+=night*(lane*(.321+.971*altitude)+haze*.523*altitude);`,
      )
  }
  sh.uniforms.tRock = relief || { value: mountains() }
  sh.fragmentShader =
    'uniform sampler2D tRock;\n' +
    sh.fragmentShader.replace(
      'diffuseColor.rgb *= 1. - ln;',
      /* glsl */ `
    vec3 pos = vec3(vXZ,vUp);
    float distancePx = max(length(fwidth(pos)),.00001);
    float sand = smoothstep(.03,.15,diffuseColor.r-diffuseColor.g);
    float green = smoothstep(.0,.048,diffuseColor.g-max(diffuseColor.r,diffuseColor.b));
    float closeUp = 1.-smoothstep(.03,.23,distancePx);
    vec4 stone = texture2D(tRock,vXZ/211.+.041*grain(pos*.0064));
    vec4 seams = texture2D(tRock,vXZ/22.);
    float marks = grain(pos*.16)*.43+grain(pos*1.82)*.28+grain(pos*.047)*.29;
    float ground = ${dry ? 'sand' : 'green'};
    float topography = clamp(1.+dot(stone.gb-.5,vec2(-.76,.65))*.84-(stone.a-.3)*.47, .44,1.48);
    float dirt = .51+.81*marks+.16*stone.r+(seams.b-.5)*.31;
    ${
      dry
        ? `
      float flow=stone.a*.46+seams.a*.54;
      float fleck=grain(pos*1.73)*.7+grain(pos*.45)*.3;
      float sage=smoothstep(.55,.79,fleck+flow*.13-.077);
      float slope=1.-abs((normalize(vNormal)*mat3(viewMatrix)).y);
      topography*=clamp(1.+.83*(marks-.52)+dot(seams.gb-.5,vec2(.56,-.56))-.53*flow,.49,1.46);
      vec3 xeric=mix(vec3(1.),vec3(.34,.57,.33),sage*.93);
      diffuseColor.rgb*=mix(vec3(1.),xeric,ground*smoothstep(56.,113.,vOut));
      diffuseColor.rgb*=1.-ground*min(.45,slope*1.25);
    `
        : ''
    }
    diffuseColor.rgb *= mix(vec3(.85+marks*.26),vec3(dirt),ground);
    diffuseColor.rgb *= 1.+.21*closeUp*(grain(pos*32.)-.5);
    diffuseColor.rgb *= mix(1.,topography,ground*smoothstep(50.,215.,vOut));
    diffuseColor.rgb = mix(diffuseColor.rgb,diffuseColor.rgb*vec3(1.19,.91,.71),.65*green*smoothstep(.5,.72,marks));
    diffuseColor.rgb *= 1.-.19*green*smoothstep(.41,.75,stone.a);
  `,
    )
}

export function landscape(m, site, fit, suit, scene, keep, night, relief, batches) {
  const horizon = skyline(m, scene, night, keep)
  const lamps = boulevard(m, keep),
    parking = carpark(m, scene, keep, night, batches) || yards(m, scene, keep, night, batches)
  let plants = []
  return {
    horizon,
    soil: palette[site],
    plant(green) {
      plants = populate(m, site, fit, suit, scene, keep, green, parking, batches)
      return plants
    },
    shade: (c, half, wet) => shade(c, half, plants, m, parking, wet),
    covered: (x, y) => site === 'dry' && Math.abs(x - 13) < 15.2 && Math.abs(y + 97) < 13,
    surface: (sh, detail) => surface(sh, site === 'dry', detail && lamps, relief),
  }
}
