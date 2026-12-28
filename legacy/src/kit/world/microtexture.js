// A seamless height field shared by surface, fabric and street materials.
// Filter it like a photograph so fibres resolve to their mean between pixels.
// The four channels carry stipple, longitudinal grain, weave and pores.
import * as THREE from 'three'

let map
export function microtexture() {
  if (map) return map
  const N = 512, data = new Uint8Array(N*N*4)
  let seed = 81219
  const random = () => ((seed = Math.imul(seed,1664525) + 1013904223 | 0) >>> 0) / 4294967296
  const fields = []
  for (const [w,h] of [[8,8], [32,32], [128,128], [4,64], [16,256]]) {
    const a = Float32Array.from({ length:w*h }, random)
    fields.push((x,y) => {
      const u = x*w/N, v = y*h/N
      const i = Math.floor(u), j = Math.floor(v)
      let f = u-i, g = v-j
      f *= f*(3-2*f); g *= g*(3-2*g)
      const p = j*w, q = ((j+1)%h)*w, b = (i+1)%w
      return (a[p+i]*(1-f)+a[p+b]*f)*(1-g)+(a[q+i]*(1-f)+a[q+b]*f)*g
    })
  }
  const [warp, blotch, fleck, thread, fibre] = fields
  for (let y=0, i=0; y<N; y++) for (let x=0; x<N; x++) {
    const w = warp(x,y), b = blotch(x,y), f = fleck(x,y), s = random()
    const r = y+7*w
    const across = Math.sin(x*Math.PI/4), along = Math.sin(y*Math.PI/4)
    data[i++] = 255*(s*.51+f*.32+b*.17)
    data[i++] = 255*(thread(x,r)*.53+fibre(x,r)*.39+s*.08)
    data[i++] = 255*(.15*s+.85*(.5+.35*across*along+.15*Math.max(across,along)))
    data[i++] = 255*(.37*w+.3*b+.22*f+.11*s)
  }
  map = new THREE.DataTexture(data,N,N)
  map.wrapS = map.wrapT = THREE.RepeatWrapping
  map.magFilter = THREE.LinearFilter
  map.minFilter = THREE.LinearMipmapLinearFilter
  map.anisotropy = 4
  map.generateMipmaps = map.needsUpdate = true
  return map
}
