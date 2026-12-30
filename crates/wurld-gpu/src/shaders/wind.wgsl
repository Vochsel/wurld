// Wind on plants, worked out for each vertex so nothing is cooked again as time passes.
// A plant is known by its `anchor`: where it stands (xyz) and how tall it is (w: 0 for
// anything that is not a plant, negative for a tree that has an impostor). The motion is the part of `wurld_nodes`' wind that changes
// with time: sway about the pose the plant was cooked in, a gust front that travels
// downwind, and the flutter of small parts. `wind` is the direction blown towards (x, z),
// the speed in m/s and the gustiness; `turbulence` scales the flutter.

// Project peak displacement of sway, boughs and flutter. Use the same plant
// centre and camera for both LODs, shadows, reflections and the previous pose.
// A changing gust or adaptive triangle budget must never switch a band on or off.
fn wind_bands(anchor: vec4<f32>, wind: vec4<f32>, turbulence: f32, eye: vec3<f32>, pixels: f32) -> vec3<f32> {
    if anchor.w == 0.0 || wind.z <= 0.0 {
        return vec3<f32>(0.0);
    }
    if pixels <= 0.0 {
        return vec3<f32>(1.0);
    }
    let height = abs(anchor.w);
    let centre = anchor.xyz + vec3<f32>(0.0, 0.5 * height, 0.0);
    let near = max(distance(eye, centre) - 0.6 * height, 0.1);
    let peak = wind.z * wind.z * (1.0 + wind.w);
    let reach = min(0.0022 * peak * sqrt(height), 0.3 * height);
    let gusty = sqrt(peak) * turbulence;
    // Upper bounds on the lengths of the three offsets in wind_offset.
    let span = vec3<f32>(1.25 * reach, 0.00235 * gusty * min(height, 6.0), 0.00246 * gusty);
    return smoothstep(vec3<f32>(0.04), vec3<f32>(0.18), span * (pixels / near));
}

fn wind_offset(world: vec3<f32>, anchor: vec4<f32>, wind: vec4<f32>, turbulence: f32, time: f32, bands: vec3<f32>) -> vec3<f32> {
    if world.y <= anchor.y || all(bands == vec3<f32>(0.0)) {
        return vec3<f32>(0.0);
    }
    let height = abs(anchor.w);
    let h = clamp((world.y - anchor.y) / height, 0.0, 1.0);
    let along = vec3<f32>(wind.x, 0.0, wind.y);
    let across = vec3<f32>(-wind.y, 0.0, wind.x);
    // Gusts are bands across the wind, 40 to 60 m apart, that move with it.
    let s = dot(anchor.xz, wind.xy) - wind.z * time;
    let c = dot(anchor.xz, across.xz);
    let gust = 0.5 + 0.5 * sin(s * 0.11 + 1.7 * sin(c * 0.043) + 0.6 * sin(s * 0.031));
    let load = wind.z * wind.z * (1.0 - wind.w + wind.w * 2.0 * gust * gust);
    // A tall tree is stiffer for its size and slower than a tussock.
    let reach = min(0.0022 * load * sqrt(height), 0.3 * height);
    let phase = fract(sin(dot(anchor.xz, vec2<f32>(12.9898, 78.233))) * 43758.547) * 6.2831853;
    let rate = 6.2831853 * clamp(2.4 / sqrt(max(height, 0.2)), 0.22, 3.0);
    let bend = h * h * reach * bands.x;
    var offset = along * (bend * (0.75 * sin(rate * time + phase) + 0.9 * (gust - 0.5)));
    offset += across * (bend * 0.35 * sin(rate * 0.71 * time + phase * 1.9));
    // Boughs, a metre or two across, each in their own time; then leaves and blades.
    let gusty = sqrt(load) * turbulence * h;
    if bands.y > 0.0 {
        let bough = dot(world, vec3<f32>(0.83, 0.55, 0.69));
        offset += (along * sin(bough * 1.9 + rate * 1.9 * time + phase) + vec3<f32>(0.0, 0.5, 0.0) * sin(bough * 2.7 + rate * 2.3 * time))
            * (0.007 * gusty * min(height, 6.0) * 0.3 * bands.y);
    }
    if bands.z > 0.0 {
        let leaf = dot(world, vec3<f32>(7.1, 9.3, 8.2));
        offset += vec3<f32>(sin(leaf + time * 11.0), 0.6 * sin(leaf * 1.3 + time * 13.0), sin(leaf * 0.7 + time * 9.0)) * (0.0016 * gusty * bands.z);
    }
    return offset;
}

// A cached view can be used across several frames. Evaluate the transition against the
// current eye, so even a slow approach keeps moving between the two models. Both models
// (including every individual leaf) use the same point on the trunk and complementary
// samples of the same screen-space dither. See tree_choice in cull.rs.
fn tree_fade(end: f32, anchor: vec4<f32>, eye: vec3<f32>) -> f32 {
    if end == 0.0 {
        return 0.0;
    }
    let centre = anchor.xyz + vec3<f32>(0.0, 0.5 * abs(anchor.w), 0.0);
    let fine = 1.0 - smoothstep(0.84, 1.0, distance(eye, centre) / abs(end));
    // Zero means draw every sample. A negative cutoff of one draws none.
    if end > 0.0 {
        return select(-1.0, fine, fine > 0.0);
    }
    return -fine;
}

// The visible shoot and its shadow share a single filtered silhouette.
// lod::State::write encodes the four corners in the lengths of the normals.
fn sprig_corner(height: f32, magnitude: f32) -> f32 {
    let k = round(magnitude);
    // The fractional part stores up to a quarter of a unit of shelter.
    return select(0.0, k, height != 0.0 && k >= 2.0 && k <= 257.0 && magnitude >= k - 0.001 && magnitude <= k + 0.251);
}

fn sprig_coords(corner: f32) -> vec3<f32> {
    if corner == 0.0 { return vec3<f32>(-1.0); }
    let id = u32(corner) - 2u;
    if id >= 4u {
        // Independent array layers hold complete rectangular shoots.
        return vec3<f32>(f32(id & 1u), f32((id >> 1u) & 1u), f32(id >> 2u));
    }
    let uv = array<vec2<f32>, 4>(vec2<f32>(0.5, 0.0), vec2<f32>(1.0, 0.5),
        vec2<f32>(0.5, 1.0), vec2<f32>(0.0, 0.5));
    return vec3<f32>(uv[id], 0.0);
}

fn sprig_resolution(ux: vec2<f32>, uy: vec2<f32>) -> f32 {
    // Use projected area. Using just the short axis turns oblique sprays
    // into long opaque triangles. Subpixel clusters keep the whole card.
    let span = max(abs(ux.x * uy.y - ux.y * uy.x), 0.14 * max(dot(ux, ux), dot(uy, uy)));
    return 1.0 - smoothstep(0.09, 0.59, span);
}

fn sprig_cover(uv: vec3<f32>, alpha: f32) -> f32 {
    if uv.z > 0.5 {
        // Filtered edges lose projected leaf area where several leaves
        // overlap in depth. Keep the original holes and solid centres.
        var cover = alpha * (1.0 + (0.08 + alpha * 0.68) * (1.0 - alpha));
        // Two independent layers have joint coverage 1 - (1-a)^2.
        // The coarsest copies cover the same crown in a much smaller
        // raster footprint. See Print::write in lod.rs.
        if uv.z > 15.5 {
            cover *= 2.0 - cover;
            if uv.z > 31.5 { cover *= 2.0 - cover; }
            if uv.z > 47.5 { cover *= 2.0 - cover; }
            // Mip filtering spreads partial coverage into all four
            // corners. Overlap amplifies it there as much as in the
            // centre. Taper only the grouped bough, in every pass.
            let q = uv.xy * 2.0 - 1.0;
            let edge = smoothstep(0.71, 1.61, dot(q, q));
            let cluster = floor((uv.z + 0.5) / 16.0);
            cover *= 1.0 - edge * (0.16 + 0.24 * cluster);
        }
        return min(1.0, cover);
    }
    // Thin out towards the tips of the branch. Radial falloff inside
    // the diamond keeps straight geometry edges out of the silhouette.
    let q = uv.xy * 2.0 - 1.0;
    let edge = smoothstep(0.17, 0.78, dot(q, q));
    let cover = smoothstep(0.11, 0.96, alpha);
    return cover * (1.0 - 0.92 * edge);
}

// One trilinear sample rather than anisotropic taps into every layer
// of an overlapping canopy. Let the short axis keep the leaf detail
// at grazing angles, without exceeding 4:1 anisotropy.
fn sprig_mip(ux: vec2<f32>, uy: vec2<f32>) -> f32 {
    let footprint = max(abs(ux.x * uy.y - ux.y * uy.x), 0.25 * max(dot(ux, ux), dot(uy, uy)));
    return 0.5 * log2(max(1.0, footprint * (128.0 * 0.35) * (128.0 * 0.35)));
}

// Vigour and ripeness of one patch. Interpolate the two halves of the same
// four hashes. The blades and the filtered ground beneath see the same
// patch in metres, even across clump boundaries and changes of detail.
fn sward_patch(at: vec2<f32>) -> vec2<f32> {
    let p = vec2<f32>(0.87 * at.x + 0.35 * at.y, 0.63 * at.y - 0.39 * at.x);
    let i = bitcast<vec2<u32>>(vec2<i32>(floor(p)));
    let w = fract(p);
    let f = w * w * (3.0 - 2.0 * w);
    let x = 0x85EBCA6Bu;
    let y = 0x42B2AE35u;
    var h = vec4<u32>(i.x * x + i.y * y + 719u) + vec4<u32>(0u, x, y, x + y);
    h = (h ^ (h >> vec4<u32>(16u))) * 0x7FEB352Du;
    h = (h ^ (h >> vec4<u32>(15u))) * 0x846CA68Bu;
    h ^= h >> vec4<u32>(16u);
    let weights = vec4<f32>(1.0 - f.x, f.x, 1.0 - f.x, f.x) * vec4<f32>(1.0 - f.y, 1.0 - f.y, f.y, f.y);
    let stand = vec2<f32>(dot(weights, vec4<f32>(h & vec4<u32>(65535u))),
                          dot(weights, vec4<f32>(h >> vec4<u32>(16u)))) / 65535.0;
    // Broad clumps of new growth and older, straw-coloured tufts.
    return mix(stand, smoothstep(vec2<f32>(0.24, 0.31), vec2<f32>(0.76, 0.84), stand), 0.38);
}

// Only ground-cover blades carry a negative detail rank. Keep every root
// where it was planted and vary the standing length and bend above it.
// The shadow pass uses exactly the same displacement as the colour pass.
struct SwardBlade {
    // Change to the instance's up axis. Apply it to normals as well.
    bend: vec3<f32>,
    dry: f32,
    lift: f32,
    tip: f32,
}

fn sward_blade(p: vec3<f32>, normal: vec3<f32>, m0: vec4<f32>, m1: vec4<f32>, m2: vec4<f32>,
               rank: f32, height: f32, remaining: f32) -> SwardBlade {
    let at = vec2<f32>(m0.w + dot(m0.xz, p.xz), m2.w + dot(m2.xz, p.xz));
    let up = vec3<f32>(m0.y, m1.y, m2.y);
    let size = max(length(up), 0.001);
    let slope = smoothstep(0.0015, 0.043, 1.0 - up.y / size);
    let stand = sward_patch(at);
    // Taller clumps carry seed heads. The shorter shoots beneath them
    // bend with their neighbours, but keep the bearing of their own tuft.
    let stalk = smoothstep(0.061, 0.108, height / size);
    let rough = max(stalk, smoothstep(1.43, 2.16, size));
    let tip = smoothstep(0.010, 0.034 + 0.048 * stalk, p.y) * smoothstep(0.05, 0.47, size);
    // A bowed seed head does not twist separately at every spikelet.
    let phase = dot(p.xz, vec2<f32>(3.31, -2.17)) * (1.0 - 0.68 * stalk);
    let turn = vec2<f32>(m0.x, m2.x);
    // Decouple colour and bearing from fade order so the last few
    // standing clumps still have the same mix of young and dry blades.
    let shoot = fract(rank * 19.23 + dot(turn, vec2<f32>(2.13, 1.71)));
    let leaf = 1.0 - abs(2.0 * fract(phase + shoot) - 1.0);
    // Old blades fan out between the new shoots. A second, oblique
    // variation across the clump breaks up parallel rows of cut ends.
    let grain = dot(p.xz, vec2<f32>(2.37, 5.61)) * (1.0 - 0.84 * stalk);
    let age = 1.0 - abs(2.0 * fract(grain + 7.3 * shoot) - 1.0);
    let fan = turn * (leaf - 0.5) + vec2<f32>(-turn.y, turn.x) * (age - 0.5);
    let spread = (stand - 0.5) * (0.87 + 0.74 * rough) + (1.24 + 0.47 * rough) * fan;
    let tilt = tip * (spread * (0.77 + 0.38 * age + 0.31 * rough) + (0.73 * rough - 0.42) * up.xz / size);
    // A mower follows the fall of the ground. Keep the short grass tight
    // on an approach even where its bank is as steep as an uncut hill.
    let vigour = (0.10 + 0.44 * rough) * slope + (0.47 + 0.46 * rough) * (stand.x - 0.5) + 0.51 * (leaf - 0.5);
    let rise = max(-0.68, tip * (0.03 + 0.21 * rough + vigour - 0.16 * age) - 0.21 * dot(tilt, tilt));
    // At the transition let each shoot sink at a slightly different rate.
    // h + k*h*(1-h), |k| < 1, stays monotone with unchanged endpoints.
    let stagger = (1.0 - remaining) * (leaf - age) * (0.81 - 0.68 * stalk);
    // A folded leaf's normals diverge at the edges. Draw the edges of
    // longer uncut shoots together towards their tips by about 1 mm.
    let edge = vec3<f32>(dot(m0.xz, normal.xz), dot(m1.xz, normal.xz), dot(m2.xz, normal.xz));
    let taper = (0.022 + 0.04 * rough) * tip * (1.0 - stalk);
    let bend = (rise + stagger * (1.0 + rise)) * up + vec3<f32>(tilt.x, 0.0, tilt.y) * size - taper * edge;
    let ripe = smoothstep(0.35, 0.91, stand.y);
    let dry = tip * smoothstep(0.47 - 0.22 * ripe * rough, 0.97, age)
        * (0.12 + 0.17 * rough + 0.26 * stand.y + 0.48 * rough * ripe);
    // The authored blades already lighten towards their cut ends. Keep
    // that gradient and separate older, curling straw from bright growth.
    let lift = 0.98 + 0.04 * (1.0 - rough)
        + tip * (0.17 + 0.1 * ripe * rough + 0.32 * (stand.x - 0.5) + 0.11 * (leaf - 0.5));
    return SwardBlade(bend, dry, lift, tip);
}

// Leaves, blades and pebbles thin out as they get small on screen, and the ones that stay grow
// to cover the same area. `detail` is an instance's place in a random order, 0 to 1, and its
// diameter over the pixels below which this starts, negative for what may only double. The
// same rule as `scene::keep`, which leaves out whole runs before they get here. An instance
// shrinks away as its turn comes, so nothing pops.
fn detail_scale(detail: vec2<f32>, origin: vec3<f32>, eye: vec3<f32>, pixels: f32, plant_height: f32) -> vec3<f32> {
    if detail.x < 0.0 {
        // Only grass carries the end of its own transition in metres.
        // Keep roots stationary until the visible tips lie close to the
        // ground, then close the footprint so leaning blades never survive
        // as flat flakes. The same range applies in the shadow atlas.
        // Short-lived clumps stay upright a little longer to bridge
        // the hand-off to coarse blades. Stagger the start as well as the end.
        let start = 0.22 + 0.14 * (1.0 - smoothstep(8.5, 17.0, detail.y)) + 0.22 * fract(13.11 * detail.x);
        let tuft = 1.0 - smoothstep(start, 1.0, distance(origin, eye) / detail.y);
        let width = smoothstep(0.0, 0.14, tuft);
        return vec3<f32>(width, tuft, width);
    }
    if detail.y == 0.0 || pixels <= 0.0 {
        return vec3<f32>(1.0);
    }
    let scale = pixels / max(distance(origin, eye), 1e-3);
    let q = abs(detail.y) * scale;
    // A whole tuft can span several pixels when the blades themselves are subpixel.
    // Lay the tips into the ground over that range, preserving the root positions.
    var cover = 1.0;
    if detail.y < 0.0 && plant_height > 0.0 {
        cover = smoothstep(0.15, 1.2, plant_height * scale);
    }
    if q >= 1.0 {
        return vec3<f32>(1.0, cover, 1.0);
    }
    let share = max(q * q, select(0.04, 0.25, detail.y < 0.0));
    let fade = smoothstep(0.0, 1.0, (share * 1.12 - detail.x) / (share * 0.12));
    let width = inverseSqrt(share);
    // On the ground, replace the lost footprint without doubling the height of the
    // grass. Crown sprays can grow in all directions.
    let height = select(width, mix(1.0, width, 0.2), detail.y < 0.0);
    return fade * vec3<f32>(width, height * cover, width);
}
