// Lays occlusion, clouds and sunlit air over the opaque scene in one blended draw:
// the result is what was there times alpha, plus colour.

@group(1) @binding(0) var ao_map: texture_2d<f32>;
@group(1) @binding(1) var cloud_map_near: texture_2d<f32>;
@group(1) @binding(2) var shaft_map: texture_2d<f32>;
@group(1) @binding(3) var scene_depth: texture_depth_2d;

@fragment
fn fs_composite(in: ScreenOut) -> @location(0) vec4<f32> {
    let raw = textureLoad(scene_depth, vec2<i32>(in.clip.xy), 0);
    var keep = textureLoad(ao_map, vec2<i32>(in.clip.xy), 0).r;
    var add = vec3<f32>(0.0);
    if raw <= 0.0 && frame.cloud_field.w > 0.5 {
        // Sky: the marched clouds lie over it.
        let cloud = textureSampleLevel(cloud_map_near, screen_sampler, in.uv, 0.0);
        add = cloud.rgb;
        keep = cloud.a;
    }
    add += textureSampleLevel(shaft_map, screen_sampler, in.uv, 0.0).rgb;
    return vec4<f32>(add, keep);
}
