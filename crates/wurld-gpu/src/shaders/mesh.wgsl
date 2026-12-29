struct Material {
    base_color: vec4<f32>,       // rgb, alpha
    params: vec4<f32>,           // roughness, metallic, transmission, ior
    emission: vec4<f32>,         // rgb, subsurface
    subsurface_color: vec4<f32>, // rgb, 1 if double sided
    pattern_i: vec4<u32>,
    pattern_a: vec4<f32>,
    pattern_b: vec4<f32>,        // bump in metres, layer roughness, 1 for world space
    pattern_color: vec4<f32>,
    scatter: vec4<f32>,          // how far light travels inside in metres, 1 for a thin clear shell
    layers: vec4<f32>,           // coat, coat roughness, sheen, sheen roughness
}

@group(1) @binding(0) var<uniform> material: Material;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
    @location(6) tint: vec4<f32>,
    @location(7) anchor: vec4<f32>,
    @location(8) detail: vec2<f32>,
}

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) object: vec3<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) color: vec3<f32>,
    // Where the point is on screen without jitter (x, y, w), now and in the last frame.
    @location(4) now: vec3<f32>,
    @location(5) before: vec3<f32>,
    // How much rougher than its material: a card that stands for many leaves has no one glint.
    @location(6) rougher: f32,
}

struct Lit {
    @location(0) color: vec4<f32>,
    // How far the surface moved since the last frame, in screen widths and heights.
    @location(1) motion: vec4<f32>,
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    let origin = vec3<f32>(in.m0.w, in.m1.w, in.m2.w);
    let p = vec4<f32>(in.position * detail_scale(in.detail, origin, frame.camera.xyz, frame.wind_time.w), 1.0);
    let rest = vec3<f32>(dot(in.m0, p), dot(in.m1, p), dot(in.m2, p));
    let world = rest + wind_offset(rest, in.anchor, frame.wind, frame.wind_time.x, frame.camera.w);
    let was = rest + wind_offset(rest, in.anchor, frame.wind, frame.wind_time.x, frame.wind_time.y);
    let r0 = in.m0.xyz;
    let r1 = in.m1.xyz;
    let r2 = in.m2.xyz;
    var out: VertexOut;
    out.clip = frame.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    out.object = in.position;
    // The cofactor matrix keeps normals perpendicular under any scale.
    out.normal = vec3<f32>(dot(cross(r1, r2), in.normal), dot(cross(r2, r0), in.normal), dot(cross(r0, r1), in.normal));
    out.color = in.color * in.tint.rgb;
    out.rougher = clamp(1.0 - length(in.normal), 0.0, 1.0);
    out.now = (frame.plain_view_proj * vec4<f32>(world, 1.0)).xyw;
    out.before = (frame.prev_view_proj * vec4<f32>(was, 1.0)).xyw;
    // A tree far enough away is drawn as its impostor instead.
    if in.anchor.w < 0.0 && distance(frame.camera.xyz, in.anchor.xyz) > -in.anchor.w * frame.wind_time.z {
        out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    }
    return out;
}

// How far round a corner light creeps under the surface, per colour. Skin is soft in red.
fn softness() -> vec3<f32> {
    return min(material.scatter.xyz * 75.0, vec3<f32>(0.5));
}

fn soft_diffuse(nl: f32, wrap: vec3<f32>) -> vec3<f32> {
    let one = 1.0 + wrap;
    return max((nl + wrap) / (one * one), vec3<f32>(0.0));
}

// The clear coat and the fuzz of cloth, times the cosine.
fn layer_specular(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, size: f32) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    let layers = material.layers;
    if layers.x > 0.0 {
        let rough = clamp(layers.y + size * 0.4, 0.03, 1.0);
        sum += layers.x * ggx_specular(n, v, l, rough, vec3<f32>(0.04));
    }
    let nl = dot(n, l);
    if layers.z > 0.0 && nl > 0.0 {
        let nv = max(dot(n, v), 1e-3);
        let nh = clamp(dot(n, normalize(v + l)), 0.0, 1.0);
        let inv = 1.0 / clamp(layers.w, 0.1, 1.0);
        let ndf = (2.0 + inv) * pow(max(1.0 - nh * nh, 0.0), inv * 0.5) / (2.0 * PI);
        sum += vec3<f32>(layers.z * ndf * nl / (4.0 * (nl + nv - nl * nv)));
    }
    return sum;
}

// How far the point moved on screen since the last frame, and the root of its depth for
// where the depth buffer cannot be read (WebGL2).
fn motion_of(in: VertexOut) -> vec4<f32> {
    let d = in.now.xy / in.now.z - in.before.xy / in.before.z;
    return vec4<f32>(d * vec2<f32>(0.5, -0.5), sqrt(max(in.clip.z, 0.0)), 1.0);
}

// A thin clear shell, such as a cornea, shows only what it reflects.
fn shell(in: VertexOut, n: vec3<f32>, v: vec3<f32>, roughness: f32) -> vec4<f32> {
    let e = (material.params.w - 1.0) / (material.params.w + 1.0);
    let f0 = vec3<f32>(e * e);
    var color = vec3<f32>(0.0);
    for (var i = 0u; i < light_total(); i++) {
        let beam = light_beam(i, in.world);
        color += beam.power * PI * ggx_specular(n, v, beam.dir, clamp(roughness + beam.size * 0.9, 0.03, 1.0), f0);
    }
    let sun = max(ggx_specular(n, v, frame.sun_dir.xyz, 0.06, f0), vec3<f32>(0.0));
    color += frame.sun_color.rgb * sun * PI;
    let bright = max(color.r, max(color.g, color.b));
    // Opaque passes can't add light, so the rest of the shell is left out and the eye shows through.
    if smooth01(0.04, 0.3, bright) <= dither(in.clip.xy) {
        discard;
    }
    return vec4<f32>(apply_fog(color, in.world), 1.0);
}

@fragment
fn fs_main(in: VertexOut, @builtin(front_facing) front: bool) -> Lit {
    return Lit(shade(in, front), motion_of(in));
}

fn shade(in: VertexOut, front: bool) -> vec4<f32> {
    var n = normalize(in.normal);
    if !front {
        n = -n;
    }
    var base = material.base_color.rgb;
    var roughness = mix(material.params.x, 1.0, in.rougher);
    if material.pattern_i.x != 0u {
        var p = in.object;
        if material.pattern_b.z > 0.5 {
            p = in.world;
        }
        let t = pattern_eval(p, material.pattern_i, material.pattern_a);
        base = mix(base, material.pattern_color.rgb, t);
        roughness = mix(roughness, material.pattern_b.y, t);
        let bump = material.pattern_b.x;
        if bump != 0.0 {
            let height = bump * t;
            let px = dpdx(in.world);
            let py = dpdy(in.world);
            let r1 = cross(py, n);
            let r2 = cross(n, px);
            let det = dot(px, r1);
            let grad = sign(det) * (dpdx(height) * r1 + dpdy(height) * r2);
            n = normalize(abs(det) * n - grad);
        }
    }
    let alpha = material.base_color.a;
    if alpha < 1.0 && alpha <= dither(in.clip.xy) {
        discard;
    }
    base *= in.color;
    // Ground and stones at the water's edge are wet, and everything open to the rain:
    // darker and smoother, as in `wurld_render`.
    if material.emission.w <= 0.0 && material.params.z <= 0.0 {
        var wet = bank_wetness(in.world);
        if frame.effects.w > 0.0 {
            // Rain lies on what faces up, and gathers in the hollows as puddles.
            let pool = 0.5 + 0.25 * (sin(in.world.x * 0.9 + 1.3 * sin(in.world.z * 0.7)) + sin(in.world.z * 1.3 + 1.7 * sin(in.world.x * 0.5)));
            wet = max(wet, frame.effects.w * smooth01(0.2, 0.8, n.y) * mix(0.55, 1.0, smooth01(0.35, 0.75, pool)));
        }
        base *= 1.0 - 0.5 * wet;
        roughness *= 1.0 - 0.45 * wet;
        if frame.effects.w > 0.0 {
            roughness = mix(roughness, 0.06, smooth01(0.8, 1.0, wet) * frame.effects.w);
        }
    }
    roughness = clamp(roughness, 0.03, 1.0);
    let metallic = material.params.y;
    let transmission = material.params.z;
    let v = normalize(frame.camera.xyz - in.world);
    let nv = max(dot(n, v), 0.0);
    // What a thin surface lets through it does not reflect, as in the path tracer.
    let albedo = base * (1.0 - metallic) * (1.0 - transmission) * (1.0 - material.emission.w);
    let step = (material.params.w - 1.0) / (material.params.w + 1.0);
    let f0 = mix(vec3<f32>(step * step), base, metallic);
    // A surface that bends no light, such as an eyeball under its cornea, has no gloss at all.
    let gloss = min(max(f0.r, max(f0.g, f0.b)) * 50.0, 1.0);
    if material.scatter.w > 0.5 {
        return shell(in, n, v, roughness);
    }
    let l = frame.sun_dir.xyz;
    let sun = frame.sun_color.rgb;
    var color = vec3<f32>(0.0);

    let nl = dot(n, l);
    var lit = 0.0;
    let subsurface = material.emission.w;
    if (nl > 0.0 || subsurface > 0.0) && dot(sun, sun) > 0.0 {
        lit = sun_shadow(in.world, n * sign(nl + 1e-5), in.clip.xy) * cloud_shadow(in.world);
    }
    color += sun * lit * (albedo * soft_diffuse(nl, softness()) + gloss * PI * ggx_specular(n, v, l, roughness, f0));
    // Light coming through a thin surface, such as a leaf seen against the sun.
    color += sun * lit * subsurface * material.subsurface_color.rgb * base * max(-nl, 0.0);

    let ambient = sky_irradiance(n);
    color += albedo * ambient;
    color += subsurface * material.subsurface_color.rgb * base * sky_irradiance(-n) * 0.5;
    let r = reflect(-v, n);
    let glossy = mix(sky_radiance(r), sky_irradiance(r), roughness);
    color += gloss * glossy * env_brdf(f0, roughness, nv) * (1.0 + transmission * 2.0);

    let wrap = softness();
    for (var i = 0u; i < light_total(); i++) {
        let beam = light_beam(i, in.world);
        // A wide light gives a wide highlight.
        let wide = clamp(roughness + beam.size * 0.4, 0.0, 1.0);
        color += beam.power * (albedo * soft_diffuse(dot(n, beam.dir), wrap) + gloss * PI * ggx_specular(n, v, beam.dir, wide, f0));
        color += beam.power * PI * layer_specular(n, v, beam.dir, beam.size);
    }
    color += sun * lit * PI * layer_specular(n, v, l, 0.0);
    let coat = material.layers.x;
    if coat > 0.0 {
        color += coat * mix(sky_radiance(r), sky_irradiance(r), material.layers.y) * env_brdf(vec3<f32>(0.04), material.layers.y, nv);
    }
    color += material.layers.z * pow(1.0 - nv, 3.0) * ambient;
    color += material.emission.rgb;
    return vec4<f32>(apply_fog(color, in.world), 1.0);
}
