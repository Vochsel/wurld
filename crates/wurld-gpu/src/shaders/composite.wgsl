// Lays occlusion, clouds and sunlit air over the opaque scene in one blended draw:
// the result is what was there times alpha, plus colour.

@group(1) @binding(0) var ao_map: texture_2d<f32>;
@group(1) @binding(1) var cloud_map_near: texture_2d<f32>;
@group(1) @binding(2) var shaft_map: texture_2d<f32>;
@group(1) @binding(3) var scene_depth: texture_depth_2d;

@fragment
fn fs_composite(in: ScreenOut) -> @location(0) vec4<f32> {
    let at = vec2<i32>(in.clip.xy);
    let raw = textureLoad(scene_depth, at, 0);
    let keep = textureLoad(ao_map, at, 0).r;
    let clouds = raw <= 0.0 && frame.cloud_field.w > 0.5;
    if !clouds && (frame.fog.x <= 0.0 || frame.sun_color.w < 0.5) {
        return vec4<f32>(0.0, 0.0, 0.0, keep);
    }

    // Half-resolution air samples sit at even-numbered full-resolution
    // pixels. Most of the image is continuous and can use the hardware
    // filter. The fourth channel carries the depth without a second read.
    let size = vec2<i32>(textureDimensions(shaft_map));
    let grid = 0.5 * vec2<f32>(at);
    let uv = (grid + 0.5) / vec2<f32>(size);
    let shaft = textureSampleLevel(shaft_map, screen_sampler, uv, 0.0);
    let z = sqrt(raw);
    if abs(shaft.a - z) <= 0.025 * z {
        if clouds {
            let cloud = textureSampleLevel(cloud_map_near, screen_sampler, uv, 0.0);
            return vec4<f32>(cloud.rgb + shaft.rgb, cloud.a);
        }
        return vec4<f32>(shaft.rgb, keep);
    }

    // On silhouettes, use only samples near the receiving surface.
    // Otherwise a gap through a sunlit crown spills light over the leaves
    // and the background sky picks up dark lines from branches in front.
    let f = fract(grid);
    var sum = vec4<f32>(0.0);
    var weight = 0.0;
    for (var i = 0; i < 4; i++) {
        let offset = vec2<i32>(i % 2, i / 2);
        let q = min(at / 2 + offset, size - 1);
        let s = textureLoad(shaft_map, q, 0);
        let b = 1.0 - abs(vec2<f32>(offset) - f);
        let gap = abs(s.a - z) / max(z, 1e-6);
        let w = b.x * b.y * (1.0 - smoothstep(0.025, 0.18, gap));
        var layer = vec4<f32>(0.0, 0.0, 0.0, keep);
        if clouds {
            layer = textureLoad(cloud_map_near, q, 0);
        }
        sum += (layer + vec4<f32>(s.rgb, 0.0)) * w;
        weight += w;
    }
    // A subpixel twig may have no matching tap. Its own fog and occlusion
    // are already evaluated at full resolution.
    let missing = max(0.05 - weight, 0.0);
    return (sum + vec4<f32>(0.0, 0.0, 0.0, keep * missing)) / (weight + missing);
}
