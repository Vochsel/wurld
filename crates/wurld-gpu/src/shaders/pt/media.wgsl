// The sky dome, fog, the cloud layer, volume grids and water waves: ports of
// `wurld_render::sky` and `wurld_render::media`. The tables themselves (the
// sky, its distribution, the baked clouds and their shadow) come from the
// CPU renderer through the heap, so there is one source for them.

const SKY_WIDTH: u32 = 256u;
const SKY_HEIGHT: u32 = 128u;

fn sun_direction() -> vec3<f32> {
    return gf(S_SUN_DIR).xyz;
}

fn sun_radiance() -> vec3<f32> {
    return gf(S_SUN_RAD).xyz;
}

fn sun_solid_angle() -> f32 {
    return gf(S_SUN_RAD).w;
}

fn height_of_row(v: f32) -> f32 {
    let s = 2.0 * v - 1.0;
    return s * abs(s);
}

fn texel_solid_angle(y: u32) -> f32 {
    return (height_of_row(f32(y + 1u) / f32(SKY_HEIGHT)) - height_of_row(f32(y) / f32(SKY_HEIGHT))) * (TAU / f32(SKY_WIDTH));
}

// Texel coordinates of a direction.
fn sky_coordinates(dir: vec3<f32>) -> vec2<f32> {
    var azimuth = atan2(dir.z, dir.x);
    if azimuth < 0.0 {
        azimuth += TAU;
    }
    let row = 0.5 + 0.5 * sqrt(min(abs(dir.y), 1.0)) * select(-1.0, 1.0, dir.y >= 0.0);
    return vec2<f32>(azimuth / TAU * f32(SKY_WIDTH), row * f32(SKY_HEIGHT));
}

fn sky_lookup(table: u32, dir: vec3<f32>) -> vec3<f32> {
    let c = sky_coordinates(dir);
    let fx = c.x - 0.5;
    let fy = clamp(c.y - 0.5, 0.0, f32(SKY_HEIGHT) - 1.0);
    let x0 = floor(fx);
    let y0 = floor(fy);
    let tx = fx - x0;
    let ty = fy - y0;
    let xa = u32((i32(x0) + i32(SKY_WIDTH)) % i32(SKY_WIDTH));
    let xb = (xa + 1u) % SKY_WIDTH;
    let ya = u32(y0);
    let yb = min(ya + 1u, SKY_HEIGHT - 1u);
    let top = mix(F(table + ya * SKY_WIDTH + xa).xyz, F(table + ya * SKY_WIDTH + xb).xyz, tx);
    let bottom = mix(F(table + yb * SKY_WIDTH + xa).xyz, F(table + yb * SKY_WIDTH + xb).xyz, tx);
    return mix(top, bottom, ty);
}

// Sky radiance towards `dir`, without the sun's disc and without clouds.
fn sky_radiance(dir: vec3<f32>) -> vec3<f32> {
    return sky_lookup(G.v[S_SKY_BASE].x, dir);
}

// The light arriving from `dir`: the sky with the cloud layer in front, without the sun's disc.
fn sky_light(dir: vec3<f32>) -> vec3<f32> {
    return sky_lookup(G.v[S_SKY_BASE].y, dir);
}

fn in_sun(dir: vec3<f32>) -> bool {
    return !is_zero(sun_radiance()) && dot(dir, sun_direction()) >= gf(S_SUN_DIR).w;
}

// A direction towards the sun's disc. The density is `1 / sun_solid_angle`.
fn sample_sun(u: vec2<f32>) -> vec3<f32> {
    let sun = gf(S_SUN_DIR);
    let cos_t = 1.0 - u.x * (1.0 - sun.w);
    let sin_t = sqrt(max(1.0 - cos_t * cos_t, 0.0));
    let phi = TAU * u.y;
    let tb = basis(sun.xyz);
    return normalize(tb.t * (cos(phi) * sin_t) + tb.b * (sin(phi) * sin_t) + sun.xyz * cos_t);
}

// A direction chosen in proportion to sky brightness; `w` is its density per steradian.
fn sky_sample(u: vec2<f32>) -> vec4<f32> {
    let total = gf(S_HAZE).w;
    let cdf = G.v[S_SKY_BASE].z;
    let weights = G.v[S_SKY_BASE].w;
    let goal = u.x * total;
    let count = SKY_WIDTH * SKY_HEIGHT;
    var lo = 0u;
    var hi = count;
    while lo < hi {
        let mid = (lo + hi) / 2u;
        if Wf(cdf + mid) <= goal {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    let index = min(lo, count - 1u);
    var below = 0.0;
    if index > 0u {
        below = Wf(cdf + index - 1u);
    }
    let weight = Wf(weights + index);
    // Reuse the leftover of the first number to place the point inside the texel.
    let across = clamp((goal - below) / (weight * total), 0.0, 0.999999);
    let x = index % SKY_WIDTH;
    let y = index / SKY_WIDTH;
    let h0 = height_of_row(f32(y) / f32(SKY_HEIGHT));
    let h1 = height_of_row(f32(y + 1u) / f32(SKY_HEIGHT));
    let s = h0 + (h1 - h0) * u.y;
    let c = sqrt(max(1.0 - s * s, 0.0));
    let azimuth = (f32(x) + across) / f32(SKY_WIDTH) * TAU;
    return vec4<f32>(c * cos(azimuth), s, c * sin(azimuth), weight / texel_solid_angle(y));
}

// The density with which `sky_sample` picks `dir`.
fn sky_pdf(dir: vec3<f32>) -> f32 {
    let c = sky_coordinates(dir);
    let x = min(u32(c.x), SKY_WIDTH - 1u);
    let y = min(u32(c.y), SKY_HEIGHT - 1u);
    return Wf(G.v[S_SKY_BASE].w + y * SKY_WIDTH + x) / texel_solid_angle(y);
}

fn phase_hg(cos_theta: f32, g: f32) -> f32 {
    let d = 1.0 + g * g - 2.0 * g * cos_theta;
    return (1.0 - g * g) / (4.0 * PI * d * sqrt(d));
}

fn sample_hg(d: vec3<f32>, g: f32, u: vec2<f32>) -> vec3<f32> {
    var cos_t = 1.0 - 2.0 * u.x;
    if abs(g) >= 1e-3 {
        let s = (1.0 - g * g) / (1.0 - g + 2.0 * g * u.x);
        cos_t = clamp((1.0 + g * g - s * s) / (2.0 * g), -1.0, 1.0);
    }
    let sin_t = sqrt(max(1.0 - cos_t * cos_t, 0.0));
    let phi = TAU * u.y;
    let tb = basis(d);
    return normalize(tb.t * (sin_t * cos(phi)) + tb.b * (sin_t * sin(phi)) + d * cos_t);
}

// Height fog: density falls by half every `falloff` metres above `base`.

fn fog_on() -> bool {
    return G.v[S_FOG].w != 0u;
}

// Density at `o` and its rate of change along `d`.
fn fog_along(o: vec3<f32>, d: vec3<f32>) -> vec2<f32> {
    let fog = gf(S_FOG);
    // Below the base the fog stops thickening after a few falloffs.
    return vec2<f32>(fog.x * exp(min(-fog.z * (o.y - fog.y), 4.0)), fog.z * d.y);
}

fn fog_optical_depth(o: vec3<f32>, d: vec3<f32>, t: f32) -> f32 {
    let ra = fog_along(o, d);
    if abs(ra.y) * t < 1e-4 {
        return ra.x * t;
    }
    return ra.x * (1.0 - exp(min(-ra.y * t, 30.0))) / ra.y;
}

// The distance at which the optical depth reaches `tau`, or a negative number if it never does.
fn fog_distance(o: vec3<f32>, d: vec3<f32>, tau: f32) -> f32 {
    let ra = fog_along(o, d);
    if abs(ra.y) * min(tau / ra.x, 1e7) < 1e-4 {
        return tau / ra.x;
    }
    let x = 1.0 - tau * ra.y / ra.x;
    if x > 0.0 {
        return -log(x) / ra.y;
    }
    return -1.0;
}

// What light scattered once in thin fog gains from scattering again.
fn fog_scatters_again(p: vec3<f32>) -> vec3<f32> {
    let rho = fog_along(p, vec3<f32>(1.0, 0.0, 0.0)).x;
    let caught = min(1.0 - exp(-rho * 2.0 * LN_2 / gf(S_FOG).z), 0.6);
    return vec3<f32>(1.0) / (vec3<f32>(1.0) - gf(S_FOG_ALBEDO).xyz * caught);
}

// A collision before `t_max`, or a negative number.
fn fog_sample(o: vec3<f32>, d: vec3<f32>, t_max: f32, u: f32) -> f32 {
    let t = fog_distance(o, d, -log(max(1.0 - u, 1e-12)));
    if t >= 0.0 && t < t_max {
        return t;
    }
    return -1.0;
}

// A point inside the fog along the stretch, in proportion to what the fog catches there:
// (distance, fraction caught), with a negative distance when there is no fog in the way.
fn fog_sample_within(o: vec3<f32>, d: vec3<f32>, t_max: f32, u: f32) -> vec2<f32> {
    let tau = fog_optical_depth(o, d, min(t_max, 1e6));
    if tau < 1e-5 {
        return vec2<f32>(-1.0, 0.0);
    }
    let caught = 1.0 - exp(-tau);
    let t = fog_distance(o, d, -log(max(1.0 - u * caught, 1e-12)));
    if t < 0.0 {
        return vec2<f32>(-1.0, 0.0);
    }
    return vec2<f32>(min(t, t_max), caught);
}

// The cloud layer.

const CLOUD_REACH: f32 = 22000.0;
const SHADOW_SIZE: i32 = 512;
const PUFF_SIZE: i32 = 64;
const NEAR_LIGHT: f32 = 420.0;
const DETAIL_PERIOD: f32 = 1150.0;

fn clouds_on() -> bool {
    return G.v[S_CLOUD].w != 0u;
}

fn puffs(p: vec3<f32>) -> f32 {
    let base = G.v[S_CLOUD_BASE].w;
    let q = p * f32(PUFF_SIZE) - 0.5;
    let b = floor(q);
    let f = q - b;
    let i0 = ((vec3<i32>(b) % PUFF_SIZE) + PUFF_SIZE) % PUFF_SIZE;
    let i1 = (i0 + 1) % PUFF_SIZE;
    let r00 = base + u32((i0.z * PUFF_SIZE + i0.y) * PUFF_SIZE);
    let r10 = base + u32((i0.z * PUFF_SIZE + i1.y) * PUFF_SIZE);
    let r01 = base + u32((i1.z * PUFF_SIZE + i0.y) * PUFF_SIZE);
    let r11 = base + u32((i1.z * PUFF_SIZE + i1.y) * PUFF_SIZE);
    let x0 = u32(i0.x);
    let x1 = u32(i1.x);
    return mix(
        mix(mix(Wf(r00 + x0), Wf(r00 + x1), f.x), mix(Wf(r10 + x0), Wf(r10 + x1), f.x), f.y),
        mix(mix(Wf(r01 + x0), Wf(r01 + x1), f.x), mix(Wf(r11 + x0), Wf(r11 + x1), f.x), f.y),
        f.z,
    );
}

fn cloud_cell(x: i32, y: i32, z: i32) -> f32 {
    let n = bitcast<i32>(G.v[S_CLOUD_GRID].w);
    let ny = bitcast<i32>(G.v[S_CLOUD_OFFSET].w);
    if x < 0 || z < 0 || x >= n || z >= n || y < 0 || y >= ny {
        return 0.0;
    }
    return Wf(G.v[S_CLOUD_BASE].x + u32((z * n + x) * ny + y));
}

// The broad shape, from the grid.
fn cloud_coarse(p: vec3<f32>) -> f32 {
    let layer = gf(S_CLOUD);
    if p.y <= layer.x || p.y >= layer.y {
        return 0.0;
    }
    let grid = gf(S_CLOUD_GRID);
    let ny = f32(G.v[S_CLOUD_OFFSET].w);
    let q = vec3<f32>((p.x - grid.x) / grid.z - 0.5, (p.y - layer.x) / (layer.y - layer.x) * ny - 0.5, (p.z - grid.y) / grid.z - 0.5);
    let b = floor(q);
    let f = q - b;
    let i = vec3<i32>(b);
    return mix(
        mix(mix(cloud_cell(i.x, i.y, i.z), cloud_cell(i.x + 1, i.y, i.z), f.x), mix(cloud_cell(i.x, i.y + 1, i.z), cloud_cell(i.x + 1, i.y + 1, i.z), f.x), f.y),
        mix(mix(cloud_cell(i.x, i.y, i.z + 1), cloud_cell(i.x + 1, i.y, i.z + 1), f.x), mix(cloud_cell(i.x, i.y + 1, i.z + 1), cloud_cell(i.x + 1, i.y + 1, i.z + 1), f.x), f.y),
        f.z,
    );
}

fn cloud_light_cell(x: i32, y: i32, z: i32) -> f32 {
    let m = bitcast<i32>(G.v[S_CLOUD_GRID].w) / 2;
    let ny = bitcast<i32>(G.v[S_CLOUD_OFFSET].w);
    let c = clamp(vec3<i32>(x, y, z), vec3<i32>(0), vec3<i32>(m - 1, ny - 1, m - 1));
    return Wf(G.v[S_CLOUD_BASE].y + u32((c.z * m + c.x) * ny + c.y));
}

// The baked optical depth towards the sun at `p`.
fn cloud_far_depth(p: vec3<f32>) -> f32 {
    let layer = gf(S_CLOUD);
    let grid = gf(S_CLOUD_GRID);
    let ny = f32(G.v[S_CLOUD_OFFSET].w);
    let cell = grid.z * 2.0;
    let q = vec3<f32>((p.x - grid.x) / cell - 0.5, (p.y - layer.x) / (layer.y - layer.x) * ny - 0.5, (p.z - grid.y) / cell - 0.5);
    let b = floor(q);
    let f = q - b;
    let i = vec3<i32>(b);
    return mix(
        mix(mix(cloud_light_cell(i.x, i.y, i.z), cloud_light_cell(i.x + 1, i.y, i.z), f.x), mix(cloud_light_cell(i.x, i.y + 1, i.z), cloud_light_cell(i.x + 1, i.y + 1, i.z), f.x), f.y),
        mix(mix(cloud_light_cell(i.x, i.y, i.z + 1), cloud_light_cell(i.x + 1, i.y, i.z + 1), f.x), mix(cloud_light_cell(i.x, i.y + 1, i.z + 1), cloud_light_cell(i.x + 1, i.y + 1, i.z + 1), f.x), f.y),
        f.z,
    );
}

// Cloud density at a point, 0 to 1: the grid with its soft edge carved into small round puffs.
fn cloud_density(p: vec3<f32>) -> f32 {
    let coarse = cloud_coarse(p);
    if coarse <= 0.0 {
        return 0.0;
    }
    if coarse >= 0.999 {
        return 1.0;
    }
    let q = p + gf(S_CLOUD_OFFSET).xyz;
    let detail = 0.65 * puffs(q / DETAIL_PERIOD) + 0.35 * puffs(q / (DETAIL_PERIOD * 0.31) + vec3<f32>(0.37));
    return clamp((coarse - (1.0 - coarse) * (0.92 - 1.55 * detail)) * 3.5, 0.0, 1.0);
}

// Optical depth from `p` to the sun: a short march through the detail, then the baked grid.
fn cloud_sun_depth(p: vec3<f32>) -> f32 {
    let sun = gf(S_CLOUD_SUN).xyz;
    if sun.y <= 0.01 {
        return 50.0;
    }
    var depth = 0.0;
    depth += cloud_density(p + sun * (0.04 * NEAR_LIGHT)) * 0.08 * NEAR_LIGHT;
    depth += cloud_density(p + sun * (0.14 * NEAR_LIGHT)) * 0.12 * NEAR_LIGHT;
    depth += cloud_density(p + sun * (0.3 * NEAR_LIGHT)) * 0.2 * NEAR_LIGHT;
    depth += cloud_density(p + sun * (0.53 * NEAR_LIGHT)) * 0.26 * NEAR_LIGHT;
    depth += cloud_density(p + sun * (0.83 * NEAR_LIGHT)) * 0.34 * NEAR_LIGHT;
    let beyond = p + sun * NEAR_LIGHT;
    var far = 0.0;
    if beyond.y < gf(S_CLOUD).y {
        far = cloud_far_depth(beyond);
    }
    return depth * gf(S_CLOUD).z + far;
}

// Light at a point in the cloud: (sun, ambient, above).
fn cloud_glow(p: vec3<f32>, cos_sun: f32) -> vec3<f32> {
    let layer = gf(S_CLOUD);
    let depth = cloud_sun_depth(p);
    var energy = 1.0;
    var shadow = 1.0;
    var spread = 1.0;
    var sun = 0.0;
    for (var i = 0; i < 8; i++) {
        // Droplets throw most light forwards (the silver lining) and a little straight back.
        let phase = 0.82 * phase_hg(cos_sun, 0.8 * spread) + 0.18 * phase_hg(cos_sun, -0.3 * spread);
        sun += energy * exp(-depth * shadow) * phase;
        energy *= 0.64;
        shadow *= 0.42;
        spread *= 0.5;
    }
    let h = clamp((p.y - layer.x) / (layer.y - layer.x), 0.0, 1.0);
    let buried = exp(-depth * 0.06);
    return vec3<f32>(sun, (0.3 + 0.7 * h) * (0.45 + 0.55 * buried), h * h);
}

fn cloud_shadow_at(x: i32, z: i32) -> f32 {
    if x < 0 || z < 0 || x >= SHADOW_SIZE || z >= SHADOW_SIZE {
        return 1.0;
    }
    return Wf(G.v[S_CLOUD_BASE].z + u32(z * SHADOW_SIZE + x));
}

// How much sunlight reaches a point below the layer.
fn cloud_sun_shadow(p: vec3<f32>) -> f32 {
    let sun = gf(S_CLOUD_SUN);
    if G.v[S_CLOUD_SUN].w == 0u {
        return 1.0;
    }
    let grid = gf(S_CLOUD_GRID);
    let q = p + sun.xyz * ((gf(S_CLOUD).x - p.y) / sun.y);
    let size = 2.0 * CLOUD_REACH / f32(SHADOW_SIZE);
    let fx = (q.x - grid.x) / size - 0.5;
    let fz = (q.z - grid.y) / size - 0.5;
    let x0 = floor(fx);
    let z0 = floor(fz);
    let tx = fx - x0;
    let tz = fz - z0;
    let x = i32(x0);
    let z = i32(z0);
    let near = mix(cloud_shadow_at(x, z), cloud_shadow_at(x + 1, z), tx);
    let far = mix(cloud_shadow_at(x, z + 1), cloud_shadow_at(x + 1, z + 1), tx);
    return near + (far - near) * tz;
}

// The stretch of a ray inside the layer; `x > y` when there is none.
fn cloud_span(o: vec3<f32>, d: vec3<f32>, t_max: f32) -> vec2<f32> {
    let layer = gf(S_CLOUD);
    let grid = gf(S_CLOUD_GRID);
    var t0 = 0.0;
    var t1 = t_max;
    if abs(d.y) < 1e-6 {
        if o.y <= layer.x || o.y >= layer.y {
            return vec2<f32>(1.0, 0.0);
        }
    } else {
        let a = (layer.x - o.y) / d.y;
        let b = (layer.y - o.y) / d.y;
        t0 = max(t0, min(a, b));
        t1 = min(t1, max(a, b));
    }
    // Stop where the grid ends.
    let level_speed = length(d.xz);
    if level_speed > 1e-6 {
        let centre = grid.xy + CLOUD_REACH;
        let away = length(o.xz - centre);
        t1 = min(t1, (CLOUD_REACH * 1.05 + away) / level_speed);
    }
    if t0 < t1 {
        return vec2<f32>(t0, t1);
    }
    return vec2<f32>(1.0, 0.0);
}

struct CloudSeen {
    // The fraction of what is behind that still shows.
    through: f32,
    sun: f32,
    ambient: f32,
    above: f32,
    distance: f32,
}

// Looks through the layer along a ray, without noise.
fn cloud_march(o: vec3<f32>, d: vec3<f32>, t_max: f32, jitter: f32, cos_sun: f32) -> CloudSeen {
    var seen = CloudSeen(1.0, 0.0, 0.0, 0.0, 0.0);
    let span = cloud_span(o, d, t_max);
    if span.x >= span.y {
        return seen;
    }
    let sigma = gf(S_CLOUD).z;
    let steps = u32(clamp(ceil((span.y - span.x) / 70.0), 8.0, 80.0));
    let stride = (span.y - span.x) / f32(steps);
    var weight = 0.0;
    for (var i = 0u; i < steps; i++) {
        let t = span.x + (f32(i) + jitter) * stride;
        let p = o + d * t;
        let density = cloud_density(p);
        if density <= 0.0 {
            continue;
        }
        let stays = exp(-density * sigma * stride);
        let glow = cloud_glow(p, cos_sun);
        let share = seen.through * (1.0 - stays);
        seen.sun += share * glow.x;
        seen.ambient += share * glow.y * (1.0 - 0.6 * glow.z);
        seen.above += share * glow.y * 0.6 * glow.z;
        seen.distance += share * t;
        weight += share;
        seen.through *= stays;
        if seen.through < 0.005 {
            seen.through = 0.0;
            break;
        }
    }
    if weight > 0.0 {
        seen.distance /= weight;
    }
    return seen;
}

// The fraction of light that crosses the layer along a ray, by ratio tracking.
fn cloud_transmittance(o: vec3<f32>, d: vec3<f32>, t_max: f32) -> f32 {
    let span = cloud_span(o, d, t_max);
    if span.x >= span.y {
        return 1.0;
    }
    let sigma = gf(S_CLOUD).z;
    var t = span.x;
    var tr = 1.0;
    for (var i = 0; i < 4096; i++) {
        t -= log(max(1.0 - rng_f32(), 1e-12)) / sigma;
        if t >= span.y {
            return tr;
        }
        tr *= 1.0 - cloud_density(o + d * t);
        if tr < 0.003 {
            return 0.0;
        }
    }
    return tr;
}

// Volume grids (smoke and fire).

fn volume_at(v: u32, x: i32, y: i32, z: i32) -> f32 {
    let dims = Q(v + 4u);
    let n = vec3<i32>(dims.xyz);
    if x < 0 || y < 0 || z < 0 || x >= n.x || y >= n.y || z >= n.z {
        return 0.0;
    }
    return Wf(BASE3.w + dims.w + u32((z * n.y + y) * n.x + x));
}

fn volume_value(v: u32, p: vec3<f32>) -> f32 {
    let origin = F(v + 3u);
    let q = (p - origin.xyz) / origin.w - 0.5;
    let b = floor(q);
    let f = q - b;
    let i = vec3<i32>(b);
    return mix(
        mix(mix(volume_at(v, i.x, i.y, i.z), volume_at(v, i.x + 1, i.y, i.z), f.x), mix(volume_at(v, i.x, i.y + 1, i.z), volume_at(v, i.x + 1, i.y + 1, i.z), f.x), f.y),
        mix(mix(volume_at(v, i.x, i.y, i.z + 1), volume_at(v, i.x + 1, i.y, i.z + 1), f.x), mix(volume_at(v, i.x, i.y + 1, i.z + 1), volume_at(v, i.x + 1, i.y + 1, i.z + 1), f.x), f.y),
        f.z,
    );
}

struct VolumeSpan {
    o: vec3<f32>,
    d: vec3<f32>,
    t0: f32,
    t1: f32,
}

// The ray in the grid's space and where it is inside the box (`t0 >= t1` when it is not).
fn volume_span(v: u32, o: vec3<f32>, d: vec3<f32>, t_max: f32) -> VolumeSpan {
    let lo = rows_point(v, o);
    let ld = rows_vector(v, d);
    let origin = F(v + 3u);
    let top = origin.xyz + vec3<f32>(Q(v + 4u).xyz) * origin.w;
    let inv = inverse_direction(ld);
    let a = (origin.xyz - lo) * inv;
    let b = (top - lo) * inv;
    return VolumeSpan(lo, ld, max(max3(min(a, b)), 0.0), min(min3(max(a, b)), t_max));
}

// A collision before `t_max` by delta tracking: (distance, density there), or a negative distance.
fn volume_collide(v: u32, o: vec3<f32>, d: vec3<f32>, t_max: f32) -> vec2<f32> {
    let span = volume_span(v, o, d, t_max);
    if span.t0 >= span.t1 {
        return vec2<f32>(-1.0, 0.0);
    }
    let majorant = F(v + 5u).w;
    let density = F(v + 6u).w;
    var t = span.t0;
    for (var i = 0; i < 4096; i++) {
        t -= log(max(1.0 - rng_f32(), 1e-12)) / majorant;
        if t >= span.t1 {
            break;
        }
        let value = volume_value(v, span.o + span.d * t);
        if rng_f32() * majorant < value * density {
            return vec2<f32>(t, value);
        }
    }
    return vec2<f32>(-1.0, 0.0);
}

fn volume_transmittance(v: u32, o: vec3<f32>, d: vec3<f32>, t_max: f32) -> f32 {
    let span = volume_span(v, o, d, t_max);
    if span.t0 >= span.t1 {
        return 1.0;
    }
    let majorant = F(v + 5u).w;
    let density = F(v + 6u).w;
    var t = span.t0;
    var tr = 1.0;
    for (var i = 0; i < 4096; i++) {
        t -= log(max(1.0 - rng_f32(), 1e-12)) / majorant;
        if t >= span.t1 {
            return tr;
        }
        tr *= 1.0 - volume_value(v, span.o + span.d * t) * density / majorant;
        if tr < 0.003 {
            return 0.0;
        }
    }
    return tr;
}

fn wave_resolved(wavelength: f32, footprint: f32) -> f32 {
    return clamp((wavelength / max(footprint, 1e-6) - 1.0) * 0.5, 0.0, 1.0);
}

fn wave_ripple(x: f32, z: f32, time: f32, wave_length: f32) -> f32 {
    return perlin3(vec3<f32>(x * 9.0 / wave_length, time * 0.8, z * 9.0 / wave_length), 5u);
}

// The normal of a water surface at a point and time. Waves shorter than `footprint`
// (what a pixel covers there) are left out: they would only be noise.
fn wave_normal(x: f32, z: f32, time: f32, height: f32, wave_length: f32, flow: vec2<f32>, footprint: f32) -> vec3<f32> {
    if height <= 0.0 || wave_length <= 0.0 {
        return vec3<f32>(0.0, 1.0, 0.0);
    }
    var dx = 0.0;
    var dz = 0.0;
    var heading = 0.6;
    if dot(flow, flow) > 1e-8 {
        heading = atan2(flow.y, flow.x);
    }
    let px = x - flow.x * time;
    let pz = z - flow.y * time;
    let slow = vec3<f32>(px * 0.3 / wave_length, time * 0.07, pz * 0.3 / wave_length);
    let warp = perlin3(slow, 9u) * 7.0;
    let swell = 0.55 + 0.9 * (0.5 + 0.5 * perlin3(slow * 0.6, 13u));
    var amplitude = height * 0.5 * swell;
    var wavelength = wave_length;
    var fan = array<f32, 7>(0.0, 0.9, -0.7, 1.9, -1.6, 2.7, -2.4);
    for (var i = 0; i < 7; i++) {
        let angle = heading + fan[i];
        let cx = cos(angle);
        let cz = sin(angle);
        let k = TAU / wavelength;
        // Deep-water waves: speed grows with the root of the wavelength.
        let speed = sqrt(9.81 / k);
        let phase = k * (px * cx + pz * cz) - k * speed * time + f32(i) * 1.7 + warp * (1.0 + 0.6 * f32(i));
        let slope = amplitude * k * cos(phase) * wave_resolved(wavelength, footprint);
        dx += slope * cx;
        dz += slope * cz;
        amplitude *= 0.5;
        wavelength *= 0.68;
    }
    let e = wave_length * 0.01;
    let scale = height * 0.08 / e * wave_resolved(wave_length / 9.0, footprint);
    dx += (wave_ripple(px + e, pz, time, wave_length) - wave_ripple(px - e, pz, time, wave_length)) * scale;
    dz += (wave_ripple(px, pz + e, time, wave_length) - wave_ripple(px, pz - e, time, wave_length)) * scale;
    return normalize(vec3<f32>(-dx, 1.0, -dz));
}
