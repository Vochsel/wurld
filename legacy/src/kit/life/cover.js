// A treatment blanket is supported by the guest and the mattress. Sample
// the clothed skin once per settled guest, including the raised toes.
import * as THREE from 'three'
import { microtexture } from '../world/microtexture.js'

const W = 35, D = 47, step = .024, front = .022, half = (W-1)/2
const smooth = THREE.MathUtils.smoothstep
export function profile(m, data, at, originX, base, originZ, angle) {
  const c = Math.cos(angle), s = Math.sin(angle)
  const field = new Float32Array(W*D)
  field.fill(.009)
  const scale = m.hi.map((v,i) => (v-m.lo[i])/65535)
  const body = new Float32Array(m.pos.length)
  function support(u, h, v) {
    if (v < -1 || v > D || u < 0 || u >= W || h < 0) return
    for (let j=Math.max(0,Math.floor(v));j<=Math.min(D-1,Math.ceil(v));j++) {
      for (let k=Math.floor(u);k<=Math.min(W-1,Math.ceil(u));k++)
        field[j*W+k] = Math.max(field[j*W+k],h+.017)
    }
  }
  for (let i=0;i<m.pos.length/3;i++) {
    const x = m.lo[0]+m.pos[3*i]*scale[0], y = m.lo[1]+m.pos[3*i+1]*scale[1], z = m.lo[2]+m.pos[3*i+2]*scale[2]
    let dx = -originX, dy = -base, dz = -originZ
    for (let k=i*4;k<i*4+4;k++) {
      const j = at+m.bone[k]*12, weight = m.weight[k]/255
      if (!weight) break
      dx += weight*(data[j]*x+data[j+1]*y+data[j+2]*z+data[j+3])
      dy += weight*(data[j+4]*x+data[j+5]*y+data[j+6]*z+data[j+7])
      dz += weight*(data[j+8]*x+data[j+9]*y+data[j+10]*z+data[j+11])
    }
    const u = half+(dx*c-dz*s)/step, v = (dx*s+dz*c-front)/step
    body[3*i] = u
    body[3*i+1] = dy
    body[3*i+2] = v
    support(u,dy,v)
  }
  // A long triangle on a thigh can span several rows, leaving the cover
  // free to sink through the middle. Sample its interior as well.
  for (let i=0;i<m.tri0.length;i+=3) {
    const a=m.tri0[i]*3, b=m.tri0[i+1]*3, c=m.tri0[i+2]*3
    if (body[a+2]<0 && body[b+2]<0 && body[c+2]<0) continue
    const u=body[a], h=body[a+1], v=body[a+2]
    const x=body[b]-u, y=body[b+1]-h, z=body[b+2]-v
    const X=body[c]-u, Y=body[c+1]-h, Z=body[c+2]-v
    const n = Math.ceil(Math.max(Math.abs(x),Math.abs(X),Math.abs(z),Math.abs(Z),Math.abs(x-X),Math.abs(z-Z)))
    for (let j=0;j<=n && n>1;j++) for (let k=0;k<=n-j;k++) {
      support(u+(j*x+k*X)/n,h+(j*y+k*Y)/n,v+(j*z+k*Z)/n)
    }
  }
  // Let the fabric bridge the space between knees. Tension is higher
  // lengthwise than across the bed, where the fabric can drop freely.
  const stretch = (i,j,f) => { field[i] = Math.max(field[i],field[j]-f*step) }
  for (let j=0;j<D;j++) {
    for (let i=1;i<W;i++) stretch(j*W+i,j*W+i-1,1.36)
    for (let i=W-2;i>=0;i--) stretch(j*W+i,j*W+i+1,1.36)
  }
  for (let i=W;i<field.length;i++) stretch(i,i-W,.86)
  for (let i=field.length-W-1;i>=0;i--) stretch(i,i+W,.86)
  const quilt = field.slice()
  for (let i=W+1;i<field.length-W-1;i++) if (i%W && i%W!==W-1) {
    quilt[i] = Math.max(field[i]-.006,
      .28*field[i]+.18*(field[i-1]+field[i+1]+field[i-W]+field[i+W]))
  }
  return quilt
}

function cover(scene,keep) {
  const geo = keep(new THREE.PlaneGeometry(1,1,W-1,D-1))
  const positions = geo.attributes.position
  const mat = keep(new THREE.MeshStandardMaterial({
    color:'#f5ecda', side:THREE.DoubleSide, roughness:.91, map:microtexture(),
  }))
  mat.onBeforeCompile = shader => {
    shader.fragmentShader = shader.fragmentShader.replace('#include <map_fragment>',`
      vec4 fibres = texture2D(map,vMapUv*vec2(2.7,3.8));
      float edge = abs(vMapUv.y-.921), feather = max(.001,fwidth(vMapUv.y));
      float piping = 1.-smoothstep(.003,.003+feather,abs(edge-.023));
      float band = 1.-smoothstep(.014,.014+feather,edge);
      diffuseColor.rgb *= 1.+.18*(fibres.b-.5)+.12*(fibres.r-.5);
      diffuseColor.rgb *= mix(vec3(1.),vec3(.31,.46,.39),.83*band+.57*piping);
    `)
  }
  const mesh = new THREE.Mesh(geo,mat)
  mesh.name = 'Treatment blanket'
  mesh.receiveShadow = true
  mesh.frustumCulled = false
  scene.add(mesh)
  let last, amount = -1
  return { mesh, place(shape, t, x,y,z,angle) {
    mesh.visible = true
    mesh.position.set(x,y,z)
    mesh.rotation.y = angle
    if (last === shape && t === amount) return
    last = shape
    amount = t
    for (let j=0;j<D;j++) {
      const row = (D-1)*(1-t)+j*t
      const a = Math.floor(row), b = Math.min(D-1,a+1), mix = row-a
      for (let i=0;i<W;i++) {
        const u = (i-half)*step
        const rim = smooth(Math.abs(u),.385,.409)
        const pos = front+row*step, end = smooth(pos,1.021,1.122)
        const edge = smooth(Math.abs(u),.123,.4)
        const fold = Math.sin(61*u+8*pos+.78*Math.sin(12*pos))
        const h = shape[a*W+i]*(1-mix)+shape[b*W+i]*mix
        const ripple = .006*fold*(.36+edge)+.003*Math.cos(34*pos-17*u)
        const roll = Math.exp(-j*j*.09)*(.014+.045*(1-t))
        positions.setXYZ(j*W+i, u+Math.sign(u)*(.025*edge+.007*rim*Math.sin(24*pos)),
          h+ripple+roll-rim*.132-end*.218,pos-end*.015+.008*Math.cos(16*u))
      }
    }
    positions.needsUpdate = true
    geo.computeVertexNormals()
    geo.computeBoundingSphere()
  } }
}

export function covers(scene,keep) {
  const fitted = new WeakMap(), pool = []
  let n = 0
  return {
    begin() {
      for (let i=0;i<n;i++) pool[i].mesh.visible = false
      n = 0
    },
    draw(p,m,data,at,x,y,z,angle) {
      if (!p.cover || p.cover<.01) return
      if (!fitted.has(p)) fitted.set(p,profile(m,data,at,x,y,z,angle))
      const cloth = pool[n] ||= cover(scene,keep)
      cloth.place(fitted.get(p),smooth(p.cover,0,1),x,y,z,angle)
      n++
    },
  }
}
