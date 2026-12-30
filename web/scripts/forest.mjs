import { fileURLToPath } from 'node:url'

const plants = fileURLToPath(new URL('../../legacy/src/engine/plants/', import.meta.url))
// Keep both sides of each stochastic handover complementary, including
// the CPU's instance lists. Leaf coverage has its own independent phase.
const fade = 0.77
// One full permutation of the 1024-frame period. Reusing either atlas
// axis here would favour a single view for the whole duration of a fade.
const phase = 'fract(ign(gl_FragCoord.xy)+vHue*.813+uFrame*(183./1024.))'

export function forestPass() {
  return {
    name: 'wurld-forest',
    transform(code, id) {
      if (!id.startsWith(plants)) return
      const edit = (match, next) => {
        if (code.split(match).length !== 2) this.error('Expected exactly one ' + match + ' in ' + id)
        code = code.replace(match, () => next)
      }
      switch (id.slice(plants.length)) {
        case 'forest.js': {
          code = "import { ridgeTrees, standCapacity } from '/forest.js'\n" + code
          // Append remote stands after all individually placed trees. They
          // participate in the same atlas, culling and close-up system.
          edit('const T = [],', 'const T = [], ridges = [],')
          edit('seed = defaultSeed()) => {', 'seed = defaultSeed(), ridge = false) => {')
          // The rendered far grid reads linear heights, whereas the walking
          // surface is a cubic spline. Use the visible height at each root.
          edit('T.push([x, ground.height(x, z)', `const list = ridge ? ridges : T
    const y = Math.max(Math.abs(x), Math.abs(z)) >= 795 ? ground.horizonHeight(x, z) : ground.height(x, z)
    list.push([x, y`)
          // Run the very same seeded scatter and height sampling in the
          // offline survey compiler. Both paths allocate their own arrays.
          const start = code.indexOf('  const T = [],')
          const end = code.indexOf('  const foot =', start)
          const layer = '  const layerOf = (k, f) => KINDS.indexOf(k) * FORMS + f'
          if (start < 0 || end <= start) this.error('Missing tree placement routine')
          const list = code.slice(start, end)
          edit(layer, '')
          edit(list, '  const {list: T, add, ridges} = forestList(ground)\n')
          code += '\nexport function forestList(ground){\n' + layer + '\n' + list + '  return {list: T, add, ridges}\n}\n'
          edit('return kept', 'ridgeTrees(geo, ground, plan, reach, dice(seed + 4129), f.add, HABIT)\n  return kept')
          edit('function plant() {', `function plant() {
    const surveyCount = T.length
    for (const t of ridges) T.push(t)
    ridges.length = 0`)
          edit('woodlight(rd, g, atlas, OCTA, { resolution:', 'woodlight(rd, g, atlas, OCTA, { surveyCount, resolution:')

          // The camera zoom is capped at 2.4. Include the extra distance a
          // low sun can cast and the padding of the CPU candidate search.
          edit('const visibleLot = (q, i, original) => {', `const maxZoom = 2.4
    const fullCap = film ? capacity : standCapacity(T, kinds.length, near * maxZoom + 2)
    const maxMid = mid * maxZoom
    const range = crownBudget(PX, Infinity, maxMid).limit
    const midCap = film ? capacity : standCapacity(T, kinds.length, Math.max(range + 2, maxMid * .87 + 203))
    const visibleLot = (q, i, original) => {`)
          for (const n of [220, 240]) edit('film ? capacity[i] : ' + n, 'fullCap[i]')
          for (const n of [900, 1100]) edit('film ? capacity[i] : ' + n, 'midCap[i]')

          edit('limit * 0.88 - 1.5', `limit * ${fade} - 1.5`)
          edit('float dz=coverageSample(gl_FragCoord.xy,uFrame);', `float dz=coverageSample(gl_FragCoord.xy,uFrame), change=${phase};`)
          edit('if(dz<1.-smoothstep(${from}*.88', 'if(change<1.-smoothstep(${from}*' + fade)
          edit('if(dz>=1.-smoothstep(${to}*.88', 'if(change>=1.-smoothstep(${to}*' + fade)
          // Compensate for fine tips lost during filtering in all three
          // views of a shoot — the camera, the atlas and the sun.
          edit('t.a<.023+.939*stochastic', 't.a*(1.+.18*(1.-t.a))<.006+.988*stochastic')
          edit('.021+.937*dith', '.006+.988*dith')
          edit('if(t.a<threshold)', 'if(t.a*(1.+.18*(1.-t.a)*smoothstep(.5,3.81,mip))<threshold)')
          edit('cover<.035+.97*threshold', 'cover*(1.+.18*(1.-cover))<.012+.982*threshold')

          // A large or zoomed-in tree can straddle the edge of the
          // high-resolution canopy grid. Continue with the regional map
          // instead of extending one edge texel across the whole valley.
          edit('float cover=textureLod(uCanopy,vec3(transformed.xz/768.+.5,0.),1.).g;', `
          float extent=max(abs(transformed.x),abs(transformed.z));
          float cover=extent<380.?textureLod(uCanopy,vec3(transformed.xz/768.+.5,0.),1.).g:1.;
          if(extent>348.) {
            float region=textureLod(uCanopy,vec3(transformed.xz/5200.+.5,1.),0.).g;
            cover=mix(cover,region,smoothstep(348.,380.,extent));
          }`)
          edit('.218+.786*vA.y:.84*vA.y', '.29+.74*vA.y:.095+.745*vA.y')

          // Only the first cascade changes geometry. Reuse the shadow
          // instance's spare atlas index for the full mesh's weight.
          // Original indices are non-negative. The two draws encode
          // minus one and minus three respectively, less that weight.
          edit('void main(){ vA=aux; vLeaf=uv;', 'void main(){ vA=aux; vA.x=iHow.w; vLeaf=uv;')
          edit('if(vA.z>.5&&vA.z<1.5){', `if(vA.x<0.){
        bool medium=vA.x<-2.5;
        float keep=-vA.x-(medium?3.:1.);
        if((ign(gl_FragCoord.xy+uShadowOffset)<keep)==medium)discard;
      }
      if(vA.z>.5&&vA.z<1.5){`)
          edit(`const detailed =
        index === 0 && (lock ? lock.get(t)?.full : item.distance < bounds.uNear.value * 0.932 * item.scale)`, `if (index === 0 && !lock) {
        const ratio = item.distance / (bounds.uNear.value * item.scale)
        if (ratio <= ${fade}) put(b.full, t)
        else if (ratio >= 1) put(b.mid, t)
        else {
          const x = (1 - ratio) / (1 - ${fade})
          const keep = x * x * (3 - 2 * x)
          put(b.full, t, -1 - keep)
          put(b.mid, t, -3 - keep)
        }
        continue
      }
      const detailed = index === 0 && lock.get(t)?.full`)
          break
        }
        case 'foliage.js':
          edit('.218+depth*.786', '.29+depth*.74')
          break
        case 'woodlight.js':
          // Retain the texel density of the valley shadows. Crowns beyond
          // its original bounds can still cast into the map at grazing sun.
          edit('forestBounds(geometry, sizes)', 'forestBounds(geometry, sizes, count)')
          edit('i < iAt.count', 'i < count')
          edit('{ resolution = 2560 }', '{ resolution = 2560, surveyCount = geometry.instanceCount }')
          edit('forestBounds(geometry, atlas.uSize.value)', 'forestBounds(geometry, atlas.uSize.value, surveyCount)')
          break
        case 'horizon.js':
          // A gap in a stand can expose the ridge behind it. Only remove
          // trees comfortably hidden by terrain in the live view.
          edit('function update(cam, terrainOnly = false)', 'function update(cam, terrainOnly = true)')
          edit('float span=radius*1.15+4.;', 'float span=radius*1.15+8.;')
          break
        case 'broadleaf.js':
          // Retain total projected leaf area when reducing a shoot from
          // four or five sprays to two or three. Use the actual stem count.
          edit('(lod ? 1.293 : 1)', '(high ? 1.08 : flat ? 1 : 1.04) * (lod ? Math.sqrt(count / (small ? 2 : 3)) : 1)')
          // Break up the flat shelves of a mature gum. Stiffer growth
          // stays above its branch while the outer shoots hang down.
          edit('tip.lerp(centre, -0.13)', `tip.lerp(centre, -0.13)
      tip.y += 0.038 * H * Math.sin(3.5 * axis.x + 4.6 * axis.z + asym)`)
          edit('high ? -0.74 : flat', 'high ? -0.47 - 0.61 * mix : flat')
          break
        case 'twig.js':
          // Keep the long taper of a gum leaf. Stagger the petioles and
          // vary the hanging angle in the geometry and its printed copy.
          edit('gum ? 9 : shiny', 'gum ? 11 : shiny')
          edit('gum ? -0.64 : 0.11', 'gum ? -0.47 - 0.39 * alpha : 0.11')
          edit('gum ? 0.092 : shiny', 'gum ? 0.105 : shiny')
          edit('(n > 0 ? 0.02 : 0.014) / step', 'gum ? (n > 0 ? 0.29 : 0.17) : (n > 0 ? 0.02 : 0.014) / step')
          edit("gum ? C('#364933')", "gum ? C('#405032')")
          edit("gum ? C('#798562')", "gum ? C('#818e5c')")
          break
        case 'crowns.js':
          edit('vFar<uMid*.86', `vFar<uMid*${fade - 0.02}`)
          edit('if(dz<1.-smoothstep(uMid*.88', `if(${phase}<1.-smoothstep(uMid*${fade}`)
          // At mip four the bilinear footprint extends eight texels. A
          // full-texel inset here would clip the outer shoots and roots.
          edit('footprint))-.98,0.,4.25', 'footprint))-.98,0.,4.')
          edit('exp2(lod)*1.01/uSizePx', 'min(8.01,exp2(lod)*1.01)/uSizePx')
          edit('(1.-col.a)*.29', '(1.-col.a)*(.29+.17*smoothstep(1.1,3.8,lod))')
          // The mesh turns a double-sided leaf to the viewer. Do the
          // same after decoding its atlas normal, in local tree space.
          edit('vec3 crownNormal=capsuleTurn', 'if(dot(q,f)<0.)q=-q;\nvec3 crownNormal=capsuleTurn')
          edit('dot(capsuleTurn(radial,vLay.y),uSun)', 'dot(capsuleTurn(normalize(radial/vec3(vLay.w,1.,vLay.w)),vLay.y),uSun)')
          // Fold the diffuse transmission of the reverse side into the
          // existing sky sample on unresolved leaves. Interior branches
          // remain sheltered. The direct term keeps the actual sun vector.
          edit('mix(.42,1.,smoothstep(-.74,.52,radial.y))*mix(.22,1.,ao)', 'mix(.61,1.,smoothstep(-.74,.52,radial.y))*mix(.28,1.,ao)')
          edit('1.12*skyOpen', '(vec3(1.)+vec3(.21,.24,.15)*ao)*skyOpen')
          edit('mix(.48,1.,ao)*mix(.49,1.07,exposure)', 'mix(.54,1.,ao)*mix(.59,1.06,exposure)')
          break
        default: return
      }
      return code
    },
  }
}
