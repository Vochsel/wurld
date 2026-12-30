// Same two chords as FilmRail::distance. All three draws (direct,
// reflected and light) keep the same roots through a moving shot.
fn segment_delta(at: vec3<f32>, a: vec4<f32>, b: vec4<f32>) -> vec3<f32> {
    let d = b.xyz - a.xyz;
    let relative = at - a.xyz;
    return relative - d * clamp(dot(relative, d) * a.w, 0.0, 1.0);
}

fn rail_eye(at: vec3<f32>, rail: array<vec4<f32>, 3>) -> vec3<f32> {
    let ab = segment_delta(at, rail[0], rail[1]);
    let bc = segment_delta(at, rail[1], rail[2]);
    return at - select(ab, bc, dot(bc, bc) < dot(ab, ab));
}
