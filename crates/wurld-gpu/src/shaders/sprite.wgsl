// Particles as soft discs that face the camera, and curves as ribbons.

struct SpriteIn {
    @location(0) corner: vec2<f32>,
    @location(1) centre: vec4<f32>, // xyz, radius
    @location(2) color: vec4<f32>,  // rgb, alpha
    @location(3) glow: vec4<f32>,   // emitted rgb, unused
}

struct SpriteOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) world: vec3<f32>,
    @location(3) glow: vec3<f32>,
}

fn flat_light(world: vec3<f32>) -> vec3<f32> {
    let up = vec3<f32>(0.0, 1.0, 0.0);
    return sky_irradiance(up) + frame.sun_color.rgb * 0.6;
}

@vertex
fn vs_sprite(in: SpriteIn) -> SpriteOut {
    let to_camera = normalize(frame.camera.xyz - in.centre.xyz);
    let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), to_camera) + vec3<f32>(1e-5, 0.0, 0.0));
    let up = cross(to_camera, right);
    let world = in.centre.xyz + (right * in.corner.x + up * in.corner.y) * in.centre.w;
    var out: SpriteOut;
    out.clip = frame.view_proj * vec4<f32>(world, 1.0);
    out.uv = in.corner;
    out.color = in.color;
    out.world = world;
    out.glow = in.glow.rgb;
    return out;
}

@fragment
fn fs_sprite(in: SpriteOut) -> @location(0) vec4<f32> {
    let r2 = dot(in.uv, in.uv);
    if r2 > 1.0 {
        discard;
    }
    let alpha = in.color.a * (1.0 - smooth01(0.55, 1.0, r2));
    let color = in.color.rgb * flat_light(in.world) + in.glow;
    let fog = fog_amount(in.world);
    return vec4<f32>(mix(color, frame.fog_color.rgb, fog) * alpha, alpha);
}

struct RibbonIn {
    @location(0) position: vec4<f32>, // xyz, half width (signed by side)
    @location(1) tangent: vec4<f32>,  // xyz, alpha
    @location(2) color: vec4<f32>,    // rgb, unused
    @location(3) glow: vec4<f32>,
}

@vertex
fn vs_ribbon(in: RibbonIn) -> SpriteOut {
    let to_camera = normalize(frame.camera.xyz - in.position.xyz);
    let side = normalize(cross(in.tangent.xyz, to_camera) + vec3<f32>(0.0, 1e-5, 0.0));
    let world = in.position.xyz + side * in.position.w;
    var out: SpriteOut;
    out.clip = frame.view_proj * vec4<f32>(world, 1.0);
    out.uv = vec2<f32>(sign(in.position.w), 0.0);
    out.color = vec4<f32>(in.color.rgb, in.tangent.w);
    out.world = world;
    out.glow = in.glow.rgb;
    return out;
}

@fragment
fn fs_ribbon(in: SpriteOut) -> @location(0) vec4<f32> {
    let alpha = in.color.a * (1.0 - smooth01(0.7, 1.0, abs(in.uv.x)));
    let color = in.color.rgb * flat_light(in.world) + in.glow;
    let fog = fog_amount(in.world);
    return vec4<f32>(mix(color, frame.fog_color.rgb, fog) * alpha, alpha);
}
