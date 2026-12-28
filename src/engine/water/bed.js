// A local view of the submerged scene. Screen-space refraction alone
// cannot see a pebble below the bottom edge of the viewport. Draw the
// actual stream bed, shoreline and stones with the existing lighting and
// shadow maps. Exclude the canopy and structures overhanging the water.
import * as THREE from 'three'
import { G } from '../shared.js'

const layer = 30
export function includeInBed(group) {
  group.traverse((object) => {
    if (object.isMesh) object.layers.enable(layer)
  })
}

export function bedPass(ground, uniforms, quality) {
  const high = quality === 'high'
  const n = high ? 1280 : 640
  let span = 8
  const target = new THREE.WebGLRenderTarget(2, 2, {
    type: THREE.HalfFloatType,
    depthTexture: new THREE.DepthTexture(2, 2),
  })
  // Look along a typical transmitted ray rather than straight down. This
  // records the sides of submerged objects, including the rock faces.
  const camera = new THREE.OrthographicCamera(-span * 0.5, span * 0.5, span * 0.5, -span * 0.5, 0.1, 17)
  camera.layers.set(layer)
  camera.up.set(0, 0, -1)
  const centre = new THREE.Vector3(),
    view = new THREE.Vector3()
  const projection = new THREE.Matrix4()
  const mix = { value: 0 }
  const { uPlay, uMid, uFar, uFarSpan } = ground.uniforms
  Object.assign(uniforms, {
    tBedColour: { value: target.texture },
    tBedHeight: { value: target.depthTexture },
    uBedProjection: { value: projection },
    uBedMix: mix,
    tTerrain: { value: uPlay.value },
    uTerrainSpan: { value: 768 },
  })
  includeInBed(ground.mesh)
  const sun = new THREE.Vector3(),
    rotation = new THREE.Quaternion()
  let ready = false,
    last = -Infinity,
    draws = 0
  return {
    target,
    camera,
    get draws() {
      return draws
    },
    render(rd, scene, cam, reach, forward) {
      mix.value = 0
      // Only the closest level is needed to distinguish gravel from rock.
      const e = Math.max(Math.abs(cam.position.x), Math.abs(cam.position.z))
      uniforms.tTerrain.value = (e < 371 ? uPlay : e < 752 ? uMid : uFar).value
      uniforms.uTerrainSpan.value = e < 371 ? 768 : e < 752 ? 1600 : uFarSpan.value
      if (quality === 'smooth' || !reach || reach.proximity >= 13) return
      if (!ready) {
        scene.traverse((o) => {
          if (o.isLight) o.layers.enable(layer)
        })
        target.setSize(n, n)
        ready = true
      }
      const { normal, at, proximity } = reach
      const altitude = Math.max(0, normal.dot(cam.position) - normal.dot(at))
      const width = Math.min(13, Math.round(7 + 4.25 * altitude) * 0.5)
      const resized = span !== width
      if (resized) {
        span = width
        camera.left = camera.bottom = -span * 0.5
        camera.top = camera.right = span * 0.5
        camera.updateProjectionMatrix()
      }
      const ahead = Math.min(span * 0.36, 3.75)
      const step = (span / n) * 48
      const x = Math.round((cam.position.x + forward.x * ahead) / step) * step
      const z = Math.round((cam.position.z + forward.z * ahead) / step) * step
      const y = at.y - ((x - at.x) * normal.x + (z - at.z) * normal.z) / normal.y
      const seconds = G.uTime.value
      if (
        resized ||
        centre.x !== x ||
        centre.z !== z ||
        Math.abs(centre.y - y) > 0.042 ||
        !sun.equals(G.uSun.value) ||
        seconds < last ||
        seconds - last > 0.31 ||
        Math.abs(rotation.dot(cam.quaternion)) < 0.998
      ) {
        centre.set(x, y, z)
        view.set(forward.x * 0.701, 0, forward.z * 0.701)
        view.y = -Math.sqrt(1 - view.lengthSq())
        camera.position.copy(centre).addScaledVector(view, -8)
        camera.lookAt(centre)
        camera.updateMatrixWorld()
        projection.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse)
        // A wide shadow cascade can leave the terrain hidden on the very
        // first frame after a camera cut. The bed still needs its geometry.
        const visible = ground.mesh.visible
        try {
          ground.mesh.visible = true
          rd.setRenderTarget(target)
          rd.clear()
          rd.render(scene, camera)
        } finally {
          ground.mesh.visible = visible
        }
        rotation.copy(cam.quaternion)
        sun.copy(G.uSun.value)
        last = seconds
        draws++
      }
      mix.value = 1 - THREE.MathUtils.smoothstep(proximity, 7, 13)
    },
  }
}

export const BED = /* glsl */ `
uniform sampler2D tBedColour,tBedHeight,tTerrain;
uniform mat4 uBedProjection;
uniform float uBedMix,uTerrainSpan;
float stoneAt(vec3 p){
  vec2 uv=p.xz/uTerrainSpan+.5;
  float above=p.y-texture2D(tTerrain,uv).r;
  return smoothstep(.016,.071,above)*inFrame(uv);
}

// WebGL depth textures without comparison use nearest filtering. Use
// bilinear depths for the short rays here to avoid voxel-like contours.
float floorGap(vec3 q){
  ivec2 size=textureSize(tBedHeight,0);
  vec2 xy=clamp(q.xy*vec2(size)-.5,vec2(0.),vec2(size)-1.001);
  ivec2 i=ivec2(xy);
  vec2 f=fract(xy);
  float a=texelFetch(tBedHeight,i,0).x;
  float b=texelFetch(tBedHeight,i+ivec2(1,0),0).x;
  float c=texelFetch(tBedHeight,i+ivec2(0,1),0).x;
  float d=texelFetch(tBedHeight,i+ivec2(1),0).x;
  return mix(mix(a,b,f.x),mix(c,d,f.x),f.y)-q.z;
}

// Stop at the nearest submerged surface, including the side of a boulder.
// Bilinear colour is sampled just inside the bracket after depth refinement.
float bedTrace(vec3 ray,out float travel,out vec3 colour){
  vec3 q=(uBedProjection*vec4(vW,1.)).xyz*.5+.5;
  vec3 slope=mat3(uBedProjection)*ray*.5;
  float visibility=uBedMix*inFrame(q.xy);
  travel=0.;
  colour=vec3(0.);
  if(visibility==0.||slope.z<.001)return 0.;
  float base=floorGap(q)/slope.z;
  visibility*=smoothstep(-.013,.047,base)*(1.-smoothstep(2.72,3.29,base));
  if(visibility==0.)return 0.;
  float maxPath=clamp(base+.51,.34,3.1);
  float a=0.,b=0.;
  for(int i=1;i<=BED_STEPS;i++){
    b=maxPath*(float(i)/float(BED_STEPS));
    if(floorGap(q+b*slope)<=0.)break;
    a=b;
  }
  if(a==b)return 0.;
  for(int i=0;i<5;i++){
    float m=.5*(a+b);
    if(floorGap(q+slope*m)>0.)a=m;else b=m;
  }
  vec2 at=q.xy+b*slope.xy;
  vec4 sampleBed=texture2D(tBedColour,at);
  travel=b;
  colour=sampleBed.rgb;
  return visibility*inFrame(at)*sampleBed.a;
}
`
