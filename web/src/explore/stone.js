// Loaded before the landscape. Keep the original stone meshes and instance
// transforms so the riverbed, stranded leaves, contact shadows and flow
// obstacles all see the same broken shoreline.
import { MeshStandardMaterial } from 'three'
import { surfaces } from '../../../legacy/src/engine/build.js'
import { join } from '../../../legacy/src/engine/shared.js'
import { geologicalNoise, rockShader } from '../../../legacy/src/engine/stone.js'

// vBlock.xyz is measured in metres along each stone's own bedding axes.
// Its fourth component is the local water level. The existing mipmapped
// two-channel mineral volume is shared with the trees and masonry.
export const riverStone = {
  tint: /* glsl */ `
    vec3 rsP = vBlock.xyz + vSize.zxy * 7.31;
    vec3 rsLocal = vBlock.xyz / max(vSize, vec3(.0001));
    float rsPixel = max(length(dFdx(vWp)), length(dFdy(vWp)));
    float rsDetail = 1. - smoothstep(.012, .069, rsPixel);

    // Bedding bends gently over decimetres. A second, steeper set of
    // joints interrupts it. Sample each field once for colour and relief.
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

    float rsBedField = rsLayer.r - .53 + .13 * (rsFlake.g - .5);
    float rsFaultField = rsMass.g - .47 + .23 * (rsBreak.r - .5) + .045 * (rsFlake.r - .5);
    float rsSplit = fault(rsFaultField, .017) * smoothstep(.29, .62, rsBreak.g);
    float rsBed = fault(rsBedField, .062) * smoothstep(.39, .71, rsMass.r);
    float rsEdge = smoothstep(.89, 1.06, max(abs(rsLocal.x), abs(rsLocal.z)));
    // An angular lip forms where the two sets of breaks meet. A finer
    // fracture exposes a paler facet along the outside of the lip.
    float rsBreakEdge = max(.5 - rsBreak.r, .41 - rsLayer.g)
                      + .17 * (rsSand.g - .5) + .26 * (rsFlake.r - .5);
    float rsChip = (1. - smoothstep(-.14, -.089, rsBreakEdge)) * (.29 + .71 * rsEdge);
    float rsLip = fault(rsBreakEdge + .093, .026) * (.39 + .61 * rsEdge);
    float rsPit = smoothstep(.597, .689, .48 * rsSand.g + .24 * rsFlake.r + .28 * rsQuartz.g);
    float rsCrust = smoothstep(.619, .71, .23 * rsLayer.g + .31 * rsSand.r + .46 * rsQuartz.g);
    float rsCavity = clamp(.71 * rsSplit + .42 * rsBed + .42 * rsChip + .48 * rsPit, 0., .81);

    // Iron colours some beds. Lighter grains collect in discontinuous
    // streaks while the sheltered, lower faces keep their earthy stain.
    float rsIron = smoothstep(.27, .76, .49 * rsMass.r + .38 * rsLayer.g + .13 * rsSand.r);
    float rsGrain = dot(rsSand.rg - .5, vec2(.59, .14)) + .86 * (rsQuartz.r - .5)
                  + rsClose * (rsFines.g - .5);
    float rsTone = .96 + .29 * (rsBreak.g - .5) + .37 * (rsLayer.r - .5)
                 + .31 * (rsFlake.r - .5) + rsGrain;
    vec3 rsRock = mix(diffuseColor.rgb, vec3(dot(diffuseColor.rgb, vec3(.21,.72,.07))), .39);
    rsRock *= mix(vec3(.69,.76,.84), vec3(1.21,1.03,.81), rsIron);
    rsRock *= max(.24, rsTone);
    rsRock += vec3(.095,.084,.066) * (rsCrust + .59 * rsLip);

    // Flood staining follows gravity, independently of each tilted stone.
    // The wet film climbs a little farther up open joints and pores.
    float rsLevel = vWp.y - vBlock.w - .091 * (rsRunoff.r - .5)
                  - .055 * (rsFlake.g - .5) - .043 * rsCavity;
    float rsFringe = 1. - smoothstep(.032, .237, rsLevel);
    float rsFilm = 1. - smoothstep(.003, .075, rsLevel);
    float rsWet = max(rsFilm, uWet * (.66 + .26 * rsRunoff.g + .08 * rsSand.r));
    float rsMoss = smoothstep(.46, .71, .51 * rsRunoff.g + .26 * rsFlake.g + .23 * rsSand.g)
                 * rsFringe * smoothstep(-.038, .032, rsLevel);
    rsRock = mix(rsRock, vec3(.032,.043,.016) * (.75 + .55 * rsGrain), .83 * rsMoss);
    rsRock *= mix(vec3(1.), vec3(.56,.65,.62), rsFringe);
    rsRock *= 1. - .44 * rsWet;
    float rsOpen = smoothstep(-.78, .37, rsLocal.y + .25 * (rsRunoff.r - .5));
    diffuseColor.rgb = rsRock * (1. - rsCavity) * mix(.66, 1., rsOpen);

    // Heights in metres. Use continuous fields for the sharpest ridges so
    // that the normal calculation does not differentiate the AA filter.
    float rsHeight = .021 * rsMass.r + .012 * rsBreak.g + .005 * rsLayer.r
                   + .0034 * rsFlake.r + .0025 * rsSand.r + .0013 * rsQuartz.r + .00052 * rsFines.r
                   - .012 * rsChip - .0018 * rsPit
                   + .006 * smoothstep(.002, .059, abs(rsFaultField))
                   + .003 * smoothstep(.012, .16, abs(rsBedField));`,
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
    normal = normalize(normal - rsSlope * rsStrength / max(1., 1.28 * length(rsSlope)));`,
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
