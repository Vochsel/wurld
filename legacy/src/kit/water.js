// Water: ripples, light playing on the bottom of pools, paler shallows, foam along a shore.
import * as THREE from 'three'
import { reflectSurface } from './film/reflection.js'

export const RIPPLE = `
  uniform float rain;
  // Stagger the impact times, positions and radii in adjacent cells.
  // Fade the rings to zero before the cell boundary and before aliasing.
  vec2 impacts(vec2 p, float t, float px) {
    if (rain < .001 || px > .059) return vec2(0.);
    vec2 pos = p * 1.58;
    vec2 slope = vec2(0.);
    for(int i=0; i<2; i++) {
      vec2 cell = floor(pos);
      vec3 hash = fract(cell.xyx * vec3(.1031,.11369,.13787));
      hash += dot(hash,hash.yzx+19.93);
      hash = fract((hash.xxy+hash.yzz)*hash.zyx);
      float age = fract(t*(1.02 + .71*hash.y) + hash.z);
      vec2 q = fract(pos) - .5 - (hash.xy-.5)*.53;
      float d = length(q), r = d-.201*age;
      float fade = (1.-age)*(1.-smoothstep(.16,.225,d))*smoothstep(0.,.09,age);
      float impulse = sin(r*114.)*exp(-abs(r)*28.)*fade;
      slope += q * (impulse/max(d,.014));
      pos = mat2(-.84,.55,-.55,-.84)*pos*1.167 + vec2(13.1,14.9);
    }
    return slope * (.77*rain*(1.-smoothstep(.01,.059,px)));
  }

  // Caustics from three interfering sets of ripples. The ridges swell,
  // break and recombine, with finer ripples filtered at a distance.
  vec2 chop(vec2 p, float t) {
    vec2 d = vec2(.77,.638);
    vec2 s = vec2(0.);
    float f = 3.1, a = .52;
    vec2 dx = dFdx(p), dy = dFdy(p);
    for(int i=0; i<6; i++) {
      float q = dot(p,d)*f + t*sqrt(5.2*f) + sin(p.y*1.44-t);
      float span = max(abs(dot(dx,d)),abs(dot(dy,d)))*f;
      s += d*cos(q)*a*(1.-smoothstep(.81,3.19,span));
      d = mat2(.293,.956,-.956,.293)*d;
      f *= 1.78;
      a *= .81;
    }
    return s;
  }
  float web(vec2 p, float t){ vec2 q = p + .6 * vec2(sin(p.y * 1.3 + t), cos(p.x * 1.1 - t * .8)); float a = abs(sin(q.x + sin(q.y * .9 - t * .6))), b = abs(sin(q.y * 1.15 + sin(q.x * .8 + t * .7) + 1.7)); return pow(1. - min(a, b), 5.); }
  vec2 swell(vec2 p, float t){ return vec2(cos(p.x * 1.7 + p.y * .6 + t * 1.3) + .6 * cos(p.x * 3.1 - p.y * 2.3 - t * 1.9), cos(p.y * 1.9 - p.x * .5 + t * 1.1) + .6 * cos(p.y * 3.3 + p.x * 2.1 + t * 1.7)); }
`
// One pool. The distance to its edge is worked out per pixel from its outline, so the shallows follow its real shape.
export function pool(ring, air, night, sky) {
  const P = ring.map(([x, y]) => new THREE.Vector2(x, -y)), mt = new THREE.MeshStandardMaterial({ color: '#ffffff', roughness: 0.14 }), wide = Math.min(4.5, Math.sqrt(Math.abs(ring.reduce((a, p, i) => { const q = ring[(i + 1) % ring.length]; return a + p[0] * q[1] - q[0] * p[1] }, 0) / 2)) * 0.3)
  mt.onBeforeCompile = (sh) => {
    Object.assign(sh.uniforms, { edge: { value: P }, tide: air.time, rain: air.rain || { value: 0 }, night, skyC: sky, wide: { value: wide } })
    sh.vertexShader = 'varying vec3 vW;\n' + sh.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>\nvW = (modelMatrix * vec4(position, 1.)).xyz;')
    sh.fragmentShader = `varying vec3 vW; uniform vec2 edge[${P.length}]; uniform float tide, night, wide; uniform vec3 skyC; float lit = 0.;\n${RIPPLE}\n` + sh.fragmentShader
      .replace('#include <color_fragment>', `#include <color_fragment>
        float d = 1e4; for (int i = 0; i < ${P.length}; i++) { vec2 a = edge[i], b = i == ${P.length - 1} ? edge[0] : edge[i + 1], e = b - a, w = vW.xz - a; d = min(d, length(w - e * clamp(dot(w, e) / max(1e-6, dot(e, e)), 0., 1.))); }
        float far = clamp(length(fwidth(vW.xz)) * 1.4, 0., 1.), deep = smoothstep(.1, wide, d + .12 * sin(vW.x * 1.7 + tide) * sin(vW.z * 1.9 - tide));
        vec2 wave = chop(vW.xz, tide*.62);
        wave += impacts(vW.xz, tide, far*.71);
        vec2 bottom = vW.xz + wave*(.027 + .094*deep) + swell(vW.xz, tide)*.046;
        vec2 cells = bottom*5.;
        vec2 g = .5-abs(fract(cells)-.5);
        vec2 width = max(fwidth(cells),vec2(.001));
        vec2 line = (1.-smoothstep(vec2(.004),.021 + width*.55,g))*.038/(.038+width*.49);
        float tile = max(line.x,line.y)*(1.-smoothstep(.015,.215,far));
        lit = web(bottom*3.8, tide*.86) * .64 + web(bottom*6.3+4., -tide*.72) * .36;
        lit = mix(lit, .14, smoothstep(.02,.25,far));
        vec3 col = mix(vec3(.074,.395,.394), vec3(.009,.132,.20), deep);
        col *= (1. - tile * .32) * (.91 + .18*hash31(vec3(floor(bottom*5.),1.))*(1.-smoothstep(.008,.08,far)));
        col *= 1. + lit * mix(1.3,.69,deep) + .12*wave.x;
        col *= .44 + .56*smoothstep(.02,.29,d);
        diffuseColor.rgb = mix(vec3(.016,.095,.125), col, smoothstep(.018,.083,d));`)
      .replace('#include <normal_fragment_maps>', `#include <normal_fragment_maps>
        vec2 sw = (swell(vW.xz, tide)*.019 + wave*.057) * (1. - far); normal = normalize(normal + (viewMatrix * vec4(sw.x, 0., sw.y, 0.)).xyz);`)
      .replace('#include <emissivemap_fragment>', `#include <emissivemap_fragment>
        float fr = pow(1. - clamp(dot(normalize(vViewPosition), normal),0.,1.), 4.); totalEmissiveRadiance += skyC * fr * .18 + diffuseColor.rgb * night * (.7 + lit * .3);
        float lamp = exp(-d * .88) * pow(.5 + .5*sin(vW.x*1.1 + vW.z*.85),6.);
        totalEmissiveRadiance += vec3(.018,.44,.62) * night * lamp * (.75 + lit);`)
    air.film?.water?.surface(sh)
    reflectSurface(sh, air.mirror, true)
  }
  mt.customProgramCacheKey = () => 'pool' + P.length
  return mt
}
// Rivers, lakes and the sea are painted on the ground; the second picture says where. Added to the ground's own shader.
export const shoreline = (s) => `uniform float tide; uniform float night; uniform vec3 skyC;\n${RIPPLE}\n` + s
  .replace('#include <roughnessmap_fragment>', `#include <roughnessmap_fragment>
    float sea = 1. - smoothstep(.32,.75,roughnessFactor);
    float footprint = length(fwidth(vXZ));
    // Use the separate paving mask, so wet roads never become rivers.
    float paving = (1.-sea)*(1.-texture2D(roughnessMap,vRoughnessMapUv).b);
    float closeRange = 1.-smoothstep(.16,1.5,footprint);
    float damp = sqrt(rain)*paving*closeRange;
    float pools = 0.;
    if (rain > .001) {
      float dips = grain(vec3(vXZ*.451,91.))*.73 + grain(vec3(vXZ*1.32,14.))*.27;
      pools = smoothstep(.58-.18*rain,.815-.16*rain,dips)*damp;
      roughnessFactor = mix(roughnessFactor,.46,damp);
      roughnessFactor = mix(roughnessFactor,.091,pools);
      diffuseColor.rgb *= 1.-rain*(1.-sea)*.123-.24*damp-.093*pools;
    }
    if (sea > 0.) {
      float mid = 1.-smoothstep(3.,14.,footprint);
      float land = texture2D(roughnessMap,vRoughnessMapUv,5.).g*.6 + texture2D(roughnessMap,vRoughnessMapUv,3.5).g*.4;
      float shore = smoothstep(.36,.8,land);
      float depth = .58*grain(vec3(vXZ*.013,61.)) + .42*grain(vec3(vXZ*.048,7.));
      vec3 blue = mix(vec3(.009,.089,.142),vec3(.027,.197,.227),depth);
      vec3 col = mix(blue,vec3(.192,.468,.426),shore);
      col += vec3(.5,.62,.6)*(web(vXZ*.22,tide*.5)*.057*mid + web(vXZ*.9,tide*.8)*.084*closeRange);
      float edge = sin(land*26.-tide*.9+sin(vXZ.x*.13)+sin(vXZ.y*.17));
      float foam = smoothstep(.32,.94,edge)*smoothstep(.48,.72,land)*mid;
      col = mix(col,vec3(.91,.96,.95),foam*(.21+.36*depth));
      diffuseColor.rgb = mix(diffuseColor.rgb,col,sea);
      roughnessFactor = mix(roughnessFactor,.174+.073*rain,sea);
    }`)
  .replace('#include <normal_fragment_maps>', `#include <normal_fragment_maps>
    vec2 seaChop = vec2(0.);
    if (sea > .001) {
      seaChop = swell(vXZ*.35,tide)*.047*(1.-smoothstep(1.,6.,footprint));
      seaChop += chop(vXZ*.49,tide*.86)*(.053+.029*rain)*closeRange;
    }
    vec2 sw = seaChop*sea + impacts(vXZ,tide,footprint)*(.069*sea+.023*pools);
    normal = normalize(normal + (viewMatrix*vec4(sw.x,0.,sw.y,0.)).xyz);`)
  .replace('#include <emissivemap_fragment>', `#include <emissivemap_fragment>
    float skyAngle = pow(1.-clamp(dot(normalize(vViewPosition),normal),0.,1.),4.);
    totalEmissiveRadiance += skyC * (sea*.53*skyAngle + (.146*pools+.062*damp)*(.16+.84*skyAngle))*(1.-night*.5);`)
