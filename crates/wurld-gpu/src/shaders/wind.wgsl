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
    return select(0.0, k, height != 0.0 && k >= 2.0 && k <= 5.0 && magnitude >= k - 0.001 && magnitude <= k + 0.251);
}

fn sprig_coords(corner: f32) -> vec2<f32> {
    if corner == 0.0 { return vec2<f32>(-1.0); }
    let uv = array<vec2<f32>, 4>(vec2<f32>(0.5, 0.0), vec2<f32>(1.0, 0.5),
        vec2<f32>(0.5, 1.0), vec2<f32>(0.0, 0.5));
    return uv[u32(corner) - 2u];
}

fn sprig_resolution(ux: vec2<f32>, uy: vec2<f32>) -> f32 {
    // Use projected area. Using just the short axis turns oblique sprays
    // into long opaque triangles. Subpixel clusters keep the whole card.
    let span = max(abs(ux.x * uy.y - ux.y * uy.x), 0.14 * max(dot(ux, ux), dot(uy, uy)));
    return 1.0 - smoothstep(0.09, 0.59, span);
}

fn sprig_cover(uv: vec2<f32>, alpha: f32) -> f32 {
    // Thin out towards the tips of the branch. Radial falloff inside
    // the diamond keeps straight geometry edges out of the silhouette.
    let q = uv * 2.0 - 1.0;
    let edge = smoothstep(0.17, 0.78, dot(q, q));
    let cover = smoothstep(0.11, 0.96, alpha);
    return cover * (1.0 - 0.92 * edge);
}

// Leaves, blades and pebbles thin out as they get small on screen, and the ones that stay grow
// to cover the same area. `detail` is an instance's place in a random order, 0 to 1, and its
// diameter over the pixels below which this starts, negative for what may only double. The
// same rule as `scene::keep`, which leaves out whole runs before they get here. An instance
// shrinks away as its turn comes, so nothing pops.
fn detail_scale(detail: vec2<f32>, origin: vec3<f32>, eye: vec3<f32>, pixels: f32, plant_height: f32) -> vec3<f32> {
    if detail.x < 0.0 {
        // Only grass carries the end of its own transition in metres.
        // Lower the blades first, then close the footprint so that leaning
        // blades never survive as flat flakes. The same continuous range
        // applies in motion, at rest and in the shadow atlas.
        let tuft = 1.0 - smoothstep(0.26, 1.0, distance(origin, eye) / detail.y);
        let width = sqrt(tuft);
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
