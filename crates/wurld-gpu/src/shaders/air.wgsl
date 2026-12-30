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

// Even the coastal preset has isolated updrafts. As they merge into a
// continuous deck the original baked volume takes over completely.
fn cumulus_amount() -> f32 {
    return 1.0 - smoothstep(0.29, 0.55, frame.clouds.x);
}

// The daylight response belongs to the physical sky. In particular, the
// moon in the gradient night preset has a positive elevation too.
fn cloud_daylight() -> f32 {
    return frame.haze.w * smoothstep(0.02, 0.23, frame.sun_dir.y);
}

// The 98 m cells of the coverage grid have nearly vertical sides where
// a wet column meets clear air. Let the rising air turn across the wind
// with height, narrowing taller heads and opening gaps between lobes.
// Translate the light lookup along with the eye sample. One broad sample
// serves both rays, including the five short shadow probes.
fn cloud_source(p: vec3<f32>, amount: f32) -> vec3<f32> {
    if amount <= 0.0 { return p; }
    let thickness = frame.clouds.z - frame.clouds.y;
    let h = (p.y - frame.clouds.y) / thickness;
    let q = p - cloud_shift() + frame.cloud_more.yzw;
    let motion = puff(q.zxy / vec3<f32>(1900.0, 1640.0, 1390.0)) - 0.45;
    let rise = smoothstep(0.01, 0.26, h);
    let twist = motion * amount;
    let shear = frame.clouds_wind.xy * (amount * h * 19.0);
    let curl = (vec2<f32>(420.0, -570.0) + h * vec2<f32>(-1020.0, 310.0)) * twist;
    let roll = mix(vec3<f32>(0.31, 0.061, 0.34), vec3<f32>(0.43, 0.096, 0.47), cloud_daylight());
    let lift = thickness * (roll.x * amount * h - twist * (roll.y + roll.z * rise));
    return p + vec3<f32>(curl.x - shear.x, lift, curl.y - shear.y);
}

fn cloud_density(p: vec3<f32>, detail_weight: f32) -> f32 {
    let coarse = cloud_coarse(p);
    if coarse <= 0.0 {
        return 0.0;
    }
    let h = (p.y - frame.clouds.y) / (frame.clouds.z - frame.clouds.y);
    let broken = cumulus_amount();
    // In dry air a turret thins before it can reach the top of the baked
    // grid. Otherwise even a small detached wisp can end in a flat cap.
    let crown = 1.0 - broken * smoothstep(0.42, 0.89, h);
    // Even the driest pocket must have finished its base ramp before
    // using the opaque interior. By day that can be 0.26 + 0.20 + 0.073.
    let day = cloud_daylight();
    if coarse >= 0.999 && h >= 0.20 + (0.26 + 0.08 * day) * broken {
        return crown;
    }
    let q = p - cloud_shift() + frame.cloud_more.yzw;
    let billow = puff(q / DETAIL_PERIOD);
    // Turn the finer lattice away from the large cells. A little curl
    // from the coarse signal breaks parallel rows of scallops on the rim.
    let tilted = vec3<f32>(0.8 * q.x - 0.6 * q.z, q.y, 0.6 * q.x + 0.8 * q.z);
    let warp = vec3<f32>(0.08, -0.16, 0.19) + vec3<f32>(0.13, -0.12, 0.13) * broken;
    let fine = puff(tilted / (DETAIL_PERIOD * 0.27) + vec3<f32>(0.37) + (billow - 0.45) * warp);
    // Small turbulent filaments mix dry air into the rim. Only evaluate
    // these on the eye ray, where the projected cell still spans pixels.
    // The sun probes integrate the smoother mean over a much longer step.
    let base_air = day * broken * (1.0 - smoothstep(0.12, 0.43, h));
    let exposed = 1.0 - smoothstep(0.61 - 0.06 * day, 0.99, coarse) * (1.0 - 0.68 * base_air);
    var curl = 0.0;
    if detail_weight * exposed > 0.0 {
        let small = puff(q.yzx / (DETAIL_PERIOD * 0.107)
            + vec3<f32>(fine, billow, fine - billow) * 0.31);
        curl = detail_weight * exposed * (small - 0.45);
    }
    // Invert the broad cells underneath so scallops at the top break up
    // into wisps at the base. The baked puff noise has a mean near 0.45.
    let fringe = broken * (1.0 - smoothstep(0.08, 0.38, h));
    let detail = mix(0.55 * billow + 0.45 * fine, 0.49 * (0.9 - billow) + 0.51 * fine, fringe);
    // Exposed edges evaporate first. Bound the erosion so the dense core
    // still reaches full density where the fast path above takes over.
    let erosion = broken * smoothstep(0.11, 0.57, h) * clamp(0.70 - 1.02 * detail, 0.0, 0.36);
    let body = coarse - (1.0 - coarse) * (0.92 + 0.16 * broken - 1.55 * detail) - erosion;
    let edge = smoothstep(0.0, 0.19, coarse) * exposed;
    // Sharpen the sunlit fringe only while its fine octave resolves.
    let wisps = edge * (broken * (fine - 0.45) * 1.04 + curl * (0.97 + 0.36 * day));
    // Avoid a sharp jump from a trace of vapour to an opaque sample in a
    // single march step. Broad interiors keep their original extinction.
    let raw = clamp((body + wisps) * (3.5 - 1.85 * broken), 0.0, 1.0);
    let density = raw * mix(1.0, (0.18 + 0.82 * raw) * smoothstep(0.0, 0.12, coarse), broken * exposed);
    let scale = mix(vec3<f32>(0.31, 0.17, 0.12), vec3<f32>(0.49, 0.24, 0.17), day);
    let moisture = clamp(dot(scale, vec3<f32>(0.45 - billow, fine - 0.45, curl)),
                         -0.16 - 0.04 * day, 0.12 - 0.005 * day);
    let lift = mix(0.14 * (detail - 0.5), moisture - 0.04 - 0.033 * day, broken);
    let base = smoothstep(0.0, 0.13 + 0.13 * broken, h + lift);
    return density * base * crown;
}

// Beyond the main grid, sample two distant banks in volume space.
// Projecting onto a horizontal sheet here stretches the puffs into
// long stripes. The vertical envelope keeps the condensation line soft.
fn horizon_puff(q: vec3<f32>, h: f32) -> f32 {
    let cell = puff(q / vec3<f32>(4900.0, 1800.0, 5170.0));
    let low = smoothstep(-0.042, 0.083, h + 0.16 * (cell - 0.45));
    let cap = 1.0 - smoothstep(0.045, 0.54, h - 0.36 * (cell - 0.45));
    return smoothstep(0.40, 0.70, cell) * low * cap;
}

fn horizon_clouds(origin: vec3<f32>, d: vec3<f32>, cloud: vec4<f32>) -> vec4<f32> {
    let depth = frame.clouds.y - origin.y;
    let thickness = frame.clouds.z - frame.clouds.y;
    let strength = cloud_daylight() * cumulus_amount() * smoothstep(0.0, 0.24, frame.clouds.x) * cloud.a
        * smoothstep(0.0, 0.22, depth / thickness);
    let height = (d.y * vec2<f32>(15700.0, 26300.0) - depth) / thickness;
    if strength <= 0.0 || height.y < -0.14 || height.x > 0.75 { return cloud; }
    let start = origin - cloud_shift() + frame.cloud_more.yzw;
    let near = horizon_puff(start + d * 15700.0, height.x);
    let far = horizon_puff(start + d * 26300.0, height.y);
    let banks = strength * vec2<f32>(0.555 * near, 0.383 * far);
    let amount = banks.x + banks.y;
    // Low banks have distinct cool bases. Keep the nearer layer more
    // legible and let the second dissolve into the horizon.
    let under = 1.0 - smoothstep(vec2<f32>(0.01), vec2<f32>(0.27), height);
    let shade = low_daylight() * dot(banks, under * vec2<f32>(0.48, 0.24));
    let rim = mist_light(30000.0) * 0.48 + frame.sun_color.rgb * vec3<f32>(1.19, 1.29, 1.36);
    return vec4<f32>(cloud.rgb + (amount - shade * vec3<f32>(1.0, 0.88, 0.67)) * rim, cloud.a - amount);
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
    let curved = q + vec2<f32>(0.0, 3400.0 * (bank - 0.45));
    let ice = puff(vec3<f32>(curved / vec2<f32>(24500.0, 4300.0), q.x / 54000.0) + bank * 0.24);
    let fine = puff(vec3<f32>(curved / vec2<f32>(9800.0, 1170.0), 0.23) + ice * 0.36);
    let fibres = mix(ice, 0.43 * ice + 0.57 * fine, 1.0 - smoothstep(27.0, 145.0, px));
    let veil = smoothstep(0.38, 0.79, bank) * smoothstep(0.32, 0.75, fibres);
    let amount = 0.062 * weight * veil * cloud.a * (1.0 - smoothstep(90.0, 360.0, px));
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
        depth += cloud_density(p + sun * (0.04 * NEAR_LIGHT), 0.0) * 0.08;
        depth += cloud_density(p + sun * (0.14 * NEAR_LIGHT), 0.0) * 0.12;
        depth += cloud_density(p + sun * (0.30 * NEAR_LIGHT), 0.0) * 0.20;
        depth += cloud_density(p + sun * (0.53 * NEAR_LIGHT), 0.0) * 0.26;
        depth += cloud_density(p + sun * (0.83 * NEAR_LIGHT), 0.0) * 0.34;
    } else {
        depth += cloud_density(p + sun * (0.1 * NEAR_LIGHT), 0.0) * 0.3;
        depth += cloud_density(p + sun * (0.55 * NEAR_LIGHT), 0.0) * 0.7;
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
    // Side-lit, broken cumulus returns light across a wider range of
    // angles than the thick deck. Both lobes stay normalised.
    let b = cumulus_amount();
    let forward = phase_orders(c, (0.8 - 0.095 * b) * spread);
    let back = phase_orders(c, (-0.3 + 0.06 * b) * spread);
    return mix(back, forward, 0.82 - 0.105 * b);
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
    let broken = cumulus_amount();
    let across = length(d.xz) * frame.cloud_field.z;
    let fade = cloud_fade_range(broken_cloud());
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
    // Thin fair-weather clouds have a lower liquid water path than the
    // overcast bake. Use the same attenuation looking into the sun.
    let sunlit_puffs = broken * cloud_daylight();
    let extinction = 1.0 - 0.39 * broken - 0.10 * sunlit_puffs;
    let sigma = frame.cloud_more.x * extinction;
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
        let p = cloud_source(o + d * t, broken);
        let detail_weight = broken * (1.0 - smoothstep(7.0, 26.0, 2.0 * t / frame.proj.y));
        let density = cloud_density(p, detail_weight);
        if density <= 0.0 {
            continue;
        }
        let next = through * exp(-density * sigma * step);
        // Fold the very last fraction into this sample. Even a few parts
        // per thousand of the bright solar disc show through a solid deck.
        let remains = select(next, 0.0, next < 0.005);
        // Accumulate optical transmission for eight orders. The phase and
        // energy of each order are constant over this ray, so apply them once.
        let depth = cloud_sun_depth(p, high) * extinction;
        let h = clamp((p.y - base) / (top - base), 0.0, 1.0);
        // The exposed base receives light bounced up from below. Thin
        // pockets admit more of the sky than the dense core does.
        let sky = (0.43 + 0.57 * h) * (0.52 + 0.48 * exp(-depth * 0.06)) * (1.2 - 0.2 * density);
        let share = (through - remains) * (1.0 - smoothstep(fade.x, fade.y, t * across));
        early += share * exp(-depth * shadow);
        late += share * exp(-depth * shadow_late);
        ambient += share * sky * (1.0 - 0.6 * h * h);
        above += share * sky * 0.6 * h * h;
        below += share * (1.0 - smoothstep(0.06, 0.48, h)) * (1.0 + sunlit_puffs * (0.38 - 0.85 * density));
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
    // Resolve self-shadowing with the measured first two path lengths.
    // A dense bank loses warm beam and ground bounce before the blue sky
    // fill. Leave forward-scattering rims exposed at the low sun.
    let morning = broken * low_daylight();
    let deep = 1.0 - smoothstep(0.10, 0.76, early.y / weight);
    let silver = smoothstep(0.74, 0.98, cos_sun) * smoothstep(0.08, 0.68, early.x / weight);
    let beam = 1.0 - morning * (0.30 + 0.25 * deep - 0.48 * silver);
    let fill = 1.0 - morning * (0.14 + 0.13 * deep);
    let light = frame.sun_color.rgb * (PI * sun * (1.0 + 0.42 * broken) * beam)
              + dome * (ambient * (1.0 + 0.35 * broken) * fill)
              + sky_radiance(vec3<f32>(0.0, 1.0, 0.0)) * above
              + ground * (0.65 * broken * below * (1.0 - 0.56 * morning));
    let range = far / weight;
    // The first scattering order estimates the direct beam reaching the
    // cloud. In its shadow the underside picks up more blue skylight.
    let close = 1.0 - smoothstep(4300.0, 10500.0, range);
    let shade = sunlit_puffs * (1.0 - smoothstep(0.0, 0.34, early.x / weight)) * clamp(below / weight, 0.0, 1.0);
    let bounce = light * (1.0 + shade * (0.48 + 0.52 * close) * vec3<f32>(-0.63, -0.52, -0.34));
    // Apply the same rising column as a clear ray. Keep the integrated
    // density and distance of this particular cloud, including in flight.
    let world = o + d * range;
    let misted = mix(bounce / weight, sky_mist(d, range), fog_amount(world));
    let far_air = mix(vec3<f32>(1.0), sky_horizon(d), smoothstep(4800.0, 12500.0, range));
    let colour = apply_haze(misted, world, 1.0) * far_air;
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
        let lit = min(coarse_shadow(p, true), hill_sun(p)) * cloud_shadow(p);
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
    // The dome already scatters the forward beam above the boundary
    // layer. Limit the excess lobe as the sight line leaves the valley.
    // Preserve local shafts, shadow deficits and the tight solar aureole.
    let rise = smoothstep(0.35, 1.65, reach * d.y * frame.fog.z);
    let broad = smoothstep(0.012, 0.13, d.y) * (1.0 - 0.45 * smoothstep(0.984, 0.99975, cos_sun));
    let direct = forwards * sunlit - total;
    let local = direct - max(direct, 0.0) * (0.77 * low_daylight() * rise * broad);
    return (frame.fog_sun.rgb * local + indirect) * frame.effects.y;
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
        out.cloud = cirrus(o, d, horizon_clouds(o, d, march_clouds(o, d, sample_at)));
    }
    var reach = 30000.0;
    if raw > 0.0 {
        reach = view_depth(raw) * metres;
    }
    out.shaft = vec4<f32>(sun_shafts(o, d, reach, in.clip.xy + vec2<f32>(17.0, 5.0)), sqrt(raw));
    return out;
}
