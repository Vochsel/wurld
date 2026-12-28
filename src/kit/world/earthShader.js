// Both the venue and Earth use the same WebGL canvas. At the join the
// planet shader composites directly over the display-referred ground pass.
import { planetSurface } from '../film/planet.js'

export const vertexShader = /* glsl */ `
  varying vec3 vDir;
  void main() {
    vec2 slopes = position.xy / vec2(projectionMatrix[0][0],projectionMatrix[1][1]);
    vDir = (vec4(slopes,-1.,0.) * viewMatrix).xyz;
    gl_Position = vec4(position.xy,0.,1.);
  }
`

export const fragmentShader = planetSurface + /* glsl */ `
  uniform float opacity, pitch, cover;
  uniform vec2 drift;
  uniform int steps;

  // Intersect rays with a broken cloud deck tied to the venue. This is
  // expressed in kilometres in the local tangent plane, including wind.
  vec3 lowCloud(vec3 colour,vec3 ray) {
    float h = high*R;
    if (h>52. || h<1.32 || cover<.027) return colour;
    vec3 north = cross(centre,east);
    vec2 slope = vec2(dot(ray,east),dot(ray,north))/max(.73,-dot(ray,centre));
    vec3 key = vec3(dot(sun,east),dot(sun,north),abs(dot(sun,centre)));
    float top = min(h,3.21);
    float stepSize = (top-1.32)/float(steps);
    vec3 light = mix(vec3(.96,.96,1.),vec3(.221,.293,.445),dusk);
    vec3 base = mix(vec3(.501,.629,.761),vec3(.042,.073,.135),dusk);
    vec3 energy=vec3(0.);
    float through = 1.;
    vec2 offset = eyeKm - vec2(drift.x,-drift.y)*.001;
    for(int i=0;i<16;i++) {
      if (i>=steps || through<.025) break;
      float z = top - (float(i)+.5)*stepSize;
      float f = (z-1.32)/1.89;
      vec3 p = vec3((h-z)*slope + offset,z);
      vec3 a = p*vec3(.177,.158,.23) + centre*.57;
      vec3 curl = texture(weather,a*.367+.19).rgb-.5;
      a += curl*.361;
      float big = depthNoise(a);
      float surface = big+.48*depthNoise(a*2.41+.41)+.18*depthNoise(a*6.7);
      float profile = smoothstep(.0,.16,f)*(1.-smoothstep(.31,1.,f));
      float value = surface+.139*cover-.125-.13*(1.-profile);
      float density = smoothstep(-.012,.137,value)*profile;
      float bright = clamp(.41+.62*f+1.61*(big-depthNoise(a+.091*key)),.0,1.);
      float absorb = 1.-exp(-density*stepSize*(.83+cover*1.54));
      energy += through*absorb*mix(base,light,bright);
      through *= 1.-absorb;
    }
    float fade = 1.-smoothstep(14.,52.,h);
    return mix(colour,colour*through+energy,fade*(.71+.18*cover));
  }

  // Small fixed stars track directions in space, including during a drag.
  vec3 sky(vec3 ray, float impact) {
    vec2 xy = sphere(ray)*vec2(2352.,1176.);
    vec2 tile = floor(xy);
    float k = rand(tile);
    float size = max(.09,pitch*363.);
    vec2 d = (fract(xy)-.5)/size;
    float pinpoint = smoothstep(.967,1.,k)*exp(-dot(d,d)*2.2);
    vec3 colour = vec3(.009,.018,.041) + vec3(.63,.77,1.)*pinpoint;
    float lit = dot(normalize(cameraPosition-dot(cameraPosition,ray)*ray),sun);
    vec3 glow = mix(vec3(.039,.074,.153),vec3(.271,.567,.922),smoothstep(-.36,.46,lit));
    glow += vec3(.61,.229,.096)*exp(-abs(lit-.04)*8.);
    float h = max(0.,impact-1.);
    return colour + glow*(.68*exp(-h*226.)+.13*exp(-h*74.));
  }
  void main() {
    vec3 ray=normalize(vDir);
    float impact=length(cross(ray,cameraPosition));
    float feather=max(.00001,.57*fwidth(impact));
    float globe=1.-smoothstep(1.-feather,1.+feather,impact);
    vec3 c=vec3(0.);
    if (globe>.0) c=lowCloud(shadeEarth(ray),ray);
    if (globe<1.) c=mix(sky(ray,impact),c,globe);
    gl_FragColor=vec4(c,opacity);
  }
`
