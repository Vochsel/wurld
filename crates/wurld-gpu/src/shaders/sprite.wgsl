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

struct RibbonOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,       // across, along
    @location(1) color: vec4<f32>,
    @location(2) world: vec3<f32>,
    @location(3) glow: vec3<f32>,
    @location(4) tangent: vec3<f32>,
    @location(5) side: vec3<f32>,
    @location(6) @interpolate(flat) kind: f32,
}

@vertex
fn vs_ribbon(in: RibbonIn) -> RibbonOut {
    let toward = frame.camera.xyz - in.position.xyz;
    let to_camera = normalize(toward);
    let side = normalize(cross(in.tangent.xyz, to_camera) + vec3<f32>(0.0, 1e-5, 0.0));
    var half_width = in.position.w;
    if in.color.w > 0.5 {
        // Nothing solid gets thinner than most of a pixel, or it breaks up into dots.
        let depth = max(dot(-toward, frame.forward.xyz), 1e-3);
        let up = vec3<f32>(frame.view_proj[0].y, frame.view_proj[1].y, frame.view_proj[2].y);
        let pixel = depth * 2.0 * frame.viewport.w / max(length(up), 1e-4);
        half_width = sign(half_width) * max(abs(half_width), pixel * 0.45);
    }
    let world = in.position.xyz + side * half_width;
    var out: RibbonOut;
    out.clip = frame.view_proj * vec4<f32>(world, 1.0);
    out.uv = vec2<f32>(sign(in.position.w), in.glow.w);
    out.color = vec4<f32>(in.color.rgb, in.tangent.w);
    out.world = world;
    out.glow = in.glow.rgb;
    out.tangent = in.tangent.xyz;
    out.side = side;
    out.kind = in.color.w;
    return out;
}

// Trails and sparks, blended.
@fragment
fn fs_ribbon(in: RibbonOut) -> @location(0) vec4<f32> {
    if in.kind > 0.5 {
        discard;
    }
    let alpha = in.color.a * (1.0 - smooth01(0.7, 1.0, abs(in.uv.x)));
    let color = in.color.rgb * flat_light(in.world) + in.glow;
    let fog = fog_amount(in.world);
    return vec4<f32>(mix(color, frame.fog_color.rgb, fog) * alpha, alpha);
}

// Light off a hair: one white highlight, one in the hair's own colour, and the glow of light from behind.
fn hair_light(color: vec3<f32>, t: vec3<f32>, n: vec3<f32>, v: vec3<f32>, l: vec3<f32>) -> vec3<f32> {
    let h = normalize(l + v);
    let across = sqrt(max(1.0 - dot(t, l) * dot(t, l), 0.0));
    let facing = clamp(dot(n, l) * 0.6 + 0.4, 0.0, 1.0);
    let th = dot(t, h);
    let first = pow(sqrt(max(1.0 - (th + 0.06) * (th + 0.06), 0.0)), 120.0);
    let second = pow(sqrt(max(1.0 - (th - 0.10) * (th - 0.10), 0.0)), 24.0);
    let behind = pow(max(dot(-v, l), 0.0), 6.0);
    return facing * (color * across * 0.75 + vec3<f32>(0.10) * first + color * 0.55 * second)
        + color * across * behind * 0.8;
}

// Hair, fur and yarn: solid curves lit as round.
// Strands leave the motion target at "the camera's only", with their depth.
struct CurveLit {
    @location(0) color: vec4<f32>,
    @location(1) motion: vec4<f32>,
}

@fragment
fn fs_curve(in: RibbonOut) -> CurveLit {
    if in.kind < 0.5 {
        discard;
    }
    let v = normalize(frame.camera.xyz - in.world);
    let t = normalize(in.tangent);
    let across = clamp(in.uv.x, -1.0, 1.0);
    let front = normalize(cross(in.side, t));
    let n = normalize(in.side * across + front * sign(dot(front, v)) * sqrt(max(1.0 - across * across, 0.05)));
    let hair = in.kind > 1.5;
    let pigment = in.color.rgb;
    // There are no shadows among the strands, so roots are darkened instead.
    var shade = 1.0;
    if hair {
        shade = mix(0.35, 1.0, smooth01(0.0, 0.8, in.uv.y));
    }
    let sun = frame.sun_color.rgb;
    var color = pigment * sky_irradiance(n);
    if hair {
        color += sun * hair_light(pigment, t, n, v, frame.sun_dir.xyz);
    } else {
        color += sun * in.color.rgb * max(dot(n, frame.sun_dir.xyz), 0.0);
    }
    for (var i = 0u; i < light_total(); i++) {
        let beam = light_beam(i, in.world);
        if hair {
            color += beam.power * hair_light(pigment, t, n, v, beam.dir);
        } else {
            color += beam.power * in.color.rgb * max(dot(n, beam.dir) * 0.85 + 0.15, 0.0);
        }
    }
    return CurveLit(vec4<f32>(apply_fog(color * shade, in.world), 1.0), vec4<f32>(0.0, 0.0, sqrt(max(in.clip.z, 0.0)), 0.0));
}
