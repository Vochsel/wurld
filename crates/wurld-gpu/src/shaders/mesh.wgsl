struct Material {
    base_color: vec4<f32>,       // rgb, alpha
    params: vec4<f32>,           // roughness, metallic, transmission, ior
    emission: vec4<f32>,         // rgb, subsurface
    subsurface_color: vec4<f32>, // rgb, 1 if double sided
    pattern_i: vec4<u32>,
    pattern_a: vec4<f32>,
    pattern_b: vec4<f32>,        // bump in metres, layer roughness, 1 for world space
    pattern_color: vec4<f32>,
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
}

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) object: vec3<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) color: vec3<f32>,
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    let p = vec4<f32>(in.position, 1.0);
    let world = vec3<f32>(dot(in.m0, p), dot(in.m1, p), dot(in.m2, p));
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
    return out;
}

@fragment
fn fs_main(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    var n = normalize(in.normal);
    if !front {
        n = -n;
    }
    var base = material.base_color.rgb;
    var roughness = material.params.x;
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
    roughness = clamp(roughness, 0.03, 1.0);
    let metallic = material.params.y;
    let transmission = material.params.z;
    let v = normalize(frame.camera.xyz - in.world);
    let nv = max(dot(n, v), 0.0);
    let albedo = base * (1.0 - metallic) * (1.0 - transmission);
    let f0 = mix(vec3<f32>(0.04), base, metallic);
    let l = frame.sun_dir.xyz;
    let sun = frame.sun_color.rgb;
    var color = vec3<f32>(0.0);

    let nl = dot(n, l);
    var lit = 0.0;
    let subsurface = material.emission.w;
    if (nl > 0.0 || subsurface > 0.0) && dot(sun, sun) > 0.0 {
        lit = sun_shadow(in.world, n * sign(nl + 1e-5), in.clip.xy);
    }
    color += sun * lit * (albedo * max(nl, 0.0) + PI * ggx_specular(n, v, l, roughness, f0));
    // Light coming through a thin surface, such as a leaf seen against the sun.
    color += sun * lit * subsurface * material.subsurface_color.rgb * base * max(-nl, 0.0);

    let ambient = sky_irradiance(n);
    color += albedo * ambient;
    color += subsurface * material.subsurface_color.rgb * base * sky_irradiance(-n) * 0.5;
    let r = reflect(-v, n);
    let glossy = mix(sky_radiance(r), sky_irradiance(r), roughness);
    color += glossy * env_brdf(f0, roughness, nv) * (1.0 + transmission * 2.0);

    if frame.light_count.x > 0u {
        color += local_lights(in.world, n, v, albedo, roughness, f0);
    }
    color += material.emission.rgb;
    return vec4<f32>(apply_fog(color, in.world), 1.0);
}
