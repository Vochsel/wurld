// The air at half size: the cloud layer marched as `wurld_render` marches it, through the
// same baked field, and sunlight in mist, lit or shadowed along the way (sun shafts).
// The steps start somewhere different every frame; the temporal pass averages them.

@group(1) @binding(0) var scene_depth: texture_depth_2d;
@group(2) @binding(0) var cloud_shape: texture_3d<f32>;
@group(2) @binding(1) var cloud_light: texture_3d<f32>;
@group(2) @binding(2) var cloud_puffs: texture_3d<f32>;

struct Air {
    @location(0) cloud: vec4<f32>, // light of the clouds; in alpha, how much of the sky behind shows
    @location(1) shaft: vec4<f32>, // light to add for sunlit mist (less than nothing in shadow)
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

fn cloud_density(p: vec3<f32>) -> f32 {
    let coarse = cloud_coarse(p);
    if coarse <= 0.0 {
        return 0.0;
    }
    if coarse >= 0.999 {
        return 1.0;
    }
    // Carve the soft edge of the broad shape into small round puffs.
    let q = p - cloud_shift() + frame.cloud_more.yzw;
    let detail = 0.65 * puff(q / DETAIL_PERIOD) + 0.35 * puff(q / (DETAIL_PERIOD * 0.31) + vec3<f32>(0.37));
    return clamp((coarse - (1.0 - coarse) * (0.92 - 1.55 * detail)) * 3.5, 0.0, 1.0);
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

// What the eye sees of the layer along a ray: its light, and how much shows through.
fn march_clouds(o: vec3<f32>, d: vec3<f32>, jitter: f32) -> vec4<f32> {
    let base = frame.clouds.y;
    let top = frame.clouds.z;
    if abs(d.y) < 1e-5 {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let a = (base - o.y) / d.y;
    let b = (top - o.y) / d.y;
    var t0 = max(min(a, b), 0.0);
    var t1 = max(a, b);
    // Stop where the grid ends.
    let flat = length(d.xz);
    let centre = frame.cloud_field.xy + 0.5 / frame.cloud_field.z + cloud_shift().xz;
    t1 = min(t1, (0.525 / frame.cloud_field.z + distance(o.xz, centre)) / max(flat, 1e-5));
    if t0 >= t1 {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let high = frame.proj.z > 1.5;
    let steps = i32(clamp(ceil((t1 - t0) / select(140.0, 70.0, high)), 8.0, select(28.0, 64.0, high)));
    let step = (t1 - t0) / f32(steps);
    let cos_sun = dot(d, frame.sun_dir.xyz);
    let sigma = frame.cloud_more.x;
    var through = 1.0;
    var sun = 0.0;
    var ambient = 0.0;
    var above = 0.0;
    var far = 0.0;
    var weight = 0.0;
    for (var i = 0; i < steps; i++) {
        let t = t0 + (f32(i) + jitter) * step;
        let p = o + d * t;
        let density = cloud_density(p);
        if density <= 0.0 {
            continue;
        }
        let stays = exp(-density * sigma * step);
        // A few "octaves" of single scattering stand for the hundreds of bounces in a cloud.
        let depth = cloud_sun_depth(p, high);
        var energy = 1.0;
        var shadow = 1.0;
        var spread = 1.0;
        var lit = 0.0;
        for (var k = 0; k < 8; k++) {
            let phase = 0.82 * phase_hg(cos_sun, 0.8 * spread) + 0.18 * phase_hg(cos_sun, -0.3 * spread);
            lit += energy * exp(-depth * shadow) * phase;
            energy *= 0.64;
            shadow *= 0.42;
            spread *= 0.5;
        }
        let h = clamp((p.y - base) / (top - base), 0.0, 1.0);
        let sky = (0.3 + 0.7 * h) * (0.45 + 0.55 * exp(-depth * 0.06));
        let share = through * (1.0 - stays);
        sun += share * lit;
        ambient += share * sky * (1.0 - 0.6 * h * h);
        above += share * sky * 0.6 * h * h;
        far += share * t;
        weight += share;
        through *= stays;
        if through < 0.005 {
            through = 0.0;
            break;
        }
    }
    if weight <= 0.0 {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    // The sun's light on a white card is its irradiance over PI.
    var light = frame.sun_color.rgb * (PI * sun) + frame.sh[0].rgb * ambient + sky_radiance(vec3<f32>(0.0, 1.0, 0.0)) * above;
    // The air between here and the cloud hazes it like anything else far away.
    let cover = 1.0 - through;
    light = apply_fog(light / cover, o + d * (far / weight)) * cover;
    return vec4<f32>(light, through);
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
    let cos_sun = dot(d, frame.sun_dir.xyz);
    // Mist throws light forwards: bright looking into the sun, plain away from it.
    let forwards = 0.55 + 7.0 * phase_hg(cos_sun, 0.72) + 1.2 * phase_hg(cos_sun, 0.2);
    var sum = 0.0;
    var before = 0.0;
    for (var i = 0; i < steps; i++) {
        // Steps crowd towards the eye, where the shadows of single trees can be told apart.
        let f0 = f32(i) / f32(steps);
        let f1 = f32(i + 1) / f32(steps);
        let t1 = limit * f1 * f1;
        let t = limit * mix(f0 * f0, f1 * f1, jitter);
        let p = o + d * t;
        let fogged = fog_amount(o + d * t1);
        let lit = sun_shadow_one(p) * cloud_shadow(p);
        sum += (fogged - before) * (forwards * lit - 1.0);
        before = fogged;
    }
    // Beyond the shadow maps everything is taken to be lit.
    sum += (fog_amount(o + d * reach) - before) * (forwards - 1.0);
    return frame.fog_sun.rgb * sum * frame.effects.y;
}

@fragment
fn fs_air(in: ScreenOut) -> Air {
    let size = vec2<i32>(textureDimensions(scene_depth));
    let raw = textureLoad(scene_depth, min(vec2<i32>(in.clip.xy) * 2, size - 1), 0);
    let o = frame.camera.xyz;
    let far = world_at(in.uv, 0.25);
    let d = normalize(far - o);
    var out: Air;
    out.cloud = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    if raw <= 0.0 && frame.cloud_field.w > 0.5 {
        out.cloud = march_clouds(o, d, dither(in.clip.xy));
    }
    var reach = 30000.0;
    if raw > 0.0 {
        reach = distance(world_at(in.uv, raw), o);
    }
    out.shaft = vec4<f32>(sun_shafts(o, d, reach, in.clip.xy + vec2<f32>(17.0, 5.0)), 1.0);
    return out;
}
