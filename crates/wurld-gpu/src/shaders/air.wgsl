// The air at half size: the cloud layer marched as `wurld_render` marches it, through the
// same baked field, and sunlight in mist, lit or shadowed along the way (sun shafts).
// The steps start somewhere different every frame; the temporal pass averages them.

@group(1) @binding(0) var scene_depth: texture_depth_2d;
@group(2) @binding(0) var cloud_shape: texture_3d<f32>;
@group(2) @binding(1) var cloud_light: texture_3d<f32>;
@group(2) @binding(2) var cloud_puffs: texture_3d<f32>;

struct Air {
    @location(0) cloud: vec4<f32>, // light of the clouds; in alpha, how much of the sky behind shows
    @location(1) shaft: vec4<f32>, // correction for sunlit mist, and sqrt of reversed depth
}

const DETAIL_PERIOD: f32 = 1150.0;
const NEAR_LIGHT: f32 = 420.0;
const LIGHT_RANGE: f32 = 24.0;

// Clouds drift with the wind; the field was baked at one moment and is read where the air was then.
fn cloud_shift() -> vec3<f32> {
    return vec3<f32>(frame.clouds_wind.x, 0.0, frame.clouds_wind.y) * frame.clouds_wind.w;
}

fn cloud_coord(p: vec3<f32>) -> vec3<f32> {
    let q = p - cloud_shift();
    return vec3<f32>((q.xz - frame.cloud_field.xy) * frame.cloud_field.z, (p.y - frame.clouds.y) / (frame.clouds.z - frame.clouds.y));
}

fn cloud_coarse(p: vec3<f32>) -> f32 {
    if p.y <= frame.clouds.y || p.y >= frame.clouds.z {
        return 0.0;
    }
    let c = cloud_coord(p);
    if c.x <= 0.0 || c.y <= 0.0 || c.x >= 1.0 || c.y >= 1.0 {
        return 0.0;
    }
    return textureSampleLevel(cloud_shape, screen_sampler, c, 0.0).r;
}

fn puff(p: vec3<f32>) -> f32 {
    return textureSampleLevel(cloud_puffs, tile_sampler, p, 0.0).r;
}

// A closed stratus deck keeps the shape from the bake. Small fair-weather
// clouds mix with drier air along the sides and below the condensation level.
fn broken_cloud() -> f32 {
    return 1.0 - smoothstep(0.12, 0.58, frame.clouds.x);
}

fn cloud_density(p: vec3<f32>) -> f32 {
    let coarse = cloud_coarse(p);
    if coarse <= 0.0 {
        return 0.0;
    }
    let h = (p.y - frame.clouds.y) / (frame.clouds.z - frame.clouds.y);
    let broken = broken_cloud();
    // In dry air a turret thins before it can reach the top of the baked
    // grid. Otherwise even a small detached wisp can end in a flat cap.
    let crown = 1.0 - broken * smoothstep(0.42, 0.89, h);
    if coarse >= 0.999 && h >= 0.20 + 0.26 * broken {
        return crown;
    }
    // The same two samples serve for billows, evaporation and the ragged
    // base. Shear just the fine structure downwind with height. The larger
    // volume stays registered with the path tracer's baked ground shadows.
    let q = p - cloud_shift() + frame.cloud_more.yzw;
    let drift = frame.clouds_wind.xy * (broken * (h - 0.2) * 16.0);
    let billow = puff(q / DETAIL_PERIOD);
    // Turn the finer lattice away from the large cells. A little curl
    // from the coarse signal breaks parallel rows of scallops on the rim.
    let r = q - vec3<f32>(drift.x, 0.0, drift.y);
    let tilted = vec3<f32>(0.8 * r.x - 0.6 * r.z, r.y, 0.6 * r.x + 0.8 * r.z);
    let fine = puff(tilted / (DETAIL_PERIOD * 0.27) + vec3<f32>(0.37)
        + (billow - 0.45) * vec3<f32>(0.08, -0.16, 0.19));
    // Invert the broad cells underneath so scallops at the top break up
    // into wisps at the base. The baked puff noise has a mean near 0.45.
    let fringe = broken * (1.0 - smoothstep(0.08, 0.38, h));
    let detail = mix(0.55 * billow + 0.45 * fine, 0.49 * (0.9 - billow) + 0.51 * fine, fringe);
    // Exposed edges evaporate first. Bound the erosion so the dense core
    // still reaches full density where the fast path above takes over.
    let erosion = broken * smoothstep(0.14, 0.66, h) * clamp(0.68 - 0.94 * detail, 0.0, 0.36);
    let body = coarse - (1.0 - coarse) * (0.92 + 0.16 * broken - 1.55 * detail) - erosion;
    let edge = 4.0 * coarse * (1.0 - coarse);
    let density = clamp((body + edge * broken * (fine - 0.45) * 0.57) * (3.5 - 1.85 * broken), 0.0, 1.0);
    let moisture = clamp(0.46 * (0.45 - billow) + 0.26 * (fine - 0.45), -0.16, 0.12);
    let lift = mix(0.14 * (detail - 0.5), moisture - 0.04, broken);
    let base = smoothstep(0.0, 0.13 + 0.13 * broken, h + lift);
    return density * base * crown;
}

// Thin ice cloud above the cumulus. Stretch the same continuous 3D field
// along the upper wind. The two independent crosswind scales leave long
// streaks with soft edges, fading as the pixel footprint outgrows them.
fn cirrus(origin: vec3<f32>, d: vec3<f32>, cloud: vec4<f32>) -> vec4<f32> {
    let broken = broken_cloud();
    let altitude = 8300.0 - origin.y;
    let weight = broken * frame.haze.w * smoothstep(0.0, 0.10, frame.clouds.x)
        * smoothstep(0.02, 0.26, frame.sun_dir.y) * smoothstep(0.035, 0.18, d.y);
    if weight <= 0.0 || altitude < 0.0 || cloud.a < 0.02 { return cloud; }
    let reach = altitude / d.y;
    let px = reach / (d.y * frame.proj.y);
    let axis = frame.wind.xy;
    let p = origin.xz + d.xz * reach - axis * (frame.camera.w * (16.0 + frame.wind.z));
    let q = vec2<f32>(dot(p, axis), dot(p, vec2<f32>(-axis.y, axis.x)));
    let bank = puff(vec3<f32>(q / vec2<f32>(84000.0, 46000.0), 0.83));
    let ice = puff(vec3<f32>(q / vec2<f32>(31000.0, 5200.0), q.x / 54000.0) + bank * 0.24);
    let fine = puff(vec3<f32>(q / vec2<f32>(17800.0, 1700.0), 0.23) + bank * 0.47);
    let fibres = mix(ice, 0.43 * ice + 0.57 * fine, 1.0 - smoothstep(27.0, 145.0, px));
    let veil = smoothstep(0.38, 0.79, bank) * smoothstep(0.32, 0.75, fibres);
    let amount = 0.17 * weight * veil * cloud.a * (1.0 - smoothstep(90.0, 360.0, px));
    let toward = max(dot(frame.sun_dir.xyz, d), 0.0);
    let light = frame.sh[0].rgb + frame.sun_color.rgb * (0.47 + 0.39 * toward * toward);
    return vec4<f32>(cloud.rgb + amount * light, cloud.a - amount);
}

// Optical depth from a point in the layer towards the sun.
fn cloud_sun_depth(p: vec3<f32>, fine: bool) -> f32 {
    let sun = frame.sun_dir.xyz;
    if sun.y <= 0.01 {
        return 50.0;
    }
    var depth = 0.0;
    if fine {
        depth += cloud_density(p + sun * (0.04 * NEAR_LIGHT)) * 0.08;
        depth += cloud_density(p + sun * (0.14 * NEAR_LIGHT)) * 0.12;
        depth += cloud_density(p + sun * (0.30 * NEAR_LIGHT)) * 0.20;
        depth += cloud_density(p + sun * (0.53 * NEAR_LIGHT)) * 0.26;
        depth += cloud_density(p + sun * (0.83 * NEAR_LIGHT)) * 0.34;
    } else {
        depth += cloud_density(p + sun * (0.1 * NEAR_LIGHT)) * 0.3;
        depth += cloud_density(p + sun * (0.55 * NEAR_LIGHT)) * 0.7;
    }
    depth *= NEAR_LIGHT * frame.cloud_more.x;
    let beyond = p + sun * NEAR_LIGHT;
    if beyond.y < frame.clouds.z {
        let v = textureSampleLevel(cloud_light, screen_sampler, clamp(cloud_coord(beyond), vec3<f32>(0.0), vec3<f32>(1.0)), 0.0).r;
        depth += v * v * LIGHT_RANGE;
    }
    return depth;
}

fn phase_hg(c: f32, g: f32) -> f32 {
    let d = 1.0 + g * g - 2.0 * g * c;
    return (1.0 - g * g) / (12.566371 * d * sqrt(d));
}

fn four_orders(ratio: f32) -> vec4<f32> {
    return vec4<f32>(1.0, ratio, ratio * ratio, ratio * ratio * ratio);
}

fn phase_orders(c: f32, g: vec4<f32>) -> vec4<f32> {
    let d = 1.0 + g * g - 2.0 * g * c;
    return (1.0 - g * g) / (12.566371 * d * sqrt(d));
}

// Forward scattering gives the silver lining. A smaller lobe sends some
// sunlight back towards the sun. Both broaden with each order of scattering.
fn cloud_phase(c: f32, spread: vec4<f32>) -> vec4<f32> {
    return 0.82 * phase_orders(c, 0.8 * spread) + 0.18 * phase_orders(c, -0.3 * spread);
}

// What the eye sees of the layer along a ray: its light, and how much shows through.
fn march_clouds(o: vec3<f32>, d: vec3<f32>, jitter: f32) -> vec4<f32> {
    let base = frame.clouds.y;
    let top = frame.clouds.z;
    if abs(d.y) < 1e-5 && (o.y <= base || o.y >= top) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let slope = select(d.y, 1e-5, abs(d.y) < 1e-5);
    let a = (base - o.y) / slope;
    let b = (top - o.y) / slope;
    let t0 = max(min(a, b), 0.0);
    var t1 = max(a, b);
    // The field thins before its edge. Blend each sample into the underlying
    // sky and skip the invisible part of long, grazing rays altogether.
    let broken = broken_cloud();
    let across = length(d.xz) * frame.cloud_field.z;
    let fade = cloud_fade_range(broken);
    t1 = min(t1, fade.y / max(across, 1e-10));
    if t0 >= t1 {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let high = frame.proj.z > 1.5;
    // Consecutive half-resolution rays cross the base increasingly far
    // apart at grazing angles. No need to resolve finer steps there.
    let footprint = t0 / max(abs(d.y) * frame.proj.y, 1.0);
    let stride = max(select(140.0, 70.0, high), min(footprint, select(230.0, 115.0, high)));
    let steps = i32(clamp(ceil((t1 - t0) / stride), 8.0, select(28.0, 64.0, high)));
    let step = (t1 - t0) / f32(steps);
    let sigma = frame.cloud_more.x;
    let shadow = four_orders(0.42);
    let shadow_late = shadow * (0.42 * shadow.w);
    var through = 1.0;
    var early = vec4<f32>(0.0);
    var late = vec4<f32>(0.0);
    var ambient = 0.0;
    var above = 0.0;
    var below = 0.0;
    var far = 0.0;
    var weight = 0.0;
    for (var i = 0; i < steps; i++) {
        let t = t0 + (f32(i) + jitter) * step;
        let p = o + d * t;
        let density = cloud_density(p);
        if density <= 0.0 {
            continue;
        }
        let next = through * exp(-density * sigma * step);
        // Fold the very last fraction into this sample. Even a few parts
        // per thousand of the bright solar disc show through a solid deck.
        let remains = select(next, 0.0, next < 0.005);
        // Accumulate optical transmission for eight orders. The phase and
        // energy of each order are constant over this ray, so apply them once.
        let depth = cloud_sun_depth(p, high);
        let h = clamp((p.y - base) / (top - base), 0.0, 1.0);
        // The exposed base receives light bounced up from below. Thin
        // pockets admit more of the sky than the dense core does.
        let sky = (0.43 + 0.57 * h) * (0.52 + 0.48 * exp(-depth * 0.06)) * (1.2 - 0.2 * density);
        let share = (through - remains) * (1.0 - smoothstep(fade.x, fade.y, t * across));
        early += share * exp(-depth * shadow);
        late += share * exp(-depth * shadow_late);
        ambient += share * sky * (1.0 - 0.6 * h * h);
        above += share * sky * 0.6 * h * h;
        below += share * (1.0 - smoothstep(0.06, 0.48, h));
        far += share * t;
        weight += share;
        through = remains;
        if through == 0.0 {
            break;
        }
    }
    if weight < 1e-5 {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let cos_sun = dot(d, frame.sun_dir.xyz);
    let energy = four_orders(0.64);
    let spread = four_orders(0.5);
    let sun = dot(early, energy * cloud_phase(cos_sun, spread))
            + dot(late, energy * (0.64 * energy.w) * cloud_phase(cos_sun, spread * 0.0625));
    // The mean over the upper hemisphere from the first two SH bands.
    let dome = max(frame.sh[0].rgb + 0.75 * frame.sh[1].rgb, vec3<f32>(0.0));
    // The ground-facing hemisphere of the sky table includes sunlit terrain.
    // Only the exposed undersides of broken cloud see much of that bounce.
    let ground = sky_irradiance(vec3<f32>(0.0, -1.0, 0.0));
    let light = frame.sun_color.rgb * (PI * sun * (1.0 + 0.24 * broken)) + dome * ambient
              + sky_radiance(vec3<f32>(0.0, 1.0, 0.0)) * above + ground * (0.55 * broken * below);
    let range = far / weight;
    let colour = apply_fog(light / weight, o + d * range);
    // The clear-air haze in apply_fog is blue. Under a closed layer,
    // multiple scattering makes the light reaching that air much greyer.
    let deck = smoothstep(0.6, 0.95, frame.clouds.x) * (1.0 - smoothstep(base, top, o.y));
    let grey = vec3<f32>(dot(colour, vec3<f32>(0.2126, 0.7152, 0.0722)));
    return vec4<f32>(mix(colour, grey, 0.72 * deck) * weight, 1.0 - weight);
}

// Sunlight in the mist between the eye and what it sees. The fog every surface already
// has assumes a quarter of the sun's light reaches all of it and scatters evenly; this
// adds what that leaves out: more towards the sun, none in the shadow of trees and cloud.
fn sun_shafts(o: vec3<f32>, d: vec3<f32>, reach: f32, frag: vec2<f32>) -> vec3<f32> {
    if frame.fog.x <= 0.0 || frame.effects.y <= 0.0 || frame.sun_color.w < 0.5 {
        return vec3<f32>(0.0);
    }
    let count = i32(frame.shadow.y);
    let limit = min(reach, frame.cascade_far[count - 1] * 0.85);
    let steps = i32(select(12.0, 28.0, frame.proj.z > 1.5));
    let jitter = dither(frag);
    let cos_sun = clamp(dot(d, frame.sun_dir.xyz), -1.0, 1.0);
    // The reference fog light is isotropic (1 / 4 pi). Distribute the
    // same energy into a forward droplet lobe, a broader one for light
    // scattered twice and a little isotropic fill. The width of the
    // first lobe follows the valley mist of the original renderer.
    let forwards = 0.10 + (4.0 * PI) * (0.73 * phase_hg(cos_sun, 0.686)
                                      + 0.17 * phase_hg(cos_sun, 0.2));
    let eye_density = fog_at_eye();
    var sunlit = 0.0;
    var before = 0.0;
    for (var i = 0; i < steps; i++) {
        // Steps crowd towards the eye, where the shadows of single trees can be told apart.
        let f0 = f32(i) / f32(steps);
        let f1 = f32(i + 1) / f32(steps);
        let t1 = limit * f1 * f1;
        let t = limit * mix(f0 * f0, f1 * f1, jitter);
        let p = o + d * t;
        let fogged = fog_along(eye_density, t1, d.y * t1);
        let lit = sun_shadow_one(p) * cloud_shadow(p);
        sunlit += (fogged - before) * lit;
        before = fogged;
        if before > 0.999 { break; }
    }
    // Beyond the shadow maps the average cloud cover still dims the sun.
    var total = before;
    if reach > limit {
        total = fog_along(eye_density, reach, d.y * reach);
        sunlit += (total - before) * (1.0 - frame.clouds.x * frame.cloud_field.w);
    }
    // Haze also scatters the cool diffuse light of the upper atmosphere.
    // Its colour is easiest to see looking away from the sun and in the
    // strips of air sheltered by the canopy.
    let ambient = max(frame.fog_color.rgb - frame.fog_sun.rgb, vec3<f32>(0.0));
    let blue = 1.0 - smoothstep(0.62, 0.97, cos_sun);
    let indirect = ambient * vec3<f32>(0.14, 0.36, 0.63) * (low_daylight() * total * blue);
    return (frame.fog_sun.rgb * (forwards * sunlit - total) + indirect) * frame.effects.y;
}

@fragment
fn fs_air(in: ScreenOut) -> Air {
    let size = vec2<i32>(textureDimensions(scene_depth));
    // Reconstruct the ray through the full-resolution sample whose depth
    // we read. Its centre is half a pixel above and left of the tile centre.
    let at = min(vec2<i32>(in.clip.xy) * 2, size - 1);
    let raw = textureLoad(scene_depth, at, 0);
    let o = frame.camera.xyz;
    let uv = (vec2<f32>(at) + 0.5) * frame.viewport.zw;
    let ndc = uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    let ray = (frame.inv_view_proj * vec4<f32>(ndc, 0.0, 1.0)).xyz;
    let metres = length(ray);
    let d = ray / metres;
    var out: Air;
    out.cloud = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    if raw <= 0.0 && frame.cloud_field.w > 0.5 {
        // Give each ray a fixed, independent start and distribute its
        // successive samples evenly within a step. A translated dither
        // pattern leaves diagonal bands on distant cumulus.
        let phase = unit_f32(mix32((u32(at.x) * 0x85ebca6bu) ^ (u32(at.y) * 0xc2b2ae35u)));
        let sample_at = fract(phase + frame.jitter.z * 0.61803399);
        out.cloud = cirrus(o, d, march_clouds(o, d, sample_at));
    }
    var reach = 30000.0;
    if raw > 0.0 {
        reach = view_depth(raw) * metres;
    }
    out.shaft = vec4<f32>(sun_shafts(o, d, reach, in.clip.xy + vec2<f32>(17.0, 5.0)), sqrt(raw));
    return out;
}
