// The light meter: one pixel holding what to multiply the picture by, so that it is exposed as
// `wurld_render::comp::meter` would. The numbers are that function's.

@group(1) @binding(0) var scene: texture_2d<f32>;
@group(1) @binding(1) var before: texture_2d<f32>;

const KEY: f32 = 1.6;
const GREY: f32 = 0.17;
const DAYLIGHT: f32 = 0.17 / 0.042;
// Half a stop each, from 2^-17.
const BINS: i32 = 48;
const DARKEST: f32 = -17.0;

@fragment
fn fs_meter(in: ScreenOut) -> @location(0) vec4<f32> {
    // How many taps fall in each half stop, their weight and weighted stops.
    var count: array<f32, 48>;
    var weight: array<f32, 48>;
    var stops: array<f32, 48>;
    for (var i = 0; i < BINS; i++) {
        count[i] = 0.0;
        weight[i] = 0.0;
        stops[i] = 0.0;
    }
    var field = 0.0;
    var sky_area = 0.0;
    let grid = vec2<i32>(48, 27);
    for (var y = 0; y < grid.y; y++) {
        for (var x = 0; x < grid.x; x++) {
            let uv = (vec2<f32>(f32(x), f32(y)) + 0.5) / vec2<f32>(grid);
            let tap = textureSampleLevel(scene, screen_sampler, uv, 0.0);
            let c = tap.rgb;
            let stop = log2(clamp(dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)), 1e-5, 60.0));
            let bin = clamp(i32((stop - DARKEST) * 2.0), 0, BINS - 1);
            // The middle of the picture counts most.
            // The temporal pass stores sqrt(near/depth) in alpha.
            // Count distant land and open sky separately. A bright
            // window or a close subject shouldn't open the aperture.
            let distance_m = frame.proj.x / max(tap.a * tap.a, 1e-9);
            let sky = smoothstep(9000.0, 70000.0, distance_m);
            sky_area += sky;
            field += (1.0 - sky) * smoothstep(90.0, 340.0, distance_m);
            let d = uv - 0.5;
            let w = 1.0 / (1.0 + 6.0 * dot(d, d));
            count[bin] += 1.0;
            weight[bin] += w;
            stops[bin] += w * stop;
        }
    }
    // The brightness that 97 and 80 percent of the picture stay under.
    let total = f32(grid.x * grid.y);
    var bright = DARKEST;
    var upper = DARKEST;
    var below = 0.0;
    for (var i = 0; i < BINS; i++) {
        let next = below + count[i];
        let start = DARKEST + 0.5 * f32(i);
        if below < 0.8 * total && next >= 0.8 * total {
            upper = start + 0.5 * (0.8 * total - below) / count[i];
        }
        if below < 0.97 * total && next >= 0.97 * total {
            bright = start + 0.5 * (0.97 * total - below) / count[i];
        }
        below = next;
    }
    // Nothing counts as darker than six stops under the highlights.
    // The ACES shoulder has room for glints and low, backlit cloud.
    // Let open shadows on land influence the meter a little longer.
    let headroom = frame.grade.w * low_daylight();
    let least = bright - 6.0 - 0.8 * headroom;
    var sum = 0.0;
    var weights = 0.0;
    for (var i = 0; i < BINS; i++) {
        sum += max(stops[i], weight[i] * least);
        weights += weight[i];
    }
    let limit = min(7.0 * exp2(-bright), 3.5 * exp2(-upper));
    // Keep the foreground readable against a sunlit horizon. This
    // correction needs the temporal pass's depth and ACES headroom.
    let broad = smoothstep(0.082, 0.431, field / total) * smoothstep(0.021, 0.232, sky_area / total);
    let daylight = frame.effects.x * headroom * broad;
    var gain = GREY * min(exp2(-sum / weights + 0.72 * daylight), (1.0 + 0.38 * headroom + 0.83 * daylight) * limit);
    // Scenes dimmer than a sunny day are followed half of the way: dusk stays dusk.
    if gain > DAYLIGHT {
        gain = DAYLIGHT * sqrt(gain / DAYLIGHT);
    }
    gain = clamp(gain, 0.05, 4096.0) / KEY;
    // The eye takes a moment, and a passing glint does not make the picture pump.
    if frame.sky.y < 1.0 {
        let last = max(textureLoad(before, vec2<i32>(0), 0).r, 1e-3);
        gain = last * pow(gain / last, frame.sky.y);
    }
    return vec4<f32>(gain, gain, gain, 1.0);
}
