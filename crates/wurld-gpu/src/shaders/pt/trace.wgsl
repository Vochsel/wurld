// The path tracer: a port of `wurld_render::integrator`. One function follows
// a camera ray through surfaces, water and media, gathering light from the
// sun, the sky and local lights.
//
// It differs from the CPU code in one way that does not change a picture:
// shadow rays are not traced where light is sampled but queued, and traced
// together at the top of the next turn of the loop. A GPU compiler inlines
// every call, so this keeps one copy of the traversal for all of them.

// Fog that catches less than this fraction of a ray's light is thin, and fog that catches
// twice as much is thick.
const FOG_THIN: f32 = 0.3;
// Fog and mist scatter mostly forwards.
const FOG_G: f32 = 0.55;
// A shadow ray is always traced when what it could add to the pixel is at least this
// (on the scale where a white card in the sun is 1); below, in proportion.
const SHADOW_WORTH: f32 = 0.02;
// Banks above water: how high they are wet, and the colour and roughness wetness takes.
const WET_REACH: f32 = 0.28;
const WET_DARKENING: f32 = 0.5;
const WET_SMOOTHING: f32 = 0.45;
// Roughness (GGX alpha) of the sun's glitter on water.
const WATER_GLINT: f32 = 0.035;
const WATER_IOR: f32 = 1.333;
// Most fibres one path scatters from.
const MAX_STRANDS: u32 = 24u;
const SIGHT_CLEAR: u32 = 0u;
const SIGHT_SHADOW: u32 = 1u;

// The scattering point light is being gathered at: a surface with its BSDF, a fibre, or a
// point in a medium.
const VERTEX_SURFACE: u32 = 0u;
const VERTEX_FIBRE: u32 = 1u;
const VERTEX_MEDIUM: u32 = 2u;
var<private> vx_kind: u32;
var<private> vx_t: vec3<f32>;
var<private> vx_b: vec3<f32>;
var<private> vx_n: vec3<f32>;
var<private> vx_wo: vec3<f32>;
var<private> vx_geometric: vec3<f32>;
var<private> vx_bsdf: Bsdf;
var<private> vx_fibre: Fibre;
var<private> vx_direction: vec3<f32>;
var<private> vx_albedo: vec3<f32>;
var<private> vx_g: f32;

// Light the camera sees directly (never clamped), and the rest.
var<private> acc_seen: vec3<f32>;
var<private> acc_gathered: vec3<f32>;

// Shadow rays waiting to be traced.
const PENDING: u32 = 10u;
var<private> sh_count: u32;
var<private> sh_o: array<vec3<f32>, PENDING>;
var<private> sh_d: array<vec4<f32>, PENDING>;
var<private> sh_value: array<vec3<f32>, PENDING>;
// seed, water, sight, 1 if the light counts as seen directly
var<private> sh_meta: array<vec4<u32>, PENDING>;

// What a path saw first, for the auxiliary images.
struct First {
    albedo: vec3<f32>,
    normal: vec3<f32>,
    depth: f32,
    position: vec3<f32>,
    velocity: vec3<f32>,
    object: i32,
    material: i32,
}
var<private> first: First;

fn add_light(value: vec3<f32>, straight: bool) {
    if straight {
        acc_seen += value;
    } else {
        acc_gathered += value;
    }
}

fn default_bsdf() -> Bsdf {
    var b: Bsdf;
    b.base = vec3<f32>(1.0);
    b.alpha = 1.0;
    b.metallic = 0.0;
    b.transmission = 0.0;
    b.eta = 1.0;
    b.subsurface = 0.0;
    b.subsurface_color = vec3<f32>(1.0);
    b.f0 = 0.0;
    b.coat = 0.0;
    b.coat_alpha = 0.01;
    b.sheen = 0.0;
    b.sheen_roughness = 0.5;
    b.deep = false;
    return b;
}

fn vertex_medium(direction: vec3<f32>, albedo: vec3<f32>, g: f32) {
    vx_kind = VERTEX_MEDIUM;
    vx_direction = direction;
    vx_albedo = albedo;
    vx_g = g;
}

// Scattering towards `wi` (times the cosine on surfaces) and the density of sampling it.
fn vertex_eval(wi: vec3<f32>) -> Eval {
    if vx_kind == VERTEX_SURFACE {
        return bsdf_eval(vx_bsdf, vx_wo, vec3<f32>(dot(wi, vx_t), dot(wi, vx_b), dot(wi, vx_n)));
    }
    if vx_kind == VERTEX_FIBRE {
        return fibre_eval(vx_fibre, wi);
    }
    let p = phase_hg(dot(vx_direction, wi), vx_g);
    return Eval(vx_albedo * p, p);
}

// Where a ray towards `wi` should start. A fibre's point is already inside it, so light
// can leave on any side.
fn vertex_origin(p: vec3<f32>, wi: vec3<f32>) -> vec3<f32> {
    if vx_kind == VERTEX_SURFACE {
        return offset_point(p, select(-vx_geometric, vx_geometric, dot(wi, vx_geometric) >= 0.0));
    }
    return p;
}

// Extinction per channel under water: the water's colour passes best.
fn water_extinction(body: u32) -> vec3<f32> {
    let color = F(body + 1u).xyz;
    let through = clamp(color / max(max3(color), 1e-4), vec3<f32>(0.05), vec3<f32>(1.0));
    return vec3<f32>(F(body).y) * (vec3<f32>(1.6) - through);
}

// The fraction of light that travels `distance` from `p` along `wi`.
fn transmittance(p: vec3<f32>, wi: vec3<f32>, far: f32, time: f32, seed: u32, water: u32, sight: u32) -> vec3<f32> {
    var tr = vec3<f32>(1.0);
    var start = p;
    var left = far;
    // The scene, then the surface of the water the point is under.
    for (var turn = 0u; turn < 2u; turn++) {
        if turn == 1u && water == NONE {
            break;
        }
        var root = G.v[S_COUNTS].x;
        var body = 0u;
        if turn == 1u {
            body = BASE3.y + WATER_QUADS * water;
            root = Q(body).x;
        }
        var hit = hit_none(far);
        let found = intersect(root, p, wi, time, seed, turn == 0u, &hit);
        if turn == 0u {
            if found {
                return vec3<f32>(0.0);
            }
        } else {
            // Straight through the surface: no caustics, but depth dims and tints the light.
            var wet = min(far, 1e4);
            if found {
                tr *= 0.96;
                wet = hit.t;
            }
            tr *= exp(-water_extinction(body) * wet);
            start = p + wi * wet;
            left -= wet;
        }
    }
    if fog_on() {
        tr *= exp(-fog_optical_depth(start, wi, min(left, 1e6)));
    }
    if clouds_on() && sight == SIGHT_SHADOW {
        if start.y < gf(S_CLOUD).x {
            tr *= cloud_sun_shadow(start);
        } else {
            tr *= cloud_transmittance(start, wi, left);
        }
    }
    let volumes = G.v[S_COUNTS].w;
    for (var v = 0u; v < volumes; v++) {
        if is_zero(tr) {
            break;
        }
        tr *= volume_transmittance(BASE3.z + VOLUME_QUADS * v, start, wi, left);
    }
    return tr;
}

fn shadow_push(o: vec3<f32>, d: vec3<f32>, far: f32, value: vec3<f32>, seed: u32, water: u32, sight: u32, straight: bool) {
    if sh_count >= PENDING {
        return;
    }
    sh_o[sh_count] = o;
    sh_d[sh_count] = vec4<f32>(d, far);
    sh_value[sh_count] = value;
    sh_meta[sh_count] = vec4<u32>(seed, water, sight, u32(straight));
    sh_count++;
}

// Traces the queued shadow rays and adds what gets through.
fn shadow_flush(time: f32) {
    for (var i = 0u; i < sh_count; i++) {
        let info = sh_meta[i];
        let tr = transmittance(sh_o[i], sh_d[i].xyz, sh_d[i].w, time, info.x, info.y, info.z);
        add_light(sh_value[i] * tr, info.w != 0u);
    }
    sh_count = 0u;
}

// How much a light matters at `p`, for choosing among lights.
fn light_importance(index: u32, p: vec3<f32>) -> f32 {
    let l = BASE3.x + LIGHT_QUADS * index;
    let position = F(l).xyz;
    var extent = 0.01;
    if Q(l).w == 2u {
        extent = F(l + 2u).w;
    }
    let away = position - p;
    return F(l + 1u).w / (dot(away, away) + extent);
}

fn light_choice_probability(p: vec3<f32>, index: u32) -> f32 {
    let n = G.v[S_COUNTS].z;
    if n > 64u {
        return 1.0 / f32(n);
    }
    var total = 0.0;
    for (var i = 0u; i < n; i++) {
        total += light_importance(i, p);
    }
    if total > 0.0 {
        return light_importance(index, p) / total;
    }
    return 0.0;
}

// Light arriving at the vertex straight from the sun, the sky and one local light: each is
// queued as a shadow ray carrying `factor` times what it would add. `through` is the path's
// throughput there, which decides how much a shadow ray is worth.
fn direct(p: vec3<f32>, water: u32, through: vec3<f32>, factor: vec3<f32>, straight: bool) {
    let weight = luminance(through);
    let seed = sampler_hash(0x51u);
    let u_sun = next2();
    let u_sky = next2();
    let lights = G.v[S_COUNTS].z;
    var u_light = vec2<f32>(0.0);
    var pick = 0.0;
    if lights > 0u {
        u_light = next2();
        pick = next1();
    }
    for (var source = 0u; source < 3u; source++) {
        var wi: vec3<f32>;
        // What arrives, already divided by the density of choosing the direction.
        var emitted: vec3<f32>;
        var pdf_light = 0.0;
        var certain = false;
        var reach = BIG;
        var chosen = 1.0;
        if source == 0u {
            // The sun comes through the cloud layer's baked shadow.
            if is_zero(sun_radiance()) {
                continue;
            }
            wi = sample_sun(u_sun);
            emitted = sun_radiance() * sun_solid_angle();
            pdf_light = 1.0 / sun_solid_angle();
        } else if source == 1u {
            // The sky's light already has the clouds in it.
            let sky = sky_sample(u_sky);
            if sky.w <= 0.0 {
                continue;
            }
            wi = sky.xyz;
            emitted = sky_light(wi) / sky.w;
            pdf_light = sky.w;
        } else {
            if lights == 0u {
                continue;
            }
            // Pick a light for `p`: its index and the probability of that choice.
            var index = NONE;
            if lights > 64u {
                index = min(u32(pick * f32(lights)), lights - 1u);
                chosen = 1.0 / f32(lights);
            } else {
                var total = 0.0;
                for (var i = 0u; i < lights; i++) {
                    total += light_importance(i, p);
                }
                if total <= 0.0 {
                    continue;
                }
                var goal = pick * total;
                for (var i = 0u; i < lights; i++) {
                    let w = light_importance(i, p);
                    if goal < w || i == lights - 1u {
                        if w > 0.0 {
                            index = i;
                            chosen = w / total;
                        }
                        break;
                    }
                    goal -= w;
                }
            }
            if index == NONE {
                continue;
            }
            let l = BASE3.x + LIGHT_QUADS * index;
            let l0 = F(l);
            let kind = Q(l).w;
            let emission = F(l + 1u).xyz;
            let l2 = F(l + 2u);
            var q: vec3<f32>;
            if kind == 2u {
                let l3 = F(l + 3u);
                let normal = F(l + 4u).xyz;
                q = l0.xyz + l2.xyz * (2.0 * u_light.x - 1.0) + l3.xyz * (2.0 * u_light.y - 1.0);
                let away = q - p;
                let d2 = max(dot(away, away), 1e-8);
                let cos_light = -dot(away / sqrt(d2), normal);
                if cos_light <= 1e-5 {
                    continue;
                }
                let pdf = d2 / (cos_light * l2.w);
                emitted = emission / pdf;
                pdf_light = pdf * chosen;
            } else {
                let z = 1.0 - 2.0 * u_light.x;
                let r = sqrt(max(1.0 - z * z, 0.0));
                q = l0.xyz + vec3<f32>(r * cos(TAU * u_light.y), z, r * sin(TAU * u_light.y)) * l2.w;
                let away = q - p;
                emitted = emission / max(dot(away, away), 1e-6);
                if kind == 1u {
                    let cone = F(l + 3u);
                    let c = dot(normalize_or(p - l0.xyz, l2.xyz), l2.xyz);
                    let t = clamp((c - cone.x) / max(cone.y - cone.x, 1e-5), 0.0, 1.0);
                    emitted *= t * t * (3.0 - 2.0 * t);
                }
                certain = true;
            }
            if is_zero(emitted) {
                continue;
            }
            let away = q - p;
            let far = length(away);
            wi = away / far;
            reach = max(far - 2e-4 * (1.0 + far), 0.0);
        }
        let e = vertex_eval(wi);
        if is_zero(e.f) {
            continue;
        }
        var mis = 1.0;
        if !certain {
            mis = power_heuristic(pdf_light, e.pdf);
        }
        var value = e.f * emitted * mis;
        var sight = SIGHT_CLEAR;
        if source == 2u {
            value /= chosen;
        } else {
            // A shadow ray that could add only a little is traced only sometimes, and counts for
            // more when it is: deep in a canopy most would be spent on light too dim to see.
            let keep = clamp(luminance(value) * weight / SHADOW_WORTH, 0.05, 1.0);
            if keep < 1.0 {
                if rng_f32() >= keep {
                    continue;
                }
                value /= keep;
            }
            if source == 0u {
                sight = SIGHT_SHADOW;
            }
        }
        shadow_push(vertex_origin(p, wi), wi, reach, value * factor, seed ^ source, water, sight, straight);
    }
}

// Ends weak paths at random, keeping the average.
fn roulette(throughput: ptr<function, vec3<f32>>, depth: u32) -> bool {
    let most = max3(*throughput);
    if depth < 3u {
        return most > 0.0;
    }
    let keep = clamp(most, 0.0, 0.97);
    if keep <= 0.0 || next1() >= keep {
        return false;
    }
    *throughput /= keep;
    return true;
}

// How wet a point is, 0 to 1: 1 under water, fading out over WET_REACH metres above a
// water surface that lies below it.
fn wetness(p: vec3<f32>, water: u32) -> f32 {
    if water != NONE {
        return 1.0;
    }
    var wet = 0.0;
    for (var r = 0u; r < G.v[S_COUNTS].y; r++) {
        var below = hit_none(WET_REACH);
        if intersect(Q(BASE3.y + WATER_QUADS * r).x, p, vec3<f32>(0.0, -1.0, 0.0), 0.0, 0u, false, &below) {
            let dry = below.t / WET_REACH;
            wet = max(wet, 1.0 - dry * dry);
        }
    }
    return wet;
}

// Clear-air haze over a stretch of path: dims what is behind and returns the horizon's glow.
fn aerial(o: vec3<f32>, d: vec3<f32>, t: f32, water: u32, throughput: ptr<function, vec3<f32>>) -> vec3<f32> {
    let haze = gf(S_HAZE).xyz;
    if water != NONE || is_zero(haze) || t < 20.0 {
        return vec3<f32>(0.0);
    }
    // Air thins with height; take it at the middle of the stretch.
    let height = max(o.y + d.y * t * 0.5, 0.0);
    let tr = exp(-haze * (min(t, 2e5) * exp(-height / 6000.0)));
    let level = normalize(vec3<f32>(d.x, max(d.y, 0.0) * 0.15 + 0.015, d.z));
    let added = *throughput * (vec3<f32>(1.0) - tr) * sky_radiance(level);
    *throughput *= tr;
    return added;
}

// Radiance arriving along a camera ray. What it saw first is left in `first`.
fn trace(o0: vec3<f32>, d0: vec3<f32>, time: f32, water0: u32) -> vec3<f32> {
    var o = o0;
    var d = d0;
    var water = water0;
    first = First(vec3<f32>(1.0), vec3<f32>(0.0), BIG, vec3<f32>(0.0), vec3<f32>(0.0), -1, -1);
    var first_open = true;
    // After water is seen first, its albedo image shows what the water mirrors or covers,
    // so the denoiser keeps reflections and the bed apart instead of smearing them.
    var mirror_open = false;
    acc_seen = vec3<f32>(0.0);
    acc_gathered = vec3<f32>(0.0);
    sh_count = 0u;
    var throughput = vec3<f32>(1.0);
    // For weighting light found by chance against light sampling at the last vertex.
    var last_pdf = 0.0;
    var last_certain = true;
    var last_position = o;
    // Light sampling at the last smooth vertex already looked through glass and water.
    var counted = false;
    var skip_sun = false;
    // Clouds are traced as a medium only where they can be seen sharply: straight from the
    // camera, in mirrors and through glass.
    var sees_clouds = true;
    var bounces = 0u;
    var volume_bounces = 0u;
    // Light crosses many hairs before it is lost, so fibres are counted apart.
    var strands = 0u;
    var shells = 0u;
    // Whether the path has scattered off something matt; skin beyond that is shaded as opaque.
    var diffused = false;
    rng_state = sampler_hash(0x77u);
    let seed = sampler_hash(0x33u);
    let counts = G.v[S_COUNTS];
    let root = counts.x;
    let limits = G.v[S_LIMITS];
    let max_bounces = limits.x;
    let max_volume_bounces = limits.y;
    let has_media = fog_on() || clouds_on() || counts.w > 0u || counts.y > 0u;
    var done = false;

    for (var turn = 0u; turn < 2048u; turn++) {
        shadow_flush(time);
        if done {
            break;
        }
        let straight = bounces == 0u && volume_bounces == 0u && strands == 0u;
        // The scene, then each water surface in front of what was found.
        var hit = hit_none(BIG);
        var water_index = NONE;
        var hit_root = root;
        for (var r = 0u; r <= counts.y; r++) {
            var candidate = hit_none(hit.t);
            var candidate_root = root;
            var cut = seed + bounces + strands;
            if r > 0u {
                candidate_root = Q(BASE3.y + WATER_QUADS * (r - 1u)).x;
                cut = seed;
            }
            if intersect(candidate_root, o, d, time, cut, false, &candidate) {
                hit = candidate;
                hit_root = candidate_root;
                if r > 0u {
                    water_index = r - 1u;
                }
            }
        }
        let found_hit = hit.object != NONE;
        var t_end = hit.t;
        // The nearest area light the ray strikes on its lit side.
        var light_index = NONE;
        for (var i = 0u; i < counts.z; i++) {
            let l = BASE3.x + LIGHT_QUADS * i;
            if Q(l).w != 2u {
                continue;
            }
            let position = F(l).xyz;
            let eu = F(l + 2u).xyz;
            let ev = F(l + 3u).xyz;
            let normal = F(l + 4u).xyz;
            let facing = dot(d, normal);
            if facing >= -1e-6 {
                continue;
            }
            let t = dot(position - o, normal) / facing;
            if t <= 1e-4 || t >= t_end {
                continue;
            }
            let q = o + d * t - position;
            if abs(dot(q, eu)) <= dot(eu, eu) && abs(dot(q, ev)) <= dot(ev, ev) {
                t_end = t;
                light_index = i;
            }
        }
        var s: Surface;
        var pattern = Pattern(vec3<f32>(0.0), 0.0, 0.0);
        if found_hit {
            s = surface(hit_root, hit, o, d, time);
            if water_index == NONE {
                pattern = material_sample(s.material, s.object_position, s.position);
            }
        }
        let m = BASE2.w + MATERIAL_QUADS * s.material;

        // Media between here and there.
        if has_media {
            // A collision: where, the medium's albedo, what it emits, its phase function's g,
            // and whether direct light at the point is still to be gathered.
            var event = false;
            var event_t = 0.0;
            var event_albedo = vec3<f32>(0.0);
            var event_emission = vec3<f32>(0.0);
            var event_g = 0.0;
            var event_lit = false;
            var reach = t_end;
            if water != NONE {
                let body = BASE3.y + WATER_QUADS * water;
                let sigma = F(body).y;
                let t = -log(max(1.0 - next1(), 1e-12)) / sigma;
                if t < reach {
                    reach = t;
                    // Collisions are drawn at the mean rate; the weight puts the colour back.
                    event = true;
                    event_t = t;
                    event_albedo = F(body + 1u).xyz * exp(-(water_extinction(body) - sigma) * t);
                    event_g = 0.6;
                    event_lit = true;
                } else {
                    throughput *= exp(-(water_extinction(body) - sigma) * min(t_end, 1e4));
                }
            }
            for (var v = 0u; v < counts.w; v++) {
                let volume = BASE3.z + VOLUME_QUADS * v;
                let c = volume_collide(volume, o, d, reach);
                if c.x >= 0.0 {
                    reach = c.x;
                    event = true;
                    event_t = c.x;
                    event_albedo = F(volume + 5u).xyz;
                    event_emission = F(volume + 6u).xyz * c.y;
                    event_g = 0.3;
                    event_lit = true;
                }
            }
            if water == NONE && fog_on() {
                let u_within = next1();
                let u_event = next1();
                // Thin fog rarely stops a ray, and when it does the sunlight it scatters is
                // bright: left to chance, that is a white speck in one pixel in fifty. So the
                // light fog scatters once towards the eye is gathered on every stretch of
                // every path, at one point chosen along it and weighted by the fraction the
                // fog catches.
                var thin = true;
                let within = fog_sample_within(o, d, reach, u_within);
                if within.x >= 0.0 {
                    let caught = within.y;
                    // Between thin and thick the two ways are mixed by chance, so that no
                    // line shows in the sky where one takes over from the other.
                    let thick = clamp((caught - FOG_THIN) / FOG_THIN, 0.0, 1.0);
                    if thick > 0.0 {
                        thin = rng_f32() >= thick;
                    }
                    let p = o + d * within.x;
                    vertex_medium(d, gf(S_FOG_ALBEDO).xyz, FOG_G);
                    // Light scattered more than once is, in thin fog, taken as a brightening
                    // of the first scattering by what a second ray would catch.
                    var again = vec3<f32>(1.0);
                    if thin {
                        again = fog_scatters_again(p);
                    }
                    let weight = throughput * caught;
                    direct(p, water, weight, weight * again, straight);
                    if thin {
                        // No collision will be drawn on this stretch, so what the fog takes
                        // from the light behind it is taken here.
                        throughput *= 1.0 - caught;
                    }
                }
                // In thick fog chance decides whether the path carries on from inside it.
                if !thin {
                    let t = fog_sample(o, d, reach, u_event);
                    if t >= 0.0 {
                        reach = t;
                        event = true;
                        event_t = t;
                        event_albedo = gf(S_FOG_ALBEDO).xyz;
                        event_emission = vec3<f32>(0.0);
                        event_g = FOG_G;
                        event_lit = false;
                    }
                }
            }
            // The cloud layer, where it shows sharply, is looked through on the way: it adds
            // its light and dims what is behind it, and the path carries on.
            if sees_clouds && water == NONE && clouds_on() {
                let cloud = cloud_march(o, d, reach, rng_f32(), dot(d, sun_direction()));
                if cloud.through < 1.0 {
                    var light = sun_radiance() * (sun_solid_angle() * cloud.sun) + gf(S_SKY_MEAN).xyz * cloud.ambient + gf(S_SKY_OVERHEAD).xyz * cloud.above;
                    // The air between here and the cloud hazes it like anything else far away.
                    var clear = vec3<f32>(1.0);
                    let haze = aerial(o, d, cloud.distance, water, &clear);
                    light = light * clear + haze * (1.0 - cloud.through);
                    add_light(throughput * light, straight);
                    throughput *= cloud.through;
                    if cloud.through <= 0.0 {
                        done = true;
                        continue;
                    }
                }
            }
            if event {
                if first_open {
                    // The auxiliary images describe the surface behind the haze, not the haze.
                    first_open = false;
                    if water_index != NONE {
                        first.normal = s.normal;
                        first.depth = hit.t;
                        first.position = s.position;
                        first.object = -2 - i32(water_index);
                        first.material = -2;
                    } else if found_hit {
                        let base = clamp(pattern.base_color * s.color, vec3<f32>(0.0), vec3<f32>(1.0));
                        first.albedo = mix(base, vec3<f32>(1.0), clamp(F(m + 3u).w, 0.0, 1.0));
                        first.normal = select(s.normal, -s.normal, dot(s.normal, d) > 0.0);
                        first.depth = hit.t;
                        first.position = s.position;
                        first.velocity = s.velocity;
                        first.object = s.id;
                        first.material = i32(s.material);
                    }
                }
                add_light(aerial(o, d, event_t, water, &throughput), straight);
                let p = o + d * event_t;
                add_light(throughput * event_emission, straight);
                if volume_bounces >= max_volume_bounces {
                    done = true;
                    continue;
                }
                volume_bounces++;
                if event_lit {
                    vertex_medium(d, event_albedo, event_g);
                    direct(p, water, throughput, throughput, false);
                }
                throughput *= event_albedo;
                sees_clouds = false;
                let scattered = sample_hg(d, event_g, next2());
                last_pdf = phase_hg(dot(d, scattered), event_g);
                last_certain = false;
                d = scattered;
                o = p;
                last_position = p;
                counted = true;
                skip_sun = false;
                if !roulette(&throughput, bounces + volume_bounces) {
                    done = true;
                }
                continue;
            }
        }

        let found_surface = found_hit || light_index != NONE;
        if found_surface {
            add_light(aerial(o, d, t_end, water, &throughput), straight);
        }

        // A light in the way.
        if light_index != NONE {
            let l = BASE3.x + LIGHT_QUADS * light_index;
            var weight = 0.0;
            if last_certain {
                weight = select(1.0, 0.0, counted);
            } else {
                let to_light = o + d * t_end - last_position;
                let pdf_light = dot(to_light, to_light) / (max(-dot(d, F(l + 4u).xyz), 1e-6) * F(l + 2u).w) * light_choice_probability(last_position, light_index);
                weight = power_heuristic(last_pdf, pdf_light);
            }
            add_light(throughput * F(l + 1u).xyz * weight, straight);
            if first_open {
                first.depth = t_end;
                first.albedo = vec3<f32>(1.0);
            }
            done = true;
            continue;
        }

        // Nothing: the sky.
        if !found_surface {
            // Where the cloud layer was traced along this ray, the sky behind it is clear;
            // otherwise the clouds are part of the sky's light.
            var radiance: vec3<f32>;
            if sees_clouds {
                radiance = sky_radiance(d);
            } else {
                radiance = sky_light(d);
            }
            var weight_sky = select(1.0, 0.0, counted);
            var weight_sun = weight_sky;
            if !last_certain {
                weight_sky = power_heuristic(last_pdf, sky_pdf(d));
                weight_sun = power_heuristic(last_pdf, 1.0 / sun_solid_angle());
            }
            radiance *= weight_sky;
            if in_sun(d) && !skip_sun {
                radiance += sun_radiance() * weight_sun;
            }
            add_light(throughput * radiance, straight);
            done = true;
            continue;
        }

        let wo = -d;
        // Water.
        if water_index != NONE {
            let body = BASE3.y + WATER_QUADS * water_index;
            let waves = F(body);
            var normal = s.normal;
            if abs(s.geometric_normal.y) > 0.5 {
                // About what a pixel of a 1000-pixel-wide frame covers of the surface.
                let footprint = hit.t * 0.001 / max(abs(dot(d, s.geometric_normal)), 0.05);
                let n = wave_normal(s.position.x, s.position.z, time, waves.z, waves.w, F(body + 2u).xy, footprint);
                normal = select(-n, n, s.geometric_normal.y > 0.0);
            }
            let entering = dot(d, s.geometric_normal) < 0.0;
            var geometric = s.geometric_normal;
            if !entering {
                normal = -normal;
                geometric = -geometric;
            }
            if dot(normal, wo) < 0.02 {
                normal = normalize(normal + wo * (0.02 - dot(normal, wo)));
            }
            if first_open {
                first_open = false;
                first.albedo = vec3<f32>(1.0);
                first.normal = normal;
                first.depth = hit.t;
                first.position = s.position;
                first.velocity = vec3<f32>(0.0);
                first.object = -2 - i32(water_index);
                first.material = -2;
                mirror_open = true;
            }
            if bounces >= max_bounces {
                done = true;
                continue;
            }
            bounces++;
            let eta = select(1.0 / WATER_IOR, WATER_IOR, entering);
            let cos_o = dot(normal, wo);
            let reflectance = fresnel_dielectric(cos_o, eta);
            let tb = basis(normal);
            // The sun's glitter, found by light sampling through a narrow glossy lobe.
            if entering && !is_zero(sun_radiance()) {
                var glint = default_bsdf();
                glint.alpha = WATER_GLINT;
                glint.metallic = 1.0;
                glint.eta = eta;
                let wi = sample_sun(next2());
                let wo_local = vec3<f32>(dot(wo, tb.t), dot(wo, tb.b), dot(wo, normal));
                let e = bsdf_eval(glint, wo_local, vec3<f32>(dot(wi, tb.t), dot(wi, tb.b), dot(wi, normal)));
                if !is_zero(e.f) && dot(wi, geometric) > 0.0 {
                    let half = normalize(wo + wi);
                    let fresnel = fresnel_dielectric(abs(dot(wo, half)), eta);
                    let value = throughput * e.f * fresnel * sun_radiance() * sun_solid_angle();
                    shadow_push(offset_point(s.position, geometric), wi, BIG, value, seed, NONE, SIGHT_SHADOW, false);
                }
            }
            // Seen from the air the mirrored sky is far brighter than the depths, so the
            // reflection is followed more often than its share and weighted down to match.
            var pick = reflectance;
            if entering {
                pick = clamp(4.0 * reflectance / (1.0 + 3.0 * reflectance), 0.0, 1.0);
            }
            if next1() < pick {
                throughput *= reflectance / max(pick, 1e-6);
                d = normalize(normal * (2.0 * cos_o) - wo);
                if dot(d, geometric) <= 0.0 {
                    d = normalize(d - geometric * (2.0 * dot(d, geometric)));
                }
                o = offset_point(s.position, geometric);
                skip_sun = entering;
                counted = false;
            } else {
                throughput *= (1.0 - reflectance) / max(1.0 - pick, 1e-6);
                let sin2_t = (1.0 - cos_o * cos_o) / (eta * eta);
                let cos_t = sqrt(max(1.0 - sin2_t, 0.0));
                d = normalize(normal * (cos_o / eta - cos_t) - wo / eta);
                if dot(d, geometric) >= 0.0 {
                    d = normalize(d - geometric * (2.0 * dot(d, geometric)));
                }
                o = offset_point(s.position, -geometric);
                water = select(NONE, water_index, entering);
                skip_sun = false;
            }
            last_certain = true;
            continue;
        }

        // A surface.
        let m0 = F(m);
        let m1 = F(m + 1u);
        let m2 = F(m + 2u);
        let m3 = F(m + 3u);
        let m4 = F(m + 4u);
        let m5 = F(m + 5u);
        let flags = Q(m + 5u).w;
        let entering = dot(wo, s.geometric_normal) >= 0.0;
        var geometric = s.geometric_normal;
        var normal = s.normal;
        if !entering {
            geometric = -geometric;
            normal = -normal;
        }
        if (flags & M_SHELL) != 0u {
            // The film of a bubble or a cornea: only its outer side reflects.
            let n = select(geometric, s.normal, dot(s.normal, wo) > 0.02);
            var reflectance = 0.0;
            if entering {
                reflectance = fresnel_dielectric(max(dot(n, wo), 0.0), max(m4.x, 1.0001));
            }
            shells++;
            if shells > 24u {
                done = true;
                continue;
            }
            // Seen straight on, half the paths try the reflection, which keeps catchlights clean.
            var chance = reflectance;
            if straight && reflectance > 0.0 {
                chance = 0.5;
            }
            if next1() >= chance {
                throughput *= (1.0 - reflectance) / (1.0 - chance);
                o = offset_point(s.position, -geometric);
                continue;
            }
            if first_open {
                first_open = false;
                first = First(vec3<f32>(1.0), n, hit.t, s.position, s.velocity, s.id, i32(s.material));
            }
            if bounces >= max_bounces {
                done = true;
                continue;
            }
            bounces++;
            throughput *= reflectance / chance;
            d = normalize(n * (2.0 * dot(n, wo)) - wo);
            o = offset_point(s.position, geometric);
            last_certain = true;
            last_position = s.position;
            counted = false;
            skip_sun = false;
            continue;
        }
        if (flags & M_FIBRE) != 0u && s.curve {
            if first_open {
                first_open = false;
                // The side of the strand that faces the viewer, not the point that was hit:
                // the roundness of single hairs is noise to a denoiser.
                first = First(
                    clamp(m0.xyz * s.color, vec3<f32>(0.0), vec3<f32>(1.0)),
                    normalize_or(wo - s.along * dot(wo, s.along), s.normal),
                    hit.t,
                    s.position,
                    s.velocity,
                    s.id,
                    i32(s.material),
                );
            }
            if strands >= MAX_STRANDS {
                done = true;
                continue;
            }
            strands++;
            vx_kind = VERTEX_FIBRE;
            vx_fibre = fibre_new(s.material, s.color, s.along, s.normal, wo);
            o = s.position - s.normal * (0.4 * s.radius);
            direct(o, water, throughput, throughput, false);
            let pick = next1();
            let u = next1();
            let wi = fibre_sample(vx_fibre, pick, u, next2());
            let e = fibre_eval(vx_fibre, wi);
            if e.pdf <= 1e-9 {
                done = true;
                continue;
            }
            throughput *= e.f / e.pdf;
            d = normalize(wi);
            last_pdf = e.pdf;
            last_certain = false;
            last_position = o;
            counted = true;
            sees_clouds = false;
            diffused = true;
            skip_sun = false;
            if !roulette(&throughput, bounces + volume_bounces + strands) {
                done = true;
            }
            continue;
        }
        if (flags & M_PATTERN) != 0u && F(m + 9u).x != 0.0 {
            // The shading normal tilted by the slope of the material's bump height.
            let stride = max(hit.t * bitcast<f32>(limits.w) * 0.5, 3e-5);
            let tb = basis(normal);
            var slopes = vec2<f32>(0.0);
            for (var axis = 0u; axis < 2u; axis++) {
                let along = select(tb.b, tb.t, axis == 0u) * stride;
                let moved = material_sample(s.material, s.object_position + s.to_object * along, s.position + along);
                slopes[axis] = (moved.height - pattern.height) / stride;
            }
            normal = normalize_or(normal - tb.t * slopes.x - tb.b * slopes.y, normal);
        }
        if dot(normal, wo) < 0.02 {
            normal = normalize(normal + wo * (0.02 - dot(normal, wo)));
        }
        // Ground and stones at the water's edge are wet: darker and smoother.
        var wet = 0.0;
        if m2.w <= 0.0 && m3.w <= 0.0 && !s.curve {
            wet = wetness(s.position, water);
        }
        let base = clamp(pattern.base_color * s.color, vec3<f32>(0.0), vec3<f32>(1.0)) * (1.0 - WET_DARKENING * wet);
        let transmission = clamp(m3.w, 0.0, 1.0);
        if mirror_open {
            mirror_open = false;
            first.albedo = base;
        }
        if first_open {
            first_open = false;
            first = First(mix(base, vec3<f32>(1.0), transmission), normal, hit.t, s.position, s.velocity, s.id, i32(s.material));
        }
        if !is_zero(m1.xyz) && (entering || (flags & M_DOUBLE_SIDED) != 0u) {
            add_light(throughput * m1.xyz, straight);
        }
        if bounces >= max_bounces {
            done = true;
            continue;
        }
        bounces++;
        let ior = max(m4.x, 1.0001);
        let roughness = clamp(pattern.roughness * (1.0 - WET_SMOOTHING * wet), 0.02, 1.0);
        let coat_roughness = clamp(m4.z, 0.02, 1.0);
        let scatter = max3(m3.xyz);
        var bsdf: Bsdf;
        bsdf.base = base;
        bsdf.alpha = max(roughness * roughness, 0.002);
        bsdf.metallic = clamp(m1.w, 0.0, 1.0);
        bsdf.transmission = transmission;
        bsdf.eta = select(1.0 / ior, ior, entering);
        bsdf.subsurface = clamp(m2.w, 0.0, 1.0);
        bsdf.subsurface_color = m2.xyz;
        bsdf.f0 = ((ior - 1.0) / (ior + 1.0)) * ((ior - 1.0) / (ior + 1.0));
        bsdf.coat = clamp(m4.y, 0.0, 1.0);
        bsdf.coat_alpha = max(coat_roughness * coat_roughness, 0.002);
        bsdf.sheen = max(m4.w, 0.0);
        bsdf.sheen_roughness = clamp(m5.x, 0.1, 1.0);
        bsdf.deep = !diffused && !s.curve && scatter > 0.0;
        let tb = basis(normal);
        let wo_local = vec3<f32>(dot(wo, tb.t), dot(wo, tb.b), dot(wo, normal));
        if (1.0 - bsdf.metallic) * bsdf.transmission < 1.0 {
            vx_kind = VERTEX_SURFACE;
            vx_t = tb.t;
            vx_b = tb.b;
            vx_n = normal;
            vx_wo = wo_local;
            vx_geometric = geometric;
            vx_bsdf = bsdf;
            direct(s.smooth_position, water, throughput, throughput, false);
        }
        let u_bsdf = next2();
        let picked = bsdf_sample(bsdf, wo_local, u_bsdf, next1());
        if !picked.ok {
            done = true;
            continue;
        }
        throughput *= picked.weight;
        if picked.entered {
            // Under the skin: a random walk through the real mesh until it comes out.
            let medium = skin_medium(base, m3.xyz);
            // Light that comes out where the skin rests on something, such as an eyelid on
            // the eye, goes straight back in.
            let touch = scatter * 0.5;
            var enter_position = s.position;
            var enter_geometric = s.geometric_normal;
            var enter_normal = s.normal;
            var out: Surface;
            var came_out = false;
            for (var attempt = 0u; attempt < 12u && !came_out; attempt++) {
                // Enter with a cosine distribution about the inward normal.
                let r = sqrt(rng_f32());
                let a = TAU * rng_f32();
                let nb = basis(enter_normal);
                var dir = normalize(nb.t * (r * cos(a)) + nb.b * (r * sin(a)) - enter_normal * sqrt(max(1.0 - r * r, 0.0)));
                var p = enter_position - enter_geometric * 2e-5;
                var weight = vec3<f32>(1.0);
                var leaves: Hit;
                var left = false;
                var origin = p;
                for (var stride = 0u; stride < 128u; stride++) {
                    // Choose the colour that sets the step length by what it still carries.
                    let share = weight * medium.albedo + vec3<f32>(1e-6);
                    let chance = share / (share.x + share.y + share.z);
                    let pick = rng_f32();
                    var c = 2u;
                    if pick < chance.x {
                        c = 0u;
                    } else if pick < chance.x + chance.y {
                        c = 1u;
                    }
                    let far = -log(max(1.0 - rng_f32(), 1e-7)) / medium.extinction[c];
                    var reached: Hit;
                    if inside(root, hit, s.material, p, dir, far, time, &reached) {
                        let through = exp(medium.extinction * -reached.t);
                        weight *= through / max(dot(chance, through), 1e-20);
                        leaves = reached;
                        origin = p;
                        left = true;
                        break;
                    }
                    let through = exp(medium.extinction * -far);
                    let density = medium.extinction * through;
                    weight *= medium.albedo * density / max(dot(chance, density), 1e-20);
                    p += dir * far;
                    let z = 2.0 * rng_f32() - 1.0;
                    let turn_by = TAU * rng_f32();
                    let ring = sqrt(max(1.0 - z * z, 0.0));
                    dir = vec3<f32>(ring * cos(turn_by), ring * sin(turn_by), z);
                    if stride > 6u {
                        let keep = min(max3(weight), 1.0);
                        if rng_f32() >= keep {
                            break;
                        }
                        weight /= keep;
                    }
                }
                if !left {
                    break;
                }
                throughput *= weight;
                let exit = surface(root, leaves, origin, dir, time);
                let n = exit.geometric_normal;
                let start = offset_point(exit.position, n);
                var next = hit_none(touch);
                let touching = intersect(root, start, n, time, 0u, false, &next) && next.kind != KIND_SEGMENT;
                if !touching {
                    out = exit;
                    came_out = true;
                } else {
                    enter_position = exit.position;
                    enter_geometric = n;
                    enter_normal = exit.normal;
                }
            }
            if !came_out {
                done = true;
                continue;
            }
            let ob = basis(out.normal);
            vx_kind = VERTEX_SURFACE;
            vx_t = ob.t;
            vx_b = ob.b;
            vx_n = out.normal;
            vx_wo = vec3<f32>(0.0, 0.0, 1.0);
            vx_geometric = out.geometric_normal;
            vx_bsdf = default_bsdf();
            direct(out.smooth_position, water, throughput, throughput, false);
            // A white matt surface on the way out: a cosine lobe, with weight 1.
            let wi = cosine_hemisphere(next2());
            if wi.z <= 0.0 {
                done = true;
                continue;
            }
            d = normalize(ob.t * wi.x + ob.b * wi.y + out.normal * wi.z);
            if dot(d, out.geometric_normal) <= 0.0 {
                done = true;
                continue;
            }
            o = offset_point(out.smooth_position, out.geometric_normal);
            last_position = out.position;
            last_pdf = wi.z / PI;
            last_certain = false;
            counted = true;
            sees_clouds = false;
            diffused = true;
            skip_sun = false;
            if !roulette(&throughput, bounces + volume_bounces) {
                done = true;
            }
            continue;
        }
        d = normalize(tb.t * picked.wi.x + tb.b * picked.wi.y + normal * picked.wi.z);
        let side = select(-geometric, geometric, dot(d, geometric) >= 0.0);
        // Reflections leave from the smooth surface too; rays going through start at the real one.
        o = offset_point(select(s.position, s.smooth_position, picked.wi.z > 0.0), side);
        last_position = s.position;
        if picked.delta {
            last_certain = true;
            // Light sampling sees straight through glass, so a path that only refracts adds nothing new.
            counted = counted && picked.refracted;
        } else {
            last_pdf = picked.pdf;
            last_certain = false;
            counted = true;
            sees_clouds = false;
            diffused = diffused || roughness > 0.3 || picked.wi.z < 0.0;
        }
        skip_sun = false;
        if !roulette(&throughput, bounces + volume_bounces) {
            done = true;
        }
    }
    let clamp_at = bitcast<f32>(limits.z);
    if clamp_at > 0.0 {
        let peak = max3(acc_gathered);
        if peak > clamp_at {
            acc_gathered *= clamp_at / peak;
        }
    }
    let total = acc_seen + acc_gathered;
    if finite(total.x) && finite(total.y) && finite(total.z) {
        return max(total, vec3<f32>(0.0));
    }
    return vec3<f32>(0.0);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    load_bases();
    let frame = G.v[S_FRAME];
    let tile = G.v[S_TILE];
    if id.x >= tile.z || id.y >= tile.w {
        return;
    }
    let x = tile.x + id.x;
    let y = tile.y + id.y;
    if x >= frame.x || y >= frame.y {
        return;
    }
    let size = vec2<f32>(f32(frame.x), f32(frame.y));
    let aspect = size.x / size.y;
    let pixel = y * frame.x + x;
    let times = gf(S_TIMES);
    let shutter = times.x;
    let count = G.v[S_TIMES].z;
    let moving = G.v[S_CAM2_TARGET].w != 0u;
    let camera_water = G.v[S_CAMERA].x;
    let open = lens_at(0.0, aspect);

    var beauty = vec3<f32>(0.0);
    var albedo = vec3<f32>(0.0);
    var normal = vec3<f32>(0.0);
    var sum = 0.0;
    var sum2 = 0.0;
    for (var k = 0u; k < count; k++) {
        let index = frame.z + k;
        sampler_start(frame.w, pixel, index + G.v[S_TIMES].w);
        var jitter = next2();
        let lens_sample = next2();
        let shutter_sample = next1();
        // The first sample goes through the pixel centre so the id images are stable.
        if index == 0u {
            jitter = vec2<f32>(0.5);
        }
        let sx = (f32(x) + jitter.x) / size.x * 2.0 - 1.0;
        let sy = 1.0 - (f32(y) + jitter.y) / size.y * 2.0;
        var lens = open;
        // With the shutter shut the second camera is only for the motion image.
        if moving && shutter > 0.0 && shutter_sample > 0.0 {
            lens = lens_at(shutter_sample, aspect);
        }
        let ray = lens_ray(lens, sx, sy, lens_sample);
        let radiance = trace(ray.o, ray.d, shutter * shutter_sample, camera_water);
        beauty += radiance;
        let l = luminance(radiance);
        sum += l;
        sum2 += l * l;
        albedo += first.albedo;
        normal += first.normal;
        if index == 0u {
            var motion = vec2<f32>(0.0);
            var depth = 0x7f800000u;
            if first.depth < BIG {
                depth = bitcast<u32>(first.depth);
                var then = open;
                if moving {
                    then = lens_at(1.0, aspect);
                }
                let a = lens_project(open, first.position, size);
                let b = lens_project(then, first.position + first.velocity * times.y, size);
                if a.z > 0.0 && b.z > 0.0 {
                    motion = b.xy - a.xy;
                }
            }
            accum[4u * pixel + 2u].w = depth;
            accum[4u * pixel + 3u] = vec4<u32>(bitcast<vec2<u32>>(motion), bitcast<u32>(first.object), bitcast<u32>(first.material));
        }
    }
    var a0 = vec4<f32>(0.0);
    var a1 = vec4<f32>(0.0);
    var a2 = vec3<f32>(0.0);
    if frame.z > 0u {
        a0 = bitcast<vec4<f32>>(accum[4u * pixel]);
        a1 = bitcast<vec4<f32>>(accum[4u * pixel + 1u]);
        a2 = bitcast<vec4<f32>>(accum[4u * pixel + 2u]).xyz;
    }
    accum[4u * pixel] = bitcast<vec4<u32>>(a0 + vec4<f32>(beauty, sum));
    accum[4u * pixel + 1u] = bitcast<vec4<u32>>(a1 + vec4<f32>(albedo, sum2));
    let n = bitcast<vec3<u32>>(a2 + normal);
    accum[4u * pixel + 2u] = vec4<u32>(n, accum[4u * pixel + 2u].w);
}
