// At the end of the satellite pass a small bank of broken low cloud is
// integrated in kilometres above the site. This uses the same rays, bank
// angle and vertical velocity as the globe, in both directions of travel.
import * as THREE from 'three'
import { FullScreenQuad } from 'three/examples/jsm/postprocessing/Pass.js'
import { noise } from '../clouds.js'
import { underCloud } from './orbit.js'

const shader = /* glsl */ `
  precision highp sampler3D;
  uniform sampler3D field;
  uniform float altitude, roll, night, seed, aspect, dry;
  varying vec2 vUv;

  float mass(vec3 p) {
    vec3 a=texture(field,p).rgb;
    vec3 b=texture(field,p*2.083+.137).rgb;
    return dot(a,vec3(.274,.039,.381)) + dot(b,vec3(.14,.03,.136));
  }

  void main() {
    vec2 screen=(vUv-.5)*vec2(aspect,1.);
    vec2 guide=mat2(cos(roll),sin(roll),-sin(roll),cos(roll))*screen*.53589838;
    vec3 ray=vec3(guide,-1.);
    // A shallow cumulus deck with a level condensation base. At cruising
    // altitude individual lobes disappear into the haze over the landscape.
    float low=mix(1.65,2.02,dry), top=mix(3.18,2.85,dry);
    float a=max(.0,altitude-top), b=max(.0,altitude-low);
    float stepSize=(b-a)/28.;
    float random=fract(52.9829189*fract(dot(gl_FragCoord.xy,vec2(.06711056,.00583715))));
    vec3 key=normalize(vec3(-.72,.41,.56));
    vec3 white=mix(vec3(1.,.986,.94),vec3(.336,.42,.581),night);
    vec3 grey=mix(vec3(.526,.628,.745),vec3(.067,.104,.178),night);
    vec3 sum=vec3(0.);
    float through=1.;
    for(int i=0;i<28;i++) {
      if(through<.012 || stepSize<=.0) break;
      vec3 p=vec3(0.,0.,altitude)+ray*(a+stepSize*(float(i)+random));
      float h=(p.z-low)/(top-low);
      vec3 wind=texture(field,p*.046+vec3(.21,seed,.46)).rgb-.5;
      vec3 q=p*vec3(.245,.211,.301)+vec3(seed,.19,-.39);
      q.xy=mat2(.947,.321,-.321,.947)*q.xy;
      q+=wind*.486;
      float v=mass(q)+.221*wind.b+.07*wind.r;
      float bank=smoothstep(.0,.12,h)*(1.-smoothstep(.39,1.,h));
      float cover=v-.566-.035*dry-.16*(1.-bank);
      if(cover<-.045) continue;
      float fine=texture(field,q*6.2+.51).g-.46;
      float rim=texture(field,q*13.5-.33).r-.46;
      float density=smoothstep(-.013,.11,cover+.132*fine+.064*rim)*bank;
      float shade=mass(q+key*.069);
      float bright=clamp(.44+.56*h+(v-shade)*1.97-.25*smoothstep(.49,.69,shade),.04,1.);
      vec3 light=mix(grey,white,bright);
      light+=night*(1.-h)*vec3(.116,.067,.035);
      float opacity=1.-exp(-stepSize*density*(3.74-1.55*dry));
      sum+=through*light*opacity;
      through*=1.-opacity;
    }
    float scale=(1.-smoothstep(17.,54.,altitude))*(.92-.31*dry);
    gl_FragColor=vec4(sum,1.-through)*scale;
  }`

export function approach(rd, aspect) {
  const uniforms = {
    field: { value: noise() },
    altitude: { value: 0 },
    roll: { value: 0 },
    seed: { value: 0 },
    dry: { value: 0 },
    night: { value: 0 },
    aspect: { value: aspect },
  }
  const layer = new FullScreenQuad(
    new THREE.ShaderMaterial({
      uniforms,
      depthTest: false,
      depthWrite: false,
      vertexShader: 'varying vec2 vUv; void main(){ vUv = uv; gl_Position = vec4(position.xy,0.,1.); }',
      fragmentShader: shader,
    }),
  )
  return (tau, site, roll) => {
    uniforms.altitude.value = underCloud(tau) / 1000
    uniforms.roll.value = roll
    uniforms.night.value = Number(site.night)
    uniforms.dry.value = Number(!!site.desert)
    uniforms.seed.value = (site.at[1] * 0.114 + 24) % 1
    layer.render(rd)
    return rd.domElement
  }
}
