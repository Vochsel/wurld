// A local impulse displaces the simulated surface and throws a few drops
// off its rim. Their motion is evaluated in simulation time, including
// between wave steps. No particle state depends on the frame rate.
import * as THREE from 'three'
import { CLOUDSHADE, NOISE, dice, soft } from '../shared.js'
import { RAY_SHADOW } from '../post.js'

const count = 4
const drops = 22

// The grid transports the long wave. Below its spatial resolution two
// narrow bands move outwards at their group speeds. Individual crests
// travel at the phase speed of the same gravity-capillary dispersion law.
export const RINGLETS = /* glsl */ `
uniform vec4 uImpact[${count}];
uniform int uImpactCount;
vec2 ringlets(vec2 p,vec2 current,float px,float depth){
  vec2 result=vec2(0.);
  for(int i=0;i<${count};i++){
    if(i>=uImpactCount)break;
    vec4 event=uImpact[i];
    float t=uTime-event.z;
    vec2 q=p-event.xy-current*t*.81;
    float r=length(q);
    if(t<=0.||r>.75)continue;
    vec2 k=vec2(32.,77.);
    vec2 omega=sqrt(9.81*k+.000073*k*k*k);
    vec2 speed=(9.81+.000219*k*k)/(2.*omega);
    vec2 band=(r-.056-speed*t)*vec2(8.9,14.);
    vec2 profile=exp(-band*band)*(1.-smoothstep(1.,4.,px*k));
    float h=dot(cos((r-.056)*k-omega*t)*profile,vec2(.128,.073));
    float fade=smoothstep(.014,.115,t)*smoothstep(.005,.039,r)*exp(-t*1.76);
    result+=h*fade*event.w*q/max(.001,r);
  }
  return result*smoothstep(.01,.116,depth);
}
`

const vertex = /* glsl */ `
varying vec3 vW,vN;
void main(){
  vW=(instanceMatrix*vec4(position,1.)).xyz;
  vN=normal/vec3(instanceMatrix[0].x,instanceMatrix[1].y,instanceMatrix[2].z);
  gl_Position=projectionMatrix*viewMatrix*vec4(vW,1.);
}`
const fragment = /* glsl */ `
varying vec3 vW,vN;
uniform vec3 uSun,uSunCol,uWind;
uniform float uTime,uCloudy,uCeilSpan;
uniform sampler2D tPano,uCeil;
${NOISE}${CLOUDSHADE}${RAY_SHADOW}
void main(){
  vec3 eye=normalize(cameraPosition-vW),n=normalize(vN);
  vec3 r=reflect(-eye,n);
  vec3 sky=textureLod(tPano,vec2(atan(r.z,r.x)*.15915494+.5,asin(clamp(r.y,-1.,1.))*.31830989+.5),2.).rgb;
  float sun=hillShade(vW)*cloudShade(vW)*sunRay(vW,vec2(0.));
  float shine=pow(max(0.,dot(r,uSun)),41.)*sun;
  float f=pow(1.-max(0.,dot(eye,n)),3.);
  gl_FragColor=vec4(sky*(.18+.69*f)+uSunCol*shine,1.);
}`

export function splash(uniforms, waterBeds) {
  const hits = Array.from({ length: count }, () => new THREE.Vector4())
  uniforms.uImpact = { value: hits }
  uniforms.uImpactCount = { value: 0 }
  const material = new THREE.ShaderMaterial({ uniforms, vertexShader: vertex, fragmentShader: fragment })
  const mesh = new THREE.InstancedMesh(new THREE.IcosahedronGeometry(1, 1), material, count * drops)
  mesh.instanceMatrix.setUsage(THREE.DynamicDrawUsage)
  mesh.name = 'Spray'
  mesh.frustumCulled = false
  mesh.visible = false
  mesh.renderOrder = 3
  const down = new THREE.Raycaster(new THREE.Vector3(), new THREE.Vector3(0, -1, 0))
  const events = []
  function launch(x, z, power, start) {
    if (Math.abs(power) < 0.12) return
    down.ray.origin.set(x, 10000, z)
    const hit = down.intersectObjects(waterBeds, false)[0]
    if (!hit) return
    const r = dice(Math.round(614 * x + 192 * z + 225 * start))
    const particles = []
    const strength = Math.abs(power) / 0.6
    for (let i = 0; i < drops; i++) {
      const theta = 2.39996 * i + r() * 0.56
      const rise = (0.43 + 0.99 * r()) * strength,
        speed = 0.09 + 0.49 * r()
      particles.push({
        rise,
        speed,
        dx: Math.cos(theta),
        dz: Math.sin(theta),
        delay: r() * 0.046,
        size: (0.0011 + 0.0032 * r() ** 2) * strength,
      })
    }
    if (events.length === count) events.shift()
    events.push({ start, x, z, y: hit.point.y, power, particles })
  }
  const pose = new THREE.Matrix4(),
    at = new THREE.Vector3(),
    size = new THREE.Vector3()
  function update(time) {
    for (let i = events.length - 1; i >= 0; i--) {
      const age = time - events[i].start
      if (age < 0 || age > 1.7) events.splice(i, 1)
    }
    uniforms.uImpactCount.value = events.length
    mesh.count = 0
    for (const [i, event] of events.entries()) {
      const { x, y, z, start, power, particles } = event
      hits[i].set(x, z, start, power)
      for (const p of particles) {
        const t = time - start - p.delay
        const h = t * (p.rise - 4.905 * t)
        if (h <= 0) continue
        const d = 0.035 + p.speed * t
        const radius = p.size * soft(0, 0.013, h)
        at.set(x + d * p.dx, y + h, z + d * p.dz)
        size.set(radius, radius * (1 + 0.72 * Math.abs(p.rise - 9.81 * t)), radius)
        mesh.setMatrixAt(mesh.count++, pose.makeScale(size.x, size.y, size.z).setPosition(at))
      }
    }
    mesh.visible = mesh.count > 0
    if (mesh.visible) mesh.instanceMatrix.needsUpdate = true
  }
  return { mesh, launch, update }
}
