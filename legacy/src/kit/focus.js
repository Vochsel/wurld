// Thin-lens focus for a person or a table, deep focus for architecture.
import * as THREE from 'three'
import { ShaderPass } from 'three/examples/jsm/postprocessing/ShaderPass.js'

export function focus(cam, ao, cinema = false) {
  const pass = new ShaderPass({
    defines: { TAPS: cinema ? 44 : 20 },
    uniforms: { tDiffuse: { value: null }, tDepth: { value: null }, near: { value: 1 }, far: { value: 1 }, at: { value: 100 }, keep: { value: 20 }, most: { value: 0 }, px: { value: new THREE.Vector2() } },
    vertexShader: 'varying vec2 vUv; void main(){ vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.); }',
    fragmentShader: `varying vec2 vUv; uniform sampler2D tDiffuse, tDepth; uniform float near, far, at, keep, most; uniform vec2 px;
      float dist(vec2 u){ float z = texture2D(tDepth, u).x; return near * far / (far - z * (far - near)); }
      float soft(float d){
          // Thin-lens defocus grows with inverse depth, and disappears on aerial shots.
          return most * clamp((abs(1. - at / d) - .035) * at / max(.5, keep) * .43, 0., 1.);
      }
      void main(){ vec4 c = texture2D(tDiffuse, vUv); float d = dist(vUv), r = soft(d);
        // most of the picture is in focus: when this spot is and nothing blurry reaches it, leave it alone
        float near4 = max(max(soft(dist(vUv + vec2(most, 0.) * px)), soft(dist(vUv - vec2(most, 0.) * px))), max(soft(dist(vUv + vec2(0., most) * px)), soft(dist(vUv - vec2(0., most) * px)))); if (r < .4 && near4 < .4) { gl_FragColor = c; return; }
        vec3 sum = c.rgb; float w = 1.; float a = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) * .8;
        // A golden-angle disc keeps the sample density uniform. Use the
        // local circle of confusion for fine detail in almost-sharp areas.
          float radius = min(most,max(1.5,max(r,near4)*1.12));
        vec2 dir=vec2(cos(a),sin(a));
        const mat2 stepDir=mat2(-.737369,.67549,-.67549,-.737369);
        for (int i = 1; i <= TAPS; i++) {
          float k = sqrt(float(i) / float(TAPS)) * radius;
          dir=stepDir*dir;
          vec2 u = vUv + dir * k * px;
          float e = dist(u), s = soft(e);
          if (e > d) s = min(s, r);
          float g = smoothstep(k - .8, k + .8, s) * step(.4, s);
          sum += min(texture2D(tDiffuse, u).rgb, vec3(4.)) * g; w += g;
        }
        gl_FragColor = vec4(sum / w, c.a); }`,
  })
  const v = new THREE.Vector3(), U = pass.uniforms
  // point: what to keep sharp; size: how far around it, in metres
  pass.aim = (point, size, H, ease) => {
    cam.updateMatrixWorld(); const d = -v.copy(point).applyMatrix4(cam.matrixWorldInverse).z, away = cam.position.distanceTo(point), k = d > 0 ? 1 - THREE.MathUtils.smoothstep(away, 700, 1600) : 0
    U.at.value += (Math.max(1, d) - U.at.value) * ease; U.keep.value += (Math.max(size, away * 0.13) - U.keep.value) * ease; U.most.value += (k * H * (cinema ? .0075 : .0047) * (1 - THREE.MathUtils.smoothstep(away, 5, 36)) - U.most.value) * ease; pass.enabled = U.most.value > 0.4
    U.near.value = cam.near; U.far.value = cam.far; U.tDepth.value = ao.beautyRenderTarget.depthTexture
  }
  return pass
}
