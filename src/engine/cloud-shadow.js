// Integrate the actual sky density along the sun direction once per light
// change. Advection in the scene and in this map uses the same wind. The red
// channel copies the terrain horizon so the materials need one sampler.
import * as THREE from 'three'
import { FullScreenQuad } from 'three/examples/jsm/postprocessing/Pass.js'
import { G, NOISE } from './shared.js'

export function cloudShadow(rd, sky, uniforms) {
  const target = new THREE.WebGLRenderTarget(384, 384, {
    format: THREE.RGFormat,
    type: THREE.HalfFloatType,
    depthBuffer: false,
    minFilter: THREE.LinearFilter,
    magFilter: THREE.LinearFilter,
  })
  const hill = { value: null },
    origin = { value: new THREE.Vector2() }
  // The rain deck attenuates the direct source as a whole. Only the
  // independent convective layer belongs in this advected map.
  const layer = { value: new THREE.Vector4() }
  const pass = new FullScreenQuad(
    new THREE.ShaderMaterial({
      uniforms: { ...uniforms, ...G, tHill: hill, uDrift: origin, uCloudLayer: layer },
      depthTest: false,
      depthWrite: false,
      vertexShader: 'varying vec2 vUv; void main(){ vUv=uv; gl_Position=vec4(position.xy,0.,1.); }',
      fragmentShader: `
      varying vec2 vUv;
      uniform sampler2D tHill;
      uniform float uTime;
      uniform vec3 uSun,uSunCol,uWind;
      ${NOISE}${sky}
      void main(){
        float ceiling=texture2D(tHill,vUv).r;
        float total=0.;
        if(uSun.y>.008&&uCover>.018){
          vec2 start=(vUv-.5)*12288.;
          float dy=uSun.y;
          vec2 interval=layerSpan(0.,dy);
          float path=min(interval.y-interval.x,14200.);
          float stride=path/29.;
          float first=interval.x;
          for(int i=0;i<29;i++){
            float t=first+(float(i)+.5)*stride;
            vec3 p=vec3(start.x,0.,start.y)+uSun*t;
            p.y+=dot(uSun.xz,uSun.xz)*t*t/(2.*eR);
            total+=cloudAt(p,false,31.);
          }
          total*=stride*.0092;
        }
        gl_FragColor=vec4(ceiling,exp(-total),0.,1.);
      }`,
    }),
  )
  return {
    refresh(terrain) {
      if (terrain) hill.value = terrain
      if (!hill.value) return
      const old = rd.getRenderTarget()
      layer.value.copy(uniforms.uCloudLayer.value).setZ(0)
      // Whole texels keep the same samples on a long flight or a seek.
      origin.value.copy(G.uDrift.value).divideScalar(32).round().multiplyScalar(32)
      G.uCloudOffset.value.subVectors(G.uDrift.value, origin.value)
      rd.setRenderTarget(target)
      pass.render(rd)
      rd.setRenderTarget(old)
      G.uCeil.value = target.texture
    },
    move() {
      if (G.uCloudOffset.value.subVectors(G.uDrift.value, origin.value).lengthSq() > 2400 ** 2) this.refresh()
    },
  }
}
