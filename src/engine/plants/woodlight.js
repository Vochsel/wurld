// Light-space depth over the whole tree population. Unlike the detailed
// moving shadow near the lens, this is independent of the eye and only
// needs refreshing as the sun turns. The atlas keeps each projected
// silhouette and the depth from the sun to the closest patch of leaves.
import * as THREE from 'three'
import { G } from '../shared.js'

// Fit the full population, including crowns, instead of a fixed square
// seen from the sun. At dawn the vertical extent can be only a third of
// the width. A square then wastes most rows while clipping two corners.
function forestBounds(geometry, sizes) {
  const { iAt, iHow } = geometry.attributes
  const box = new THREE.Box3()
  const mid = new THREE.Vector3()
  for (let i = 0; i < iAt.count; i++) {
    const size = sizes[iHow.getW(i)]
    const scale = iAt.getW(i) / size.z
    const radius = size.x * scale * Math.max(1, iHow.getY(i))
    mid.fromBufferAttribute(iAt, i)
    mid.y += size.y * scale
    box.expandByPoint(mid.addScalar(-radius))
    box.expandByPoint(mid.addScalar(2 * radius))
  }
  if (box.isEmpty()) box.expandByPoint(mid)
  return box.expandByScalar(12)
}

export function woodlight(rd, geometry, atlas, octa, { resolution = 2560 } = {}) {
  const scene = new THREE.Scene()
  const buffer = new THREE.WebGLRenderTarget(resolution, resolution, {
    type: THREE.FloatType,
    format: THREE.RedFormat,
    depthBuffer: true,
    magFilter: THREE.NearestFilter,
    minFilter: THREE.NearestFilter,
  })
  const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 5, 8200)
  const bounds = forestBounds(geometry, atlas.uSize.value)
  const projected = new THREE.Box3()
  const shader = new THREE.ShaderMaterial({
    side: THREE.DoubleSide,
    uniforms: { ...atlas, uSun: G.uSun, uSpacing: { value: 1 } },
    vertexShader: `
      attribute vec4 iAt,iHow;
      uniform vec3 uSun;
      uniform vec3 uSize[${atlas.uSize.value.length}];
      uniform float uSpacing,uSizePx,uViews;
      varying vec3 vFrame; varying vec2 vWithin;
      varying float vDepth,vLod;
      ${octa}
      void main(){
        vec3 sz=uSize[int(iHow.w+.5)];
        float scale=iAt.w/sz.z;
        vec3 mid=iAt.xyz+vec3(0.,sz.y*scale,0.);
        float c=cos(iHow.x),s=sin(iHow.x);
        vec3 stretch=vec3(iHow.y,1.,iHow.y);
        vec3 eye=vec3(c*uSun.x-s*uSun.z,uSun.y,c*uSun.z+s*uSun.x)/stretch;
        vec2 cell=floor((.5+.5*octaAt(eye))*(uViews-1.)+.5);
        vec3 d=octaDir(cell/(uViews-1.)*2.-1.);
        vec3 right=normalize(vec3(d.z,0.,-d.x));
        vec3 top=cross(d,right);
        vec3 x=viewMatrix[0].xyz,y=viewMatrix[1].xyz,z=viewMatrix[2].xyz;
        vec3 off=vec3(dot(position.xy,x.xy),dot(position.xy,y.xy),dot(position.xy,z.xy));
        float rad=sz.x*scale*max(1.,iHow.y);
        off*=rad;
        vec3 q=vec3(c*off.x-s*off.z,off.y,c*off.z+s*off.x)/(stretch*sz.x*scale);
        vWithin=vec2(dot(q,right),dot(q,top));
        vFrame=vec3((cell+.5+.5*vWithin)/uViews,iHow.w);
        vLod=clamp(log2(uSpacing*uSizePx/(2.*rad))-.68,0.,4.1);
        vDepth=sz.x*scale/(8195.*length(eye));
        gl_Position=projectionMatrix*viewMatrix*vec4(mid+off,1.);
      }`,
    fragmentShader: `
      precision highp sampler2DArray;
      uniform sampler2DArray uSeen,uFacing;
      uniform float uViews;
      varying vec3 vFrame; varying vec2 vWithin;
      varying float vDepth,vLod;
      void main(){
        if(max(abs(vWithin.x),abs(vWithin.y))>.98)discard;
        float alpha=textureLod(uSeen,vFrame,vLod).a;
        if(alpha<.34)discard;
        float z=textureLod(uFacing,vFrame,vLod).a/alpha;
        float front=gl_FragCoord.z-clamp(2.*z-1.,-.93,.95)*vDepth;
        gl_FragDepth=front;
        gl_FragColor=vec4(1.-front,0.,0.,1.);
      }`,
  })
  const trees = new THREE.Mesh(geometry, shader)
  trees.frustumCulled = false
  scene.add(trees)
  const lightVP = G.uForestMatrix.value
  return {
    buffer,
    refresh() {
      const old = rd.getRenderTarget(),
        sh = rd.shadowMap.autoUpdate
      rd.shadowMap.autoUpdate = false
      camera.position.copy(G.uSun.value)
      camera.position.y = Math.max(0.01, camera.position.y)
      camera.position.normalize().multiplyScalar(4100)
      camera.lookAt(0, 0, 0)
      camera.updateMatrixWorld()
      projected.copy(bounds).applyMatrix4(camera.matrixWorldInverse)
      const { min, max } = projected
      camera.left = min.x
      camera.right = max.x
      camera.bottom = min.y
      camera.top = max.y
      camera.updateProjectionMatrix()
      shader.uniforms.uSpacing.value = Math.sqrt((max.x - min.x) * (max.y - min.y)) / resolution
      lightVP.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse)
      rd.setRenderTarget(buffer)
      rd.clear()
      rd.render(scene, camera)
      G.uForestLight.value = buffer.texture
      rd.setRenderTarget(old)
      rd.shadowMap.autoUpdate = sh
    },
  }
}
