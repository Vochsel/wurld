// Loaded before the landscape. Work on the shared prototypes so the riverbed,
// stranded leaves, shadows and reflections all see the same broken shoreline.
import { BufferAttribute, MeshStandardMaterial } from 'three'
import { surfaces } from '../../../legacy/src/engine/build.js'
import { dice, fbm, join, soft, vnoise } from '../../../legacy/src/engine/shared.js'
import { geologicalNoise, rockShader } from '../../../legacy/src/engine/stone.js'

// One weak bed with transverse and longitudinal joints. The cracks
// die out below the bed, leaving the foot in place. Use a radial cut so
// adjacent faces meet even at a deep notch. Sample by position and seed
// across all resolutions, including the triangles used by the shore sampler.
function weather(g, seed, cut) {
  const r = dice(6729 + seed * 127)
  const bed = 0.13 + 0.36 * r()
  const dip = (r() - 0.5) * 0.39
  const rake = (r() - 0.5) * 0.31
  const offset = (r() - 0.5) * 1.16
  const lean = (r() - 0.5) * 0.49
  const pitch = (r() - 0.5) * 0.65
  const end = (r() - 0.5) * 0.77
  const slant = (r() > 0.5 ? 1 : -1) * (0.22 + 0.33 * r())
  const stop = 0.23 + 0.43 * r()
  const salt = seed * 3.17
  const p = g.attributes.position
  const joint = new BufferAttribute(new Float32Array(p.count * 4), 4)
  for (let i = 0; i < p.count; i++) {
    const x = p.getX(i), y = p.getY(i), z = p.getZ(i)
    const u = x * 3.1 + z * 1.47 + salt
    const v = y * 2.94 - z * 1.68
    const fault = fbm(u, v, 3) - 0.5
    const grit = vnoise(x * 9.1 - y * 4.83, z * 7.5 + y * 6.87 + salt) - 0.5
    const seam = y - bed + dip * x + rake * z + 0.15 * fault
    const cross = x - offset + lean * y + pitch * z + 0.14 * fault
    // A second plane breaks the exposed end. Keep the signed distance
    // through both cracks so interpolation still gives them a sharp core.
    const along = z - end + slant * y - 0.13 * x + 0.21 * fault + 0.072 * grit
    const crack = cross * along / Math.max(0.001, Math.abs(cross), Math.abs(along))
    const softBed = soft(0.26, 0.029, Math.abs(seam))
    // Only the tips of the bed are unsupported. Arrest the end crack
    // there instead of cutting a continuous groove along every ledge.
    const tip = soft(stop, 0.91, Math.abs(x) + 0.22 * fault)
    const split = Math.max(soft(0.19, 0.026, Math.abs(cross)), tip * soft(0.21, 0.031, Math.abs(along)))
      * soft(-0.46, 0.1, seam)
    const wear = soft(0.16, 0.71, vnoise(u * 0.51, v * 0.41 + 3.8) + 0.21 * grit)
    const hollow = Math.max(softBed * (0.22 + 0.78 * wear), split)
    const lip = soft(-0.03, 0.24, seam) * (0.16 + 0.84 * wear)
    const depth = (cut ? 0.136 : 0.163) * hollow
    const scale = 1 - depth + 0.056 * fault + 0.034 * grit + 0.032 * lip
    p.setXYZ(i, x * scale, y * scale, z * scale)
    joint.setXYZW(i, seam, crack, hollow, wear)
  }
  g.setAttribute('rockJoint', joint)
}

// vBlock.xyz is measured in metres along each stone's own bedding axes.
// Its fourth component is the local water level. The existing mipmapped
// two-channel mineral volume is shared with the trees and masonry.
export const riverStone = {
  weather,
  vpars: rockShader.vpars + '\nattribute vec4 rockJoint; varying vec4 vJoint; varying float vSkyFace;',
  vertex: rockShader.vertex + /* glsl */ `
    vJoint = rockJoint;
    vSkyFace = normalize(mat3(instanceMatrix) * (normal / max(vSize * vSize, vec3(1.e-8)))).y;`,
  fpars: rockShader.fpars + '\nvarying vec4 vJoint; varying float vSkyFace;',
  tint: /* glsl */ `
    vec3 rsP = vBlock.xyz + vSize.zxy * 7.31;
    vec3 rsLocal = vBlock.xyz / max(vSize, vec3(.0001));
    float rsPixel = max(length(dFdx(vWp)), length(dFdy(vWp)));
    float rsDetail = 1. - smoothstep(.012, .069, rsPixel);

    // Bedding bends gently over decimetres. The broader breaks come
    // directly from the mesh. The mineral volume chips their edges.
    vec2 rsMass = mineral(rsP, 2.37);
    vec2 rsBreak = mineral(rsP, 7.47);
    vec3 rsWarp = rsP + .036 * (rsMass.grg - .5) + .009 * (rsBreak.rgr - .5);
    rsWarp.y += dot(rsP.xz, vec2(.069, -.043));
    vec2 rsLayer = mineral(rsWarp * vec3(.19, 1., .17), 22.3);
    vec2 rsFlake = mineral(rsWarp * vec3(.51, 1., .43), 55.7);
    // Retain subpixel aggregate under temporal accumulation. Limit the
    // bias to the fine scales, and roll them off as the footprint grows.
    vec2 rsSand = texture(uStone, rsP * (92.4 / 64.), -.45).rg;
    vec2 rsQuartz = texture(uStone, rsP * (219.7 / 64.), -.62).rg;
    vec2 rsFines = texture(uStone, rsP * (607. / 64.), -.71).rg;
    float rsClose = 1. - smoothstep(.002, .0075, rsPixel);
    vec2 rsRunoff = mineral(vWp * vec3(1., .22, 1.), 13.26);

    vec2 rsPlane = vJoint.xy * vec2(vSize.y, mix(vSize.x, vSize.z, smoothstep(.53, .89, abs(rsLocal.x))))
                 + .024 * (rsBreak.rg - .5)
                 + .014 * (rsFlake.gr - .5) + .004 * (rsSand.rg - .5);
    float rsOpening = smoothstep(-.39, .03, vJoint.x) * smoothstep(.06, .49, vJoint.z);
    float rsSplit = fault(rsPlane.y, .015) * rsOpening;
    float rsBed = fault(rsPlane.x, .009 + .006 * vJoint.w) * (.21 + .79 * vJoint.w);
    float rsJoint = max(rsBed,rsSplit);
    float rsTop = smoothstep(.17, .86, vSkyFace);
    float rsEdge = smoothstep(.89, 1.06, max(abs(rsLocal.x), abs(rsLocal.z)));
    // A thin plate surrenders at its edge, revealing a softer bed.
    // The outer edge catches light above a recessed and darker face.
    float rsBreakEdge = max(.5 - rsBreak.r, .41 - rsLayer.g)
                      + .17 * (rsSand.g - .5) + .26 * (rsFlake.r - .5);
    float rsChip = (1. - smoothstep(-.13, -.022, rsBreakEdge)) * (.43 + .57 * rsEdge);
    float rsLip = fault(rsBreakEdge + .059, .041) * (.34 + .66 * rsEdge);
    float rsTerrace = smoothstep(.43, .62, .79 * rsBreak.g + .21 * rsLayer.r);
    float rsPit = smoothstep(.597, .689, .48 * rsSand.g + .24 * rsFlake.r + .28 * rsQuartz.g);
    float rsCrust = smoothstep(.619, .71, .23 * rsLayer.g + .31 * rsSand.r + .46 * rsQuartz.g);
    float rsCavity = min(.77, .47 * rsJoint + .4 * vJoint.z + .29 * rsChip + .31 * rsPit);

    // Iron colours some beds. Lighter grains collect in discontinuous
    // streaks while the sheltered, lower faces keep their earthy stain.
    float rsIron = smoothstep(.27, .76, .49 * rsMass.r + .38 * rsLayer.g + .13 * rsSand.r);
    float rsGrain = dot(rsSand.rg - .5, vec2(.51, .14)) + .67 * (rsQuartz.r - .5)
                  + .76 * rsClose * (rsFines.g - .5);
    float rsTone = .918 + .18 * rsTop + .25 * (rsTerrace - .5) + .27 * (rsLayer.r - .5)
                 + .32 * (rsFlake.r - .5) + rsGrain;
    vec3 rsRock = mix(diffuseColor.rgb, vec3(dot(diffuseColor.rgb, vec3(.21,.72,.07))), .39);
    rsRock *= mix(vec3(.65,.743,.865), vec3(1.15,1.035,.835), rsIron);
    // Preserve mineral contrast with a soft toe for tiny pits in shade.
    rsRock *= rsTone + .5 * max(.69 - rsTone, 0.) + .5 * max(.29 - rsTone, 0.);
    rsRock += vec3(.088,.082,.069) * (rsCrust + .64 * rsLip);

    // Flood staining follows gravity, independently of each tilted stone.
    // The wet film climbs a little farther up open joints and pores.
    float rsLevel = vWp.y - vBlock.w - .091 * (rsRunoff.r - .5)
                  - .055 * (rsFlake.g - .5) - .043 * rsCavity;
    float rsFringe = 1. - smoothstep(.032, .237, rsLevel);
    float rsFilm = 1. - smoothstep(.003, .075, rsLevel);
    float rsWet = max(rsFilm, uWet * (.66 + .26 * rsRunoff.g + .08 * rsSand.r));
    float rsShelter = max(rsFringe, vJoint.z * (.48 + .38 * rsRunoff.r));
    float rsMoss = smoothstep(.47, .7, .49 * rsRunoff.g + .26 * rsFlake.g + .25 * rsSand.g)
                 * rsShelter * smoothstep(-.038, .032, rsLevel);
    float rsColony = .48 * rsBreak.r + .26 * rsFlake.g + .17 * rsSand.g + .09 * rsQuartz.r;
    float rsLichen = smoothstep(.621, .694, rsColony) * (1. - rsFringe);
    rsRock = mix(rsRock, vec3(.193,.2,.134) * (.93 + rsGrain), .52 * rsLichen);
    rsRock = mix(rsRock, vec3(.032,.043,.016) * (.75 + .55 * rsGrain), .83 * rsMoss);
    rsRock *= mix(vec3(1.), vec3(.56,.65,.62), rsFringe);
    rsRock *= 1. - .44 * rsWet;
    float rsOpen = smoothstep(-.78, .37, rsLocal.y + .25 * (rsRunoff.r - .5));
    diffuseColor.rgb = rsRock * (1. - rsCavity) * mix(.66, 1., rsOpen);

    // Heights in metres. Use continuous fields for the sharpest ridges so
    // that the normal calculation does not differentiate the AA filter.
    float rsHeight = .021 * rsMass.r + .012 * rsBreak.g + .009 * rsTerrace + .006 * rsLayer.r
                   + .0043 * rsFlake.r + .0018 * rsSand.r + .00061 * rsQuartz.r
                   - .0058 * rsChip - .00048 * rsPit
                   - .011 * (1. - smoothstep(.001, .033, abs(rsPlane.y))) * rsOpening
                   + .009 * smoothstep(.002, .025, abs(rsPlane.x)) * vJoint.w;`,
  rough: /* glsl */ `
    float rsDry = .79 + .13 * rsFlake.r + .07 * rsPit;
    float rsSmooth = .23 + .11 * rsSand.g + .13 * rsCavity;
    roughnessFactor = mix(mix(rsDry, rsSmooth, rsWet), .91, rsMoss * .82);`,
  bump: /* glsl */ `
    // Project the screen derivatives back onto the view-space tangent
    // plane. Mip filtering and a bounded slope suppress glints in motion.
    vec3 rsDx = -dFdx(vViewPosition);
    vec3 rsDy = -dFdy(vViewPosition);
    vec3 rsU = cross(rsDy, normal);
    vec3 rsV = cross(normal, rsDx);
    float rsDet = dot(rsDx, rsU);
    vec3 rsSlope = sign(rsDet) * (dFdx(rsHeight) * rsU + dFdy(rsHeight) * rsV)
                 / max(1.e-10, abs(rsDet));
    float rsStrength = mix(.46, 1.08, rsDetail) * (1. - .33 * rsWet);
    // A bump cannot expose the back of a ledge at grazing incidence.
    float rsFacing = dot(normal, normalize(vViewPosition));
    rsStrength *= mix(.19, 1., smoothstep(.1, .59, rsFacing));
    normal = normalize(normal - rsSlope * rsStrength * inversesqrt(1. + 3.8 * dot(rsSlope, rsSlope)));`,
  ao: /* glsl */ `
    float rsSky = (1. - .67 * rsCavity) * mix(.49, .95, rsOpen);
    reflectedLight.indirectDiffuse *= rsSky;
    reflectedLight.indirectSpecular *= rsSky * mix(.35, .85, rsWet);
    reflectedLight.directSpecular *= (1. - rsCavity) * mix(.29, .71, rsWet);`,
}

Object.assign(rockShader, riverStone)

// The pockets between the two ledges are mulched. The projected wood
// grain on sloping banks used to turn into black, parallel streaks. Form
// short fragments in two directions with a shared world-space volume.
surfaces.barkchips = join(
  new MeshStandardMaterial({ vertexColors: true, roughness: 0.96 }),
  {
    uniforms: { uStone: { value: geologicalNoise } },
    vpars: 'varying vec3 vMulch; uniform highp sampler3D uStone;',
    vertex: /* glsl */ `
      // Tuck the sloping shoulder under the slab. Keep the flatter beds
      // at the roots of the rushes, without a straight cut across the face.
      float bank = 1. - smoothstep(.81, .985, abs(normal.y));
      float settle = textureLod(uStone, position * (7.6 / 64.), 0.).r;
      vec3 transformed = position;
      transformed.y -= (.009 + .048 * bank) * (.52 + settle);
      vMulch = (modelMatrix * vec4(transformed, 1.)).xyz;`,
    fpars: 'varying vec3 vMulch; uniform highp sampler3D uStone; uniform float uWet;',
    tint: /* glsl */ `
      vec2 litter = texture(uStone, vMulch * (5.2 / 64.)).rg;
      vec3 chips = vMulch + .046 * (litter.grg - .5);
      vec2 a = mat2(.8, .6, -.6, .8) * chips.xz;
      vec2 b = mat2(.96, -.28, .28, .96) * chips.xz;
      vec2 barkA = texture(uStone, vec3(a.x * 19., chips.y * 51., a.y * 86.) / 64., -.36).rg;
      vec2 barkB = texture(uStone, vec3(b.x * 92., chips.y * 58., b.y * 29.) / 64., -.36).rg;
      vec2 fibres = texture(uStone, vMulch * (162. / 64.), -.52).rg;
      float ridge = max(barkA.r, barkB.g) + .28 * (fibres.g - .5);
      float cover = smoothstep(.549, .63, ridge);
      float shade = .61 + .55 * litter.g + .81 * (fibres.r - .5);
      float wood = mix(barkA.g, barkB.r, step(barkA.r, barkB.g));
      float rsWet = uWet * (.68 + .32 * litter.r);
      diffuseColor.rgb *= mix(vec3(.66,.57,.48), vec3(1.44,1.11,.86) + .58 * wood, cover)
                        * shade * (1. - .34 * rsWet);
      float rsDetail = 1. - smoothstep(.011, .047, length(fwidth(vMulch)));
      float rsHeight = .007 * litter.r + .0052 * ridge + .0012 * fibres.g + .0016 * cover;`,
    rough: 'roughnessFactor -= .24 * rsWet;',
    bump: riverStone.bump,
    ao: 'reflectedLight.indirectDiffuse *= .61 + .31 * cover;',
  },
  'creek-mulch',
)
