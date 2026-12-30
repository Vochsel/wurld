// Per-frame uniforms and the lighting shared by every pass. Mirrors
// `FrameUniform` in `renderer.rs` and the sky model in `sky.rs`.

struct Light {
    position: vec4<f32>,  // xyz, radius
    color: vec4<f32>,     // rgb * intensity, kind (0 point, 1 spot)
    direction: vec4<f32>, // xyz, cos of the outer half angle
    cone: vec4<f32>,      // cos of the inner half angle
}

struct Pane {
    plane: vec4<f32>,
    rect: vec4<f32>,
}

struct Frame {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera: vec4<f32>,      // position, time in seconds
    forward: vec4<f32>,     // view direction, 1 if the target needs sRGB encoding
    viewport: vec4<f32>,    // width, height, 1 / width, 1 / height
    sun_dir: vec4<f32>,     // towards the sun, cos of the disc's half angle
    sun_color: vec4<f32>,   // radiance of a white surface facing the sun, 1 if shadows are drawn
    sky: vec4<f32>,         // sun bearing, meter share (0 disables), cloud seed high bits, exposure multiplier
    haze: vec4<f32>,        // extinction of clear air per metre
    fog: vec4<f32>,         // density, base, ln 2 / falloff, unused
    fog_color: vec4<f32>,   // radiance of thick fog
    clouds: vec4<f32>,      // coverage, base, top, density
    clouds_wind: vec4<f32>, // wind x, wind z, cloud seed low bits, seconds since the cloud field was baked
    sh: array<vec4<f32>, 9>, // .rgb diffuse sky, first .w added daylight
    cascade_vp: array<mat4x4<f32>, 4>,
    cascade_far: vec4<f32>,   // view distance where each cascade ends
    cascade_texel: vec4<f32>, // metres per shadow texel
    shadow: vec4<f32>,        // 1 / atlas size, cascade count, offline shot, unused
    film_rail: array<vec4<f32>, 3>,
    light_count: vec4<u32>,   // lights, ripples, lights with shadows, unused
    lights: array<Light, 16>,
    prev_view_proj: mat4x4<f32>,  // the last frame, without its jitter
    plain_view_proj: mat4x4<f32>, // this frame without its jitter
    jitter: vec4<f32>,      // this frame's offset in clip space (x, y), frame number for noise (0: none), frames averaged
    proj: vec4<f32>,        // near plane, pixels per radian, quality (0 smooth, 1 auto, 2 high), internal height
    wind: vec4<f32>,        // unit direction the wind blows towards (x, z), speed in m/s, gustiness
    wind_time: vec4<f32>,   // turbulence, time of the last frame, distance over height beyond which a tree is an impostor, pixels per radian for thinning small things
    effects: vec4<f32>,     // ambient occlusion, mist and sun shafts, rain, wetness of open ground
    lens: vec4<f32>,        // focus distance, pixels of blur per unit of |1 - focus / depth|, largest blur, bloom
    cloud_field: vec4<f32>, // min x, min z, 1 / extent of the baked cloud grid, 1 if there is one
    cloud_more: vec4<f32>,  // extinction per metre, then the drift of the fine detail (x, y, z)
    water_map: vec4<f32>,   // min x, min z, 1 / size x, 1 / size z of the map of water levels
    water_base: vec4<f32>,  // map height offset, 1 for water, X and Z of the mirror normal
    mirror: vec4<f32>,      // plane offset, reflection strength, pixels per radian, Y of the mirror normal
    ripples: array<vec4<f32>, 8>, // x, z, time it began, strength
    reflected_view_proj: mat4x4<f32>,
    fog_sun: vec4<f32>,     // the part of the fog's light that comes straight from the sun
    canopy: vec4<f32>,      // min x, min z, inverse width (zero without trees), reference elevation
    hills: array<vec4<f32>, 2>, // XZ to sun-aligned UV, elevation origin and sample interval
    forest_sun: array<vec4<f32>, 3>, // world to light coordinates for the standing forest
    grade: vec4<f32>,       // exposure scale, green chroma compression, lens fall-off, ACES SDR
    room_origin: vec4<f32>, // minimum corner, probe spacing (zero disables)
    room_span: vec4<f32>,   // world-space size of the light grid
    outlook: vec4<f32>,     // centre of largest pane and 1 for glazing
    panes: array<Pane, 8>,
}

@group(0) @binding(0) var<uniform> frame: Frame;

fn film_eye(at: vec3<f32>) -> vec3<f32> {
    if frame.shadow.z > 0.5 { return rail_eye(at, frame.film_rail); }
    return frame.camera.xyz;
}

const PI: f32 = 3.14159265;

// ---- sky -------------------------------------------------------------

@group(0) @binding(3) var sky_map: texture_2d<f32>;
@group(0) @binding(4) var sky_sampler: sampler;
// Linear and clamped, for everything read by position on screen.
@group(0) @binding(5) var screen_sampler: sampler;
// Linear and repeating.
@group(0) @binding(6) var tile_sampler: sampler;
// Red: sunlight that passes the cloud layer, by where its ray crosses the base. Green: how much cloud is overhead.
@group(0) @binding(7) var cloud_map: texture_2d<f32>;
// Height of the nearest water surface, relative to `frame.water_base.x`; far below where there is none.
@group(0) @binding(8) var water_level: texture_2d<f32>;
// Cover, crown top and height premultiplied by cover, and the denser core's opacity.
@group(0) @binding(9) var canopy_map: texture_2d<f32>;
@group(0) @binding(10) var grain_map: texture_2d<f32>;
@group(0) @binding(11) var grain_sampler: sampler;
@group(0) @binding(12) var sprig_map: texture_2d_array<f32>;
@group(0) @binding(13) var mineral_map: texture_3d<f32>;
@group(0) @binding(14) var room_field: texture_3d<f32>;
@group(0) @binding(15) var landscape: texture_2d<f32>;

// Probe centres are in the air between solid walls. Sample on the
// receiving side and blend back to open daylight across the guard cells.
fn room_light(world: vec3<f32>, n: vec3<f32>) -> vec4<f32> {
    let step = frame.room_origin.w;
    let outside = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    if step <= 0.0 { return outside; }
    let p = world + 0.7 * step * n - frame.room_origin.xyz;
    let edge = min(p, frame.room_span.xyz - p);
    let clearance = min(edge.x, min(edge.y, edge.z));
    if clearance <= 0.0 { return outside; }
    let sample = textureSampleLevel(room_field, screen_sampler, p / frame.room_span.xyz, 0.0);
    let light = 1.22 * sample.rgb * sample.rgb;
    let open = 0.11 + 0.89 * sample.a;
    return mix(outside, vec4<f32>(light, open), smoothstep(0.0, 2.5 * step, clearance));
}

// ---- depth -----------------------------------------------------------

// Distance along the view direction for a value of the (reversed, endless) depth buffer.
fn view_depth(raw: f32) -> f32 {
    return frame.proj.x / max(raw, 1e-9);
}

fn world_at(uv: vec2<f32>, raw: f32) -> vec3<f32> {
    let p = frame.inv_view_proj * vec4<f32>((uv * 2.0 - 1.0) * vec2<f32>(1.0, -1.0), raw, 1.0);
    return p.xyz / p.w;
}

// ---- clouds ----------------------------------------------------------

// Horizontal distance in fractions of the baked field. Keep scattered
// cumulus visible down to the lower sky, stopping before the field edge
// even after a 4 km displacement in the 44 km grid. The remaining 752 m
// covers the snapped grid centre, 420 m light probe and filtering. Closed
// decks blend out over a wider area. Reflections share the same horizon.
fn cloud_fade_range(broken: f32) -> vec2<f32> {
    return mix(vec2<f32>(0.22, 0.46), vec2<f32>(0.175, 0.392), broken);
}

// Where a ray from `world` towards `dir` crosses the base of the cloud layer, in the cloud map.
fn cloud_map_uv(world: vec3<f32>, dir: vec3<f32>) -> vec2<f32> {
    let q = world + dir * ((frame.clouds.y - world.y) / max(dir.y, 0.02));
    // The field was baked a while ago and has drifted with the wind since.
    return (q.xz - frame.clouds_wind.xy * frame.clouds_wind.w - frame.cloud_field.xy) * frame.cloud_field.z;
}

// Sky cover and light-space depth use the same clip-independent footprint.
// A two-texel guard keeps the bilinear filter inside its own tile. The
// smaller map hands over before reaching the edge and never follows the eye.
fn stand_sample(uv: vec2<f32>, row: f32) -> vec4<f32> {
    let edge = max(abs(uv.x - 0.5), abs(uv.y - 0.5));
    if edge >= 0.5 { return vec4<f32>(0.0); }
    let pad = 1.0 / f32(textureDimensions(canopy_map, 0).x);
    let outer = vec2<f32>(0.0, row) + clamp(uv * 0.5, vec2<f32>(pad), vec2<f32>(0.5 - pad));
    if edge >= 0.122 {
        return textureSampleLevel(canopy_map, screen_sampler, outer, 0.0);
    }
    let inner = vec2<f32>(0.75, row + 0.25) + (uv - 0.5) * 2.0;
    let detailed = textureSampleLevel(canopy_map, screen_sampler, inner, 0.0);
    if edge <= 0.083 { return detailed; }
    return mix(detailed, textureSampleLevel(canopy_map, screen_sampler, outer, 0.0), smoothstep(0.083, 0.122, edge));
}

// x is sky visibility and y is the fraction of the solar beam obscured
// by the whole stand. Keep the field separate from the cascade lookup.
fn canopy_light(world: vec3<f32>) -> vec2<f32> {
    if frame.canopy.z == 0.0 {
        return vec2<f32>(1.0, 0.0);
    }
    let c = stand_sample((world.xz - frame.canopy.xy) * frame.canopy.z, 0.0);
    let below = (c.g - (world.y - frame.canopy.w) * c.r) / max(c.b, 0.001);
    let open = 1.0 - (0.56 * c.r + 0.21 * c.a) * smoothstep(0.0, 0.67, below);
    let distance = length(world - film_eye(world));
    var blocked = 0.0;
    if frame.sun_color.w > 0.5 && distance > 25.0 {
        let p = vec4<f32>(world, 1.0);
        let uv = vec2<f32>(dot(frame.forest_sun[0], p), dot(frame.forest_sun[1], p));
        let light = stand_sample(uv, 0.5);
        let penetration = (light.g - light.r * dot(frame.forest_sun[2], p)) / max(light.b, 0.001);
        let receiver = smoothstep(0.025, 0.46, penetration);
        blocked = light.r * receiver * smoothstep(25.0, 225.0, distance);
    }
    return vec2<f32>(open, blocked);
}

// The spare alpha planes of the two solar tiles carry the distant
// terrain horizon and the distance light travelled from the blocker.
// Sample in world space. This shadow cannot swim with the camera.
fn hill_sun(world: vec3<f32>) -> f32 {
    let pitch = frame.hills[1].w;
    if pitch <= 0.0 || frame.sun_color.w < 0.5 { return 1.0; }
    let p = vec3<f32>(world.xz, 1.0);
    let uv = vec2<f32>(dot(frame.hills[0].xyz, p), dot(frame.hills[1].xyz, p));
    let guard = 1.0 / f32(textureDimensions(canopy_map, 0).x);
    if any(abs(uv - 0.5) > vec2<f32>(0.5 - guard)) { return 1.0; }
    let at = vec2<f32>(0.0, 0.5) + 0.5 * uv;
    let top = textureSampleLevel(canopy_map, screen_sampler, at, 0.0).a;
    let clearance = (world.y - frame.hills[0].w) - top + 0.038 * pitch;
    let reach = textureSampleLevel(canopy_map, screen_sampler, at + vec2<f32>(0.5, 0.0), 0.0).a;
    let penumbra = max(0.07 * pitch, reach * sqrt(max(0.0, 2.0 * (1.0 - frame.sun_dir.w))));
    return smoothstep(-penumbra, penumbra, clearance);
}

// The film maps are nested squares perpendicular to the sun. An
// unchanged point keeps the same shadow footprint over the whole take.
// Leave eight tile texels for the normal offset, disc and bilinear taps.
// Clip space spans two units and one tile spans half the atlas.
fn film_shadow_edge(c: i32, world: vec3<f32>) -> f32 {
    let p = abs((frame.cascade_vp[c] * vec4<f32>(world, 1.0)).xy);
    return max(p.x, p.y);
}

fn film_shadow_limit() -> f32 {
    return 1.0 - 32.0 * frame.shadow.x;
}

fn film_shadow_blend(edge: f32) -> f32 {
    return smoothstep(0.83, film_shadow_limit(), edge);
}

// Blend the two estimates of the same occlusion exactly once. Fading
// the last cascade to white and multiplying by a second fade introduces
// a bright band in a fully shaded forest. Live views follow view depth
// and film views follow the outer projection, including in reflections.
fn canopy_sun(world: vec3<f32>, resolved: f32, cover: f32) -> f32 {
    if frame.sun_color.w < 0.5 { return 1.0; }
    let last = max(i32(frame.shadow.y) - 1, 0);
    var far = 0.0;
    if frame.shadow.z > 0.5 {
        far = film_shadow_blend(film_shadow_edge(last, world));
    } else {
        let end = frame.cascade_far[last];
        let depth = dot(world - frame.camera.xyz, frame.forward.xyz);
        far = smoothstep(0.78 * end, end, depth);
    }
    let near_light = resolved * (1.0 - 0.35 * cover);
    // Both projections can see the same hill. Intersect visibility
    // instead of multiplying two independently filtered penumbrae.
    return min(hill_sun(world), mix(near_light, 1.0 - 0.95 * cover, far));
}

// Fraction of sunlight that the clouds let through to a point under them.
fn cloud_shadow(world: vec3<f32>) -> f32 {
    if frame.cloud_field.w < 0.5 || frame.sun_dir.y < 0.02 {
        return 1.0;
    }
    let through = textureSampleLevel(cloud_map, screen_sampler, cloud_map_uv(world, frame.sun_dir.xyz), 0.0).r;
    // At the edge of scattered cumulus, some forward-scattered light
    // still arrives from close to the sun. Approximate that order at half
    // optical depth (sqrt of Beer transmission). A clear ray stays clear
    // and an opaque core stays opaque. Dense decks use the baked value.
    let scattered = frame.haze.w * (1.0 - smoothstep(0.14, 0.26, frame.clouds.x))
                                 * (1.0 - smoothstep(0.60, 0.68, frame.clouds.w));
    return mix(through, sqrt(through), 0.5 * scattered);
}

// ---- water's edge ----------------------------------------------------

fn mirror_normal() -> vec3<f32> {
    return vec3<f32>(frame.water_base.z, frame.mirror.w, frame.water_base.w);
}

fn above_mirror(world: vec3<f32>) -> f32 {
    return dot(world, mirror_normal()) + frame.mirror.x;
}

// How wet a point is from the water beside it: 1 under water, fading out 0.28 m above it,
// as `wurld_render` has it.
fn bank_wetness(world: vec3<f32>) -> f32 {
    if frame.water_base.y < 0.5 {
        return 0.0;
    }
    let uv = (world.xz - frame.water_map.xy) * frame.water_map.zw;
    let level = textureSampleLevel(water_level, screen_sampler, uv, 0.0).r + frame.water_base.x;
    let dry = clamp((world.y - level) / 0.28, 0.0, 1.0);
    return 1.0 - dry * dry;
}

// The single-scatter table has a fixed multiple-scattering gain. At low
// elevations the direct beam reddens before the upper atmosphere does.
// Retain that cooler indirect light on clear days. Leave the night,
// flat skies, zenith sun and diffuse cloud decks alone.
fn low_daylight() -> f32 {
    return frame.haze.w * smoothstep(0.02, 0.22, frame.sun_dir.y)
        * (1.0 - smoothstep(0.32, 0.73, frame.sun_dir.y))
        * (1.0 - smoothstep(0.14, 0.68, frame.clouds.x));
}

// Radiance of the sky dome (no sun disc, no clouds) in a direction. The map
// is `sky::SkyDome`: rows crowd towards the horizon, columns turn with the sun.
fn sky_radiance(dir: vec3<f32>) -> vec3<f32> {
    let s = sign(dir.y) * sqrt(min(abs(dir.y), 1.0));
    // A vertical reflection has no bearing. Keep atan2 defined at both poles.
    let azimuth = atan2(dir.z, select(dir.x, 1.0, dir.x == 0.0 && dir.z == 0.0)) - frame.sky.x;
    let uv = vec2<f32>(azimuth / 6.2831853, 0.5 + 0.5 * s);
    let sky = textureSampleLevel(sky_map, sky_sampler, uv, 0.0).rgb;
    // The low sun's aureole is lit directly. The blue dome brightens
    // away from it, fading into the ground side of the lookup at the rim.
    let blue = low_daylight() * smoothstep(-0.03, 0.13, dir.y)
             * (1.0 - smoothstep(0.74, 0.994, dot(dir, frame.sun_dir.xyz)));
    return sky * (1.0 + vec3<f32>(-0.31, 0.16, 0.54) * blue);
}

// A thin sheet sees the sky from both sides. Only the first-order SH band changes
// sign, so evaluating the back of a leaf costs one subtraction and a clamp.
struct SkyLight {
    front: vec3<f32>,
    back: vec3<f32>,
}

fn sky_light(n: vec3<f32>) -> SkyLight {
    let s = frame.sh;
    let odd = s[1].rgb * n.y + s[2].rgb * n.z + s[3].rgb * n.x;
    // The ground hemisphere in SkyDome already includes the diffuse
    // bounce from terrain. The even SH bands illuminate both sides.
    let even = s[0].rgb
        + s[4].rgb * (n.x * n.y) + s[5].rgb * (n.y * n.z)
        + s[6].rgb * (3.0 * n.z * n.z - 1.0)
        + s[7].rgb * (n.x * n.z) + s[8].rgb * (n.x * n.x - n.y * n.y);
    // Open sides collect the cooler light from the horizon. A horizontal
    // surface sees less of that band. Both sides of a leaf share it.
    let side = 1.0 - n.y * n.y;
    let fill = 1.0 + s[0].w * (vec3<f32>(0.19, 0.20, 0.23) + vec3<f32>(0.66, 0.81, 0.99) * side);
    return SkyLight(max(even + odd, vec3<f32>(0.0)) * fill, max(even - odd, vec3<f32>(0.0)) * fill);
}

// Return a share of the light intercepted by broken cloud. The broad
// forward lobe keeps the direction of the sun. The rest arrives across
// the dome, so first project the intercepted energy onto the horizontal.
// The authored sky already accounts for the underside of a solid deck.
fn cloud_scatter(through: f32) -> vec2<f32> {
    let elevation = max(frame.sun_dir.y, 0.0);
    let diffuse = frame.haze.w * (1.0 - through) * (1.0 - smoothstep(0.26, 0.75, frame.clouds.x));
    return diffuse * elevation * vec2<f32>(0.10, 0.06 + 0.12 * elevation);
}

fn surface_sky(n: vec3<f32>, spread: f32, scatter: f32) -> SkyLight {
    let sky = sky_light(n);
    let diffuse = frame.sun_color.rgb * scatter;
    // Back faces see a diffuse return from the ground hemisphere.
    let band = 0.41 * n.y * (1.0 - spread);
    return SkyLight(mix(sky.front, frame.sh[0].rgb, spread) + diffuse * (0.59 + band),
                    mix(sky.back, frame.sh[0].rgb, spread) + diffuse * (0.59 - band));
}

// Radiance leaving a white diffuse surface that faces `n`, lit by the sky.
fn sky_irradiance(n: vec3<f32>) -> vec3<f32> {
    return sky_light(n).front;
}

// ---- fog -------------------------------------------------------------

fn fog_at_eye() -> f32 {
    return frame.fog.x * exp(-frame.fog.z * (frame.camera.y - frame.fog.y));
}

// Integral of exponential height fog along a ray. The linear limit near the
// horizon avoids loss of precision when the exponential is almost one.
fn fog_along(eye_density: f32, metres: f32, rise: f32) -> f32 {
    let dy = rise * frame.fog.z;
    var density = eye_density * (1.0 - 0.5 * dy);
    if dy < -40.0 {
        // A long descent from high above the layer can overflow exp(-dy).
        let end = frame.camera.y + rise - frame.fog.y;
        density = frame.fog.x * exp(min(-frame.fog.z * end, 80.0)) / -dy;
    } else if abs(dy) > 1e-3 {
        density = eye_density * (1.0 - exp(-dy)) / dy;
    }
    return 1.0 - exp(-max(density * metres, 0.0));
}

// Fraction of light lost to height fog between the camera and a point.
fn fog_amount(world: vec3<f32>) -> f32 {
    if frame.fog.x <= 0.0 {
        return 0.0;
    }
    let ray = world - frame.camera.xyz;
    return fog_along(fog_at_eye(), length(ray), ray.y);
}

// Near the ground the haze is partly shaded by the valley. More of the
// column sees unobstructed sunlight on a long ray towards the horizon.
// The sky, reflections and solid surfaces meet at the same radiance.
fn mist_light(distance_m: f32) -> vec3<f32> {
    let column = 0.48 * smoothstep(80.0, 1200.0, distance_m) + 0.52 * smoothstep(1100.0, 11000.0, distance_m);
    return frame.fog_color.rgb * (1.0 + vec3<f32>(1.42, 2.13, 2.86) * (column * low_daylight()));
}

// The visible sky and its reflection follow the same path. Near the
// horizon an oblique view stays within the sunlit layer. Facing the
// source, the dome already contains the forward aerosol lobe.
fn sky_clearance(dir: vec3<f32>, sunward: f32) -> f32 {
    return mix(smoothstep(0.10, 0.304, dir.y), smoothstep(0.012, 0.13, dir.y), sunward);
}

fn sky_background(dir: vec3<f32>) -> vec3<f32> {
    let mu = dot(dir, frame.sun_dir.xyz);
    let sunward = smoothstep(0.5, 0.925, mu);
    let core = smoothstep(0.984, 0.99975, mu);
    // Retain the solar aureole. Away from it, reduce the dome's broad
    // multiple-scattering fill most strongly at long wavelengths.
    let clear = low_daylight() * sky_clearance(dir, sunward) * (1.0 - 0.77 * core);
    let fill = mix(vec3<f32>(0.62, 0.34, 0.21), vec3<f32>(0.80, 0.51, 0.02), sunward);
    return sky_radiance(dir) * (1.0 - fill * clear);
}

fn sky_mist(dir: vec3<f32>, range: f32) -> vec3<f32> {
    // Use the distance into the valley mist for its illumination, not
    // the distance into space. Half a scale height bounds the bright
    // column on an ascending ray. Fog extinction still uses the integral.
    let local = range / (1.0 + 2.0 * range * frame.fog.z * max(0.0, dir.y));
    let sunward = smoothstep(0.5, 0.925, dot(dir, frame.sun_dir.xyz));
    return mix(mist_light(range), mist_light(local), sky_clearance(dir, sunward));
}

fn sky_horizon(dir: vec3<f32>) -> vec3<f32> {
    let side = 1.0 - smoothstep(0.16, 0.91, dot(dir, frame.sun_dir.xyz));
    let grazing = 1.0 - smoothstep(0.073, 0.272, abs(dir.y));
    return 1.0 + vec3<f32>(0.62, 0.97, 1.08) * (side * grazing * low_daylight());
}

fn sky_path(dir: vec3<f32>, background: vec3<f32>) -> vec3<f32> {
    let fog = fog_amount(frame.camera.xyz + dir * 30000.0);
    return mix(background, sky_mist(dir, 30000.0), fog) * sky_horizon(dir);
}

// Both the cheap cloud sheet and off-screen water reflection know
// the fraction of the direct beam that reaches the cloud base.
fn cloud_sheet_light(mu: f32, direct: f32, broken: f32) -> vec3<f32> {
    let toward = max(mu, 0.0);
    let cube = toward * toward * toward;
    let silver = 1.0 + 1.5 * cube * cube;
    let ground = sky_irradiance(vec3<f32>(0.0, -1.0, 0.0));
    let lit = frame.sun_color.rgb * (0.11 + 0.52 * direct) * silver + ground * (0.55 * broken) + frame.sh[0].rgb;
    let shade = low_daylight() * broken * (1.0 - direct);
    return lit * (1.0 - vec3<f32>(0.41, 0.35, 0.21) * shade);
}

// Fog, then the haze of clear air. A clear pane transmits a scene which already
// has its fog, so only its reflected share receives more scattered light.
fn apply_haze(misted: vec3<f32>, world: vec3<f32>, opacity: f32) -> vec3<f32> {
    var out = misted;
    if frame.haze.w > 0.5 {
        let ray = world - frame.camera.xyz;
        let t = length(ray);
        let d = ray / max(t, 1e-4);
        let height = max(frame.camera.y + ray.y * 0.5, 0.0);
        let through = exp(-frame.haze.rgb * (min(t, 2e5) * exp(-height / 6000.0)));
        let level = normalize(vec3<f32>(d.x, max(d.y, 0.0) * 0.15 + 0.015, d.z));
        // A low, side-lit ray sees the bright band just above the
        // horizon. Below the cloud deck an extra aerosol column
        // accumulates over the first few kilometres. Limit that
        // path smoothly as the observer looks out of the valley.
        let side = 1.0 - smoothstep(0.15, 0.88, dot(d, frame.sun_dir.xyz));
        let column = low_daylight() * side * min(1.0, 2100.0 / max(t, 1.0));
        let haze = through * mix(vec3<f32>(1.0), through, column);
        let scattered = sky_radiance(level) * mix(vec3<f32>(1.0), sky_horizon(level), 0.89 * column);
        out = out * haze + (1.0 - haze) * opacity * scattered;
    }
    return out;
}

fn apply_fog_layer(color: vec3<f32>, world: vec3<f32>, opacity: f32) -> vec3<f32> {
    let misted = mix(color, mist_light(distance(world, frame.camera.xyz)) * opacity, fog_amount(world));
    return apply_haze(misted, world, opacity);
}

fn apply_fog(color: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    return apply_fog_layer(color, world, 1.0);
}

// ---- surface lighting ------------------------------------------------

fn ggx_alpha2(roughness: f32) -> f32 {
    let a = max(roughness * roughness, 0.002);
    return a * a;
}

fn grazing_reflectance(f0: vec3<f32>) -> f32 {
    return min(max(f0.r, max(f0.g, f0.b)) * 50.0, 1.0);
}

// GGX times cosine and pi, for lights in units of a white card. Height-correlated
// Smith visibility, equivalent to the two lambdas in wurld_render::bsdf::gloss.
fn ggx_lobe(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, a2: f32, f0: vec3<f32>) -> vec3<f32> {
    let nl = dot(n, l);
    if nl <= 0.0 { return vec3<f32>(0.0); }
    let nv = max(dot(n, v), 1e-4);
    let h = (v + l) * inverseSqrt(max(dot(v + l, v + l), 1e-10));
    let nh = clamp(dot(n, h), 0.0, 1.0);
    let d = (1.0 - nh * nh) + a2 * nh * nh;
    let lambda_v = nl * sqrt(a2 + (1.0 - a2) * nv * nv);
    let lambda_l = nv * sqrt(a2 + (1.0 - a2) * nl * nl);
    let m = clamp(1.0 - dot(v, h), 0.0, 1.0);
    let fresnel = f0 + (grazing_reflectance(f0) - f0) * (m * m * m * m * m);
    return fresnel * (0.5 * a2 * nl / (d * d * (lambda_v + lambda_l)));
}

fn ggx_specular(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, roughness: f32, f0: vec3<f32>) -> vec3<f32> {
    return ggx_lobe(n, v, l, ggx_alpha2(roughness), f0) / PI;
}

// Split-sum approximation of the environment BRDF (Karis, mobile form).
fn env_integrals(roughness: f32, nv: f32) -> vec2<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = roughness * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    return max(vec2<f32>(-1.04, 1.04) * a004 + r.zw, vec2<f32>(0.0));
}

fn env_brdf(f0: vec3<f32>, roughness: f32, nv: f32) -> vec3<f32> {
    let ab = env_integrals(roughness, nv);
    return f0 * ab.x + grazing_reflectance(f0) * ab.y;
}

fn dither(at: vec2<f32>) -> f32 {
    // A different pattern each frame when frames are averaged, so the grain averages away.
    let frag = at + frame.jitter.z * vec2<f32>(5.588238, 3.1415927);
    return fract(52.9829189 * fract(dot(frag, vec2<f32>(0.06711056, 0.00583715))));
}

// A local light as it reaches a point.
struct Beam {
    dir: vec3<f32>,   // towards the light
    power: vec3<f32>, // radiance of a white surface that faces it
    size: f32,        // how wide the light looks: its radius over its distance
}

fn light_beam(i: u32, world: vec3<f32>) -> Beam {
    let light = frame.lights[i];
    let to = light.position.xyz - world;
    let d2 = max(dot(to, to), light.position.w * light.position.w + 1e-4);
    var beam: Beam;
    beam.dir = normalize(to);
    // Lights hold radiant intensity, and a white surface spreads what it gets over PI.
    beam.power = light.color.rgb / (d2 * PI);
    beam.size = light.position.w / sqrt(d2);
    if light.color.w > 0.5 {
        beam.power *= smooth01(light.direction.w, light.cone.x, dot(-beam.dir, light.direction.xyz));
    }
    return beam;
}

fn light_total() -> u32 {
    return min(frame.light_count.x, 16u);
}

// The cloud field stores both coverage and the light reaching its underside.
// Reuse the sky sheet's lighting and the marched layer's horizon fade.
fn sky_mirrored(origin: vec3<f32>, r: vec3<f32>) -> vec3<f32> {
    var sky = sky_background(r);
    if frame.cloud_field.w < 0.5 || origin.y >= frame.clouds.z {
        return sky;
    }
    let broken = 1.0 - smoothstep(0.12, 0.58, frame.clouds.x);
    let fade = cloud_fade_range(broken);
    let reach = max(frame.clouds.y - origin.y, 0.0) * frame.cloud_field.z * length(r.xz) / max(r.y, 1e-5);
    let below = 1.0 - smoothstep(frame.clouds.y, frame.clouds.z, origin.y);
    var coverage = 0.0;
    if reach < fade.y && r.y > 0.0 {
        let sheet = textureSampleLevel(cloud_map, screen_sampler, cloud_map_uv(origin, r), 0.0).rg;
        coverage = sheet.g * below * (1.0 - smoothstep(fade.x, fade.y, reach));
        let lit = cloud_sheet_light(dot(r, frame.sun_dir.xyz), sheet.r, broken);
        sky = mix(sky, lit, coverage);
    }
    let deck = smoothstep(0.6, 0.95, frame.clouds.x) * below;
    let grey = vec3<f32>(dot(sky, vec3<f32>(0.2126, 0.7152, 0.0722)));
    return mix(sky, grey, 0.72 * deck * (1.0 - (1.0 - coverage) * smoothstep(0.1, 0.35, r.y)));
}
