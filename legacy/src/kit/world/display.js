// The composer's input is linear, unbounded lighting. Both bloom and
// exposure belong here, before the one conversion to sRGB for the display.
// SMAA then detects edges in the same signal the viewer sees.
export const display = /* glsl */ `
  vec3 shoulder(vec3 c) {
    return (c * (1.94*c + .118)) / (c * (1.91*c + .85) + .139);
  }
  vec3 displayColour(vec3 c, vec3 light, float night, float exposure) {
    const vec3 y = vec3(.2126, .7152, .0722);
    c = max(c + light * mix(.027, .062, night), vec3(0.)) * exposure;
    // Keep colour through the mids, gradually desaturating intense lights.
    float luma = dot(c, y);
    vec3 byChannel = shoulder(c);
    vec3 byValue = c * shoulder(vec3(luma)).x / max(.0001, luma);
    vec3 outRGB = mix(byChannel, byValue, .31*(1.-smoothstep(.25,1.7,luma)));
    float yOut = dot(outRGB, y);
    outRGB = mix(vec3(yOut), outRGB, mix(.936, .99, smoothstep(.02, .6, yOut)));
    outRGB *= mix(vec3(.963,.993,1.047), vec3(1.014,1.004,.987), smoothstep(.01,.49,yOut));
    outRGB = clamp(outRGB, 0., 1.);
    return mix(outRGB * 12.92, 1.055 * pow(outRGB, vec3(1./2.4)) - .055, step(.0031308, outRGB));
  }
`
