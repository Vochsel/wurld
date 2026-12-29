// Depth of field of a thin lens: each pixel gathers over the disc it is blurred to, and
// takes from its neighbours only what their own blur would spread this far, so a sharp
// figure is not dragged over the soft distance behind it.

@group(1) @binding(0) var source: texture_2d<f32>;
@group(1) @binding(1) var scene_depth: texture_depth_2d;

fn blur_at(uv: vec2<f32>) -> f32 {
    let size = vec2<f32>(textureDimensions(scene_depth));
    let raw = textureLoad(scene_depth, vec2<i32>(clamp(uv, vec2<f32>(0.0), vec2<f32>(0.9999)) * size), 0);
    let depth = view_depth(max(raw, 1e-7));
    return min(abs(1.0 - frame.lens.x / depth) * frame.lens.y, frame.lens.z);
}

@fragment
fn fs_dof(in: ScreenOut) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(source));
    let here = blur_at(in.uv);
    let centre = textureSampleLevel(source, screen_sampler, in.uv, 0.0).rgb;
    if frame.lens.z < 0.5 {
        return vec4<f32>(centre, 1.0);
    }
    let count = i32(mix(16.0, 40.0, step(1.5, frame.proj.z)));
    let turn = dither(in.clip.xy) * 6.2831853;
    var sum = centre;
    var weight = 1.0;
    let reach = frame.lens.z;
    for (var i = 0; i < count; i++) {
        let f = sqrt((f32(i) + 0.5) / f32(count));
        let angle = turn + f32(i) * 2.3999632;
        let offset = vec2<f32>(cos(angle), sin(angle)) * (f * reach);
        let uv = in.uv + offset / size;
        let theirs = blur_at(uv);
        // A neighbour reaches here if its own disc is this wide, or it lies in this pixel's.
        let radius = f * reach;
        let w = clamp(max(theirs, min(here, theirs + 1.0)) - radius + 1.0, 0.0, 1.0);
        sum += textureSampleLevel(source, screen_sampler, uv, 0.0).rgb * w;
        weight += w;
    }
    return vec4<f32>(sum / weight, 1.0);
}
