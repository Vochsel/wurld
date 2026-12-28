// Thin lens focused at the orbit target. The film gate in Three is in
// millimetres, the scene is in metres, and the blur radius is in pixels.
// Skip the extra pass for the long views, where the blur is subpixel.
export function infinityRadius(camera, height, fstop) {
  const focus = camera.focus
  if (!fstop || !focus) return 0
  const f = camera.getFocalLength() / 1000
  if (focus <= f) return 0
  return (0.5 * f * f * height) / (fstop * (focus - f) * (camera.getFilmHeight() / 1000))
}

export const lens = /* glsl */ `
  varying vec2 vUv;
  uniform sampler2D tNow;
  uniform vec2 uRes, uLens, uJitter;
  float disc(float d){
    return min(uRes.y*.0055,uLens.y*abs(1.-uLens.x/d));
  }
  void main(){
    vec2 uv=vUv-uJitter;
    float z=lin(texture2D(tDepth,uv).x);
    float coc=disc(z);
    vec3 centre=texture2D(tNow,vUv).rgb;
    if(coc<.45){gl_FragColor=vec4(centre,1.);return;}
    // Integrate a circular pupil in linear colour. Do not drag the silhouette
    // of a sharp player across the distant foliage behind them.
    vec3 sum=centre;
    float weight=1.;
    vec2 step=vec2(1.,0.);
    mat2 turn=mat2(-.737369,.67549,-.67549,-.737369);
    for(int i=0;i<20;i++){
      float radius=coc*sqrt((float(i)+.5)/20.);
      vec2 offset=step*radius/uRes;
      step=turn*step;
      float distance=lin(texture2D(tDepth,uv+offset).x);
      float w=distance>=z*.94?1.:smoothstep(radius-.45,radius+.45,disc(distance));
      sum+=texture2D(tNow,vUv+offset).rgb*w;
      weight+=w;
    }
    gl_FragColor=vec4(mix(centre,sum/weight,smoothstep(.45,1.02,coc)),1.);
  }
`
