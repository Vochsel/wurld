// Shared by the tiled and timber floor shaders and by the pools. Only attached
// when the off-screen renderer supplies a mirror texture. The mip pyramid
// approximates the way rough reflections lose detail with distance.
export function reflectSurface(shader, mirror, water = false) {
  if (!mirror) return
  Object.assign(shader.uniforms, mirror)
  shader.fragmentShader =
    /* glsl */ `
    uniform sampler2D reflection;
    uniform mat4 projectMirror;
    uniform float waterline, reflectivityFade;
    uniform sampler2D floorLight;
    uniform vec4 floorOrigin, floorBasis;
    vec3 reflectedScene(vec3 pt, vec2 slope, float blur) {
      vec4 screen = projectMirror * vec4(pt, 1.);
      vec2 uv = screen.xy / screen.w * .5 + .5;
      vec2 border = smoothstep(vec2(0.), vec2(.04), min(uv, 1. - uv));
      return textureLod(reflection, clamp(uv + slope * border, .001, .999), blur).rgb;
    }
  ` +
    shader.fragmentShader.replace(
      '#include <opaque_fragment>',
      (water
        ? /* glsl */ `
    if (abs(vW.y - waterline) < .03) {
      float angle = clamp(dot(normal,normalize(vViewPosition)),0.,1.);
      float fresnel = .023 + .95 * pow(1. - angle, 4.65);
      vec3 ripple = inverseTransformDirection(normal,viewMatrix);
      vec2 shift = (mat3(viewMatrix)*vec3(ripple.x,0.,ripple.z)).xy;
      vec2 offset = vec2(shift.x * .24, -shift.y * .49 + .27 * ripple.z);
      vec3 bounced = reflectedScene(vW, offset, .58 + length(ripple.xz)*11.);
      outgoingLight = mix(outgoingLight, bounced, min(.92, fresnel*1.21)*reflectivityFade);
    }
  `
        : /* glsl */ `
    if (floorOrigin.w > 0. && vWo.y < floorOrigin.z + .92) {
      vec2 uv = mat2(floorBasis.xy,floorBasis.zw)*(vWo.xz-floorOrigin.xy)*floorOrigin.w + .5;
      vec2 baked = texture2D(floorLight,uv).rg;
      float h = abs(vWo.y-floorOrigin.z);
      float contact = 1.-smoothstep(.04,.24,h);
      float occlusion = min(.75,baked.r*(.035+.84*contact));
      vec3 warm = vec3(1.,.713,.453)*baked.g;
      outgoingLight += diffuseColor.rgb*warm*(.18+.13*contact)*(1.-smoothstep(.42,.91,h));
      outgoingLight *= 1.-occlusion;
    }
    if (abs(vWo.y - waterline) < .017 && inverseTransformDirection(normal,viewMatrix).y > .96 && roughnessFactor < .75) {
      float graze = 1. - clamp(dot(normal,normalize(vViewPosition)),0.,1.);
      float polish = 1. - smoothstep(.2,.74,roughnessFactor);
      float fresnel = (.043 + .74 * pow(graze,4.))*(.45 + .55*polish);
      float blur = clamp(.48 + roughnessFactor * 5.8 + graze * .66,0.,5.);
      vec3 bounced = reflectedScene(vWo, vec2(0.), blur);
      outgoingLight = mix(outgoingLight, min(bounced,vec3(4.)), fresnel*reflectivityFade);
    }
  `) + '\n#include <opaque_fragment>'
    )
}
