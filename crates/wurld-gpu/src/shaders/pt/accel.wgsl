// Rays against the scene: a port of `wurld_render::accel`. Every object has
// trees over its triangles, curve segments, spheres and child instances;
// instances nest to eight levels and are followed with one explicit stack.

const MAX_DEPTH: u32 = 8u;
const STACK: u32 = 96u;
const KIND_TRIANGLE: u32 = 0u;
const KIND_SEGMENT: u32 = 1u;
const KIND_SPHERE: u32 = 2u;
const KIND_CHILD: u32 = 3u;
const INDEX_MASK: u32 = 0x07ffffffu;
const CHILD_ENTRY: u32 = 0x80000000u;

struct Hit {
    t: f32,
    object: u32,
    kind: u32,
    prim: u32,
    u: f32,
    v: f32,
    // Normal in the object's space, for curves and spheres.
    normal: vec3<f32>,
    depth: u32,
    // The child index taken at each level from the root.
    chain: array<u32, 8>,
}

fn hit_none(t_max: f32) -> Hit {
    var hit: Hit;
    hit.t = t_max;
    hit.object = NONE;
    hit.kind = KIND_TRIANGLE;
    hit.normal = vec3<f32>(0.0, 1.0, 0.0);
    hit.depth = 0u;
    return hit;
}

fn inverse_direction(d: vec3<f32>) -> vec3<f32> {
    let huge = vec3<f32>(1e20) * select(vec3<f32>(-1.0), vec3<f32>(1.0), d >= vec3<f32>(0.0));
    return select(1.0 / d, huge, abs(d) < vec3<f32>(1e-20));
}

// Where the ray enters a node's box, or BIG.
fn slab(node: u32, o: vec3<f32>, inv: vec3<f32>, t_max: f32) -> f32 {
    let q = BASE0.x + 2u * node;
    let t0 = (F(q).xyz - o) * inv;
    let t1 = (F(q + 1u).xyz - o) * inv;
    let near = max(max3(min(t0, t1)), 0.0);
    let far = min(min3(max(t0, t1)), t_max);
    if near <= far {
        return near;
    }
    return BIG;
}

fn material_alpha(material: u32, shadow: bool) -> f32 {
    let m = F(BASE2.w + MATERIAL_QUADS * material + 5u);
    return select(m.y, m.z, shadow);
}

// Where a ray crosses a triangle: (t, u, v), with t negative for a miss.
fn tri_cross(tri: vec4<u32>, velocities: u32, vertex_base: u32, o: vec3<f32>, d: vec3<f32>, t_max: f32, time: f32) -> vec3<f32> {
    var p0 = F(BASE0.w + tri.x).xyz;
    var p1 = F(BASE0.w + tri.y).xyz;
    var p2 = F(BASE0.w + tri.z).xyz;
    if velocities != NONE {
        let b = BASE1.x + velocities - vertex_base;
        p0 += F(b + tri.x).xyz * time;
        p1 += F(b + tri.y).xyz * time;
        p2 += F(b + tri.z).xyz * time;
    }
    let miss = vec3<f32>(-1.0);
    let e1 = p1 - p0;
    let e2 = p2 - p0;
    let pv = cross(d, e2);
    // Triangles overlap by a hair, so a ray along a shared edge cannot slip between them.
    let edge = 2e-6;
    let det = dot(e1, pv);
    if abs(det) < 1e-30 {
        return miss;
    }
    let inv_det = 1.0 / det;
    let tv = o - p0;
    let u = dot(tv, pv) * inv_det;
    if !(u >= -edge && u <= 1.0 + edge) {
        return miss;
    }
    let qv = cross(tv, e1);
    let v = dot(d, qv) * inv_det;
    if !(v >= -edge && u + v <= 1.0 + edge) {
        return miss;
    }
    let t = dot(e2, qv) * inv_det;
    if t > 0.0 && t < t_max {
        return vec3<f32>(t, u, v);
    }
    return miss;
}

// Ray against a cone with rounded ends (after Inigo Quilez). `rd` is unit.
// Returns the normal and the distance in `w`; the distance is BIG for a miss.
fn round_cone(ro: vec3<f32>, rd: vec3<f32>, pa: vec3<f32>, pb: vec3<f32>, ra: f32, rb: f32) -> vec4<f32> {
    let ba = pb - pa;
    let oa = ro - pa;
    let ob = ro - pb;
    let rr = ra - rb;
    let m0 = dot(ba, ba);
    let m1 = dot(ba, oa);
    let m2 = dot(ba, rd);
    let m3 = dot(rd, oa);
    let m5 = dot(oa, oa);
    let m6 = dot(ob, rd);
    let m7 = dot(ob, ob);
    let d2 = m0 - rr * rr;
    if d2 > 0.0 {
        let k2 = d2 - m2 * m2;
        let k1 = d2 * m3 - m1 * m2 + m2 * rr * ra;
        let k0 = d2 * m5 - m1 * m1 + m1 * rr * ra * 2.0 - m0 * ra * ra;
        let h = k1 * k1 - k0 * k2;
        if h < 0.0 {
            return vec4<f32>(0.0, 1.0, 0.0, BIG);
        }
        if abs(k2) > 1e-12 {
            let t = (-sqrt(h) - k1) / k2;
            let y = m1 - ra * rr + t * m2;
            if y > 0.0 && y < d2 {
                return vec4<f32>(normalize_or(d2 * (oa + t * rd) - ba * y, vec3<f32>(0.0, 1.0, 0.0)), t);
            }
        }
    }
    let h1 = m3 * m3 - m5 + ra * ra;
    let h2 = m6 * m6 - m7 + rb * rb;
    var best = vec4<f32>(0.0, 1.0, 0.0, BIG);
    if h1 > 0.0 {
        let t = -m3 - sqrt(h1);
        best = vec4<f32>((oa + t * rd) / ra, t);
    }
    if h2 > 0.0 {
        let t = -m6 - sqrt(h2);
        if t < best.w {
            best = vec4<f32>((ob + t * rd) / rb, t);
        }
    }
    return best;
}

// Three floats of a column, by the index of the first word.
fn W3(i: u32) -> vec3<f32> {
    return vec3<f32>(Wf(i), Wf(i + 1u), Wf(i + 2u));
}

// A vertex normal, from the 32 bits `pack::octahedral` makes of it.
fn octahedral(bits: u32) -> vec3<f32> {
    let p = (vec2<f32>(f32(bits & 0xffffu), f32(bits >> 16u)) - 32767.0) / 32767.0;
    var n = vec3<f32>(p, 1.0 - abs(p.x) - abs(p.y));
    let t = max(-n.z, 0.0);
    n.x += select(t, -t, n.x >= 0.0);
    n.y += select(t, -t, n.y >= 0.0);
    return normalize(n);
}

fn rows_point(q: u32, p: vec3<f32>) -> vec3<f32> {
    let r0 = F(q);
    let r1 = F(q + 1u);
    let r2 = F(q + 2u);
    return vec3<f32>(dot(r0.xyz, p) + r0.w, dot(r1.xyz, p) + r1.w, dot(r2.xyz, p) + r2.w);
}

fn rows_vector(q: u32, v: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(F(q).xyz, v), dot(F(q + 1u).xyz, v), dot(F(q + 2u).xyz, v));
}

// The lin part of a transform stored as rows.
fn rows_matrix(q: u32) -> mat3x3<f32> {
    return transpose(mat3x3<f32>(F(q).xyz, F(q + 1u).xyz, F(q + 2u).xyz));
}

fn rows_translation(q: u32) -> vec3<f32> {
    return vec3<f32>(F(q).w, F(q + 1u).w, F(q + 2u).w);
}

// The nearest hit of `root` along the ray before `hit.t`. With `any`, stops at the first
// hit found. `time` is seconds from the frame time and `seed` decides cut-outs.
fn intersect(root: u32, o: vec3<f32>, d: vec3<f32>, time: f32, seed: u32, any: bool, hit: ptr<function, Hit>) -> bool {
    var level_o: array<vec3<f32>, 9>;
    var level_d: array<vec3<f32>, 9>;
    var level_object: array<u32, 9>;
    var chain: array<u32, 8>;
    var stack_node: array<u32, STACK>;
    var stack_t: array<f32, STACK>;
    var top = 0u;
    var found = false;
    var level = 0u;
    var ro = o;
    var rd = d;
    var inv = inverse_direction(d);
    var object = root;
    level_o[0] = o;
    level_d[0] = d;
    level_object[0] = root;
    var o1: vec4<u32>;
    var o2: vec4<u32>;
    var o3: vec4<u32>;
    var o4: vec4<u32>;
    var expand = true;
    var load = true;
    loop {
        if load {
            load = false;
            let q = BASE2.z + OBJECT_QUADS * object;
            o1 = Q(q + 1u);
            o2 = Q(q + 2u);
            o3 = Q(q + 3u);
            o4 = Q(q + 4u);
        }
        if expand {
            // Enter the object: its trees are searched triangles first, as on the CPU.
            expand = false;
            let roots = Q(BASE2.z + OBJECT_QUADS * object);
            for (var k = 4u; k > 0u; k--) {
                let node = roots[k - 1u];
                if node == NONE || (k == 4u && level >= MAX_DEPTH) {
                    continue;
                }
                let t = slab(node, ro, inv, (*hit).t);
                if t != BIG && top < STACK {
                    stack_node[top] = node | (level << 27u);
                    stack_t[top] = t;
                    top++;
                }
            }
        }
        // Pop until something is still within reach.
        var entry = 0u;
        var entered = 0.0;
        loop {
            if top == 0u {
                return found;
            }
            top--;
            entry = stack_node[top];
            entered = stack_t[top];
            if entered <= (*hit).t {
                break;
            }
        }
        let entry_level = (entry >> 27u) & 15u;
        if entry_level != level {
            level = entry_level;
            ro = level_o[level];
            rd = level_d[level];
            inv = inverse_direction(rd);
            object = level_object[level];
            let q = BASE2.z + OBJECT_QUADS * object;
            o1 = Q(q + 1u);
            o2 = Q(q + 2u);
            o3 = Q(q + 3u);
            o4 = Q(q + 4u);
        }
        if (entry & CHILD_ENTRY) != 0u {
            // Step into an instance: the parent's ray in the instance's space at `time`.
            let index = entry & INDEX_MASK;
            let c = BASE2.x + CHILD_QUADS * (o2.x + index);
            let c6 = Q(c + 6u);
            var lo = ro;
            var ld = rd;
            if (c6.w & 4u) != 0u && time != 0.0 {
                let m = BASE2.y + MOTION_QUADS * Q(c + 7u).w;
                let velocity = F(m).xyz;
                let spin = F(m + 1u).xyz;
                lo -= velocity * time;
                if !is_zero(spin) {
                    let pivot = rows_translation(c + 3u);
                    lo = pivot + rotate(lo - pivot, spin * -time);
                    ld = rotate(ld, spin * -time);
                }
            }
            chain[level] = index;
            level += 1u;
            ro = rows_point(c, lo);
            rd = rows_vector(c, ld);
            inv = inverse_direction(rd);
            object = c6.x;
            level_o[level] = ro;
            level_d[level] = rd;
            level_object[level] = object;
            expand = true;
            load = true;
            continue;
        }
        var current = entry & INDEX_MASK;
        loop {
            let q = BASE0.x + 2u * current;
            let first = Q(q).w;
            let packed = Q(q + 1u).w;
            if packed == 0u {
                let ta = slab(first, ro, inv, (*hit).t);
                let tb = slab(first + 1u, ro, inv, (*hit).t);
                if min(ta, tb) == BIG {
                    break;
                }
                var near = first;
                var far = first + 1u;
                var t_far = tb;
                if tb < ta {
                    near = first + 1u;
                    far = first;
                    t_far = ta;
                }
                if t_far != BIG && top < STACK {
                    stack_node[top] = far | (level << 27u);
                    stack_t[top] = t_far;
                    top++;
                }
                entered = min(ta, tb);
                current = near;
                continue;
            }
            let kind = packed >> 29u;
            let count = packed & 0x1fffffffu;
            for (var k = 0u; k < count; k++) {
                let item = W(BASE0.y + first + k);
                if kind == KIND_TRIANGLE {
                    let tri = Q(BASE0.z + o1.x + item);
                    let c = tri_cross(tri, o3.y, o1.y, ro, rd, (*hit).t, time);
                    if c.x < 0.0 {
                        continue;
                    }
                    if (o2.y & 1u) != 0u {
                        let alpha = material_alpha(tri.w, any);
                        if alpha < 1.0 && unit_f32(combine(combine(seed, item), object)) >= alpha {
                            continue;
                        }
                    }
                    (*hit).t = c.x;
                    (*hit).object = object;
                    (*hit).kind = KIND_TRIANGLE;
                    (*hit).prim = item;
                    (*hit).u = c.y;
                    (*hit).v = c.z;
                    (*hit).normal = vec3<f32>(0.0);
                    (*hit).chain = chain;
                    (*hit).depth = level;
                    found = true;
                    if any {
                        return true;
                    }
                } else if kind == KIND_SEGMENT {
                    // These tests want a unit direction.
                    let scale = length(rd);
                    let s = BASE1.z + SEGMENT_QUADS * (o1.z + item);
                    let sa = F(s);
                    let sb = F(s + 1u);
                    var a = sa.xyz;
                    var b = sb.xyz;
                    if (o2.y & 2u) != 0u {
                        let v = BASE1.x + o4.y + 2u * item;
                        a += F(v).xyz * time;
                        b += F(v + 1u).xyz * time;
                    }
                    let c = round_cone(ro, rd / scale, a, b, sa.w, sb.w);
                    if c.w == BIG {
                        continue;
                    }
                    let t = c.w / scale;
                    if t > 0.0 && t < (*hit).t {
                        (*hit).t = t;
                        (*hit).object = object;
                        (*hit).kind = KIND_SEGMENT;
                        (*hit).prim = item;
                        (*hit).u = 0.0;
                        (*hit).v = 0.0;
                        (*hit).normal = c.xyz;
                        (*hit).chain = chain;
                        (*hit).depth = level;
                        found = true;
                        if any {
                            return true;
                        }
                    }
                } else if kind == KIND_SPHERE {
                    let scale = length(rd);
                    let unit = rd / scale;
                    let s = BASE1.w + SPHERE_QUADS * (o1.w + item);
                    let centre = F(s);
                    let oc = ro - (centre.xyz + F(s + 1u).xyz * time);
                    let b = dot(oc, unit);
                    let h2 = b * b - (dot(oc, oc) - centre.w * centre.w);
                    if h2 < 0.0 {
                        continue;
                    }
                    let h = sqrt(h2);
                    // The far side counts when the ray starts inside.
                    var t = -b - h;
                    if t / scale <= 0.0 {
                        t = -b + h;
                    }
                    let tl = t / scale;
                    if tl > 0.0 && tl < (*hit).t {
                        (*hit).t = tl;
                        (*hit).object = object;
                        (*hit).kind = KIND_SPHERE;
                        (*hit).prim = item;
                        (*hit).u = 0.0;
                        (*hit).v = 0.0;
                        (*hit).normal = (oc + unit * t) / centre.w;
                        (*hit).chain = chain;
                        (*hit).depth = level;
                        found = true;
                        if any {
                            return true;
                        }
                    }
                } else if top < STACK {
                    // An instance: searched when it comes off the stack, one at a time.
                    stack_node[top] = CHILD_ENTRY | (level << 27u) | item;
                    stack_t[top] = entered;
                    top++;
                }
            }
            break;
        }
    }
    return found;
}

// Where a ray that starts under the surface of a solid comes out: the nearest triangle of
// the same material in the same placement as `start`. Returns whether there is one, in `out`.
fn inside(root: u32, start: Hit, material: u32, o0: vec3<f32>, d0: vec3<f32>, t_max: f32, time: f32, out: ptr<function, Hit>) -> bool {
    var object = root;
    var o = o0;
    var d = d0;
    for (var level = 0u; level < start.depth; level++) {
        let c = BASE2.x + CHILD_QUADS * (Q(BASE2.z + OBJECT_QUADS * object + 2u).x + start.chain[level]);
        let c6 = Q(c + 6u);
        if (c6.w & 4u) != 0u {
            o -= F(BASE2.y + MOTION_QUADS * Q(c + 7u).w).xyz * time;
        }
        o = rows_point(c, o);
        d = rows_vector(c, d);
        object = c6.x;
    }
    let q = BASE2.z + OBJECT_QUADS * object;
    let o1 = Q(q + 1u);
    let o3 = Q(q + 3u);
    let solid_root = Q(q + 2u).w;
    let solid_base = Q(q + 4u).x;
    if solid_root == NONE {
        return false;
    }
    let inv = inverse_direction(d);
    var limit = t_max;
    var found = false;
    var stack: array<u32, 48>;
    var top = 0u;
    if slab(solid_root, o, inv, limit) == BIG {
        return false;
    }
    var current = solid_root;
    loop {
        let n = BASE0.x + 2u * current;
        let first = Q(n).w;
        let packed = Q(n + 1u).w;
        var descend = false;
        if packed == 0u {
            let ta = slab(first, o, inv, limit);
            let tb = slab(first + 1u, o, inv, limit);
            if min(ta, tb) != BIG {
                var near = first;
                var far = first + 1u;
                if tb < ta {
                    near = first + 1u;
                    far = first;
                }
                if max(ta, tb) != BIG && top < 48u {
                    stack[top] = far;
                    top++;
                }
                current = near;
                descend = true;
            }
        } else {
            let count = packed & 0x1fffffffu;
            for (var k = 0u; k < count; k++) {
                let tri_index = W(BASE1.y + solid_base + W(BASE0.y + first + k));
                let tri = Q(BASE0.z + o1.x + tri_index);
                if tri.w != material {
                    continue;
                }
                let c = tri_cross(tri, o3.y, o1.y, o, d, limit, time);
                if c.x >= 0.0 {
                    limit = c.x;
                    *out = start;
                    (*out).t = c.x;
                    (*out).prim = tri_index;
                    (*out).u = c.y;
                    (*out).v = c.z;
                    found = true;
                }
            }
        }
        if !descend {
            if top == 0u {
                break;
            }
            top--;
            current = stack[top];
        }
    }
    return found;
}

// What the shading code needs to know about a hit.
struct Surface {
    position: vec3<f32>,
    // Where rays leaving the surface should start: the hit point lifted onto the smooth
    // surface the vertex normals describe, so coarse meshes do not show facets in shadow.
    smooth_position: vec3<f32>,
    object_position: vec3<f32>,
    // Geometric and shading normals in world space, as built (not flipped).
    geometric_normal: vec3<f32>,
    normal: vec3<f32>,
    color: vec3<f32>,
    material: u32,
    id: i32,
    velocity: vec3<f32>,
    // World-to-object rotation and scale, for bump mapping in object space.
    to_object: mat3x3<f32>,
    curve: bool,
    along: vec3<f32>,
    radius: f32,
}

// Everything about a hit in world space. `d` is the world ray direction.
fn surface(root: u32, hit: Hit, o: vec3<f32>, d: vec3<f32>, time: f32) -> Surface {
    var lin = mat3x3<f32>(1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0);
    var to_object = lin;
    var tint = vec3<f32>(1.0);
    var id = 0;
    var velocity = vec3<f32>(0.0);
    var object = root;
    let position = o + d * hit.t;
    // The hit in the space of the level being walked.
    var p = position;
    for (var level = 0u; level < hit.depth; level++) {
        let c = BASE2.x + CHILD_QUADS * (Q(BASE2.z + OBJECT_QUADS * object + 2u).x + hit.chain[level]);
        let c6 = Q(c + 6u);
        let c7 = Q(c + 7u);
        if level == 0u {
            // Without an `id` attribute, things are told apart by which top-level instance they are in.
            id = 1 + bitcast<i32>(c6.y);
        }
        // A child's motion is in its parent's space.
        if (c6.w & 4u) != 0u {
            let m = BASE2.y + MOTION_QUADS * c7.w;
            let own_velocity = F(m).xyz;
            let spin = F(m + 1u).xyz;
            let pivot = rows_translation(c + 3u);
            var own = own_velocity;
            p -= own_velocity * time;
            if !is_zero(spin) {
                own += cross(spin, (p + own_velocity * time) - (pivot + own_velocity * time));
                let w = spin * time;
                let turn = mat3x3<f32>(rotate(vec3<f32>(1.0, 0.0, 0.0), w), rotate(vec3<f32>(0.0, 1.0, 0.0), w), rotate(vec3<f32>(0.0, 0.0, 1.0), w));
                p = pivot + rotate(p - pivot, -w);
                velocity += lin * own;
                lin = lin * turn;
                to_object = transpose(turn) * to_object;
            } else {
                velocity += lin * own;
            }
        }
        p = rows_point(c, p);
        lin = lin * rows_matrix(c + 3u);
        to_object = rows_matrix(c) * to_object;
        if (c6.w & 1u) != 0u {
            tint *= bitcast<vec4<f32>>(c7).xyz;
        }
        if (c6.w & 2u) != 0u {
            id = bitcast<i32>(c6.z);
        }
        object = c6.x;
    }
    let q = BASE2.z + OBJECT_QUADS * object;
    let o1 = Q(q + 1u);
    let o2 = Q(q + 2u);
    let o3 = Q(q + 3u);
    var s: Surface;
    s.position = position;
    s.to_object = to_object;
    s.curve = false;
    s.along = vec3<f32>(0.0, 1.0, 0.0);
    s.radius = 0.0;
    let up = vec3<f32>(0.0, 1.0, 0.0);
    if hit.kind == KIND_TRIANGLE {
        let tri = Q(BASE0.z + o1.x + hit.prim);
        let w = 1.0 - hit.u - hit.v;
        let a0 = F(BASE0.w + tri.x);
        let a1 = F(BASE0.w + tri.y);
        let a2 = F(BASE0.w + tri.z);
        var p0 = a0.xyz;
        var p1 = a1.xyz;
        var p2 = a2.xyz;
        let n0 = octahedral(Q(BASE0.w + tri.x).w);
        let n1 = octahedral(Q(BASE0.w + tri.y).w);
        let n2 = octahedral(Q(BASE0.w + tri.z).w);
        let local = tri.xyz - vec3<u32>(o1.y);
        if o3.y != NONE {
            let b = BASE1.x + o3.y;
            let v0 = F(b + local.x).xyz;
            let v1 = F(b + local.y).xyz;
            let v2 = F(b + local.z).xyz;
            velocity += lin * (v0 * w + v1 * hit.u + v2 * hit.v);
            p0 += v0 * time;
            p1 += v1 * time;
            p2 += v2 * time;
        }
        let geometric = normalize_or(cross(p1 - p0, p2 - p0) * to_object, up);
        let shading = normalize_or((n0 * w + n1 * hit.u + n2 * hit.v) * to_object, up);
        // Hanika 2021: push the point onto each vertex's tangent plane, then blend.
        let at = p0 * w + p1 * hit.u + p2 * hit.v;
        let d0 = at - p0;
        let d1 = at - p1;
        let d2 = at - p2;
        let lifted = (d0 - n0 * min(dot(d0, n0), 0.0)) * w + (d1 - n1 * min(dot(d1, n1), 0.0)) * hit.u + (d2 - n2 * min(dot(d2, n2), 0.0)) * hit.v;
        s.smooth_position = position + lin * lifted;
        if o3.z != NONE {
            let b = BASE1.y + o3.z;
            s.object_position = W3(b + 3u * local.x) * w + W3(b + 3u * local.y) * hit.u + W3(b + 3u * local.z) * hit.v;
        } else {
            s.object_position = a0.xyz * w + a1.xyz * hit.u + a2.xyz * hit.v;
        }
        s.geometric_normal = geometric;
        // A shading normal on the wrong side of the face (bad input) falls back to the face.
        s.normal = select(geometric, shading, dot(shading, geometric) > 0.0);
        s.color = tint;
        if o3.x != NONE {
            let b = BASE1.y + o3.x;
            s.color = tint * (W3(b + 3u * local.x) * w + W3(b + 3u * local.y) * hit.u + W3(b + 3u * local.z) * hit.v);
        }
        s.material = tri.w;
        s.id = id;
        if o3.w != NONE {
            let own = W(BASE1.y + o3.w + hit.prim);
            if own != NO_ID {
                s.id = bitcast<i32>(own);
            }
        }
        s.velocity = velocity;
    } else {
        let normal = normalize_or(hit.normal * to_object, up);
        var own = vec3<f32>(0.0);
        if hit.kind == KIND_SEGMENT {
            let b = BASE1.z + SEGMENT_QUADS * (o1.z + hit.prim);
            let sa = F(b);
            let sb = F(b + 1u);
            var va = vec3<f32>(0.0);
            var vb = vec3<f32>(0.0);
            if (o2.y & 2u) != 0u {
                let v = BASE1.x + Q(q + 4u).y + 2u * hit.prim;
                va = F(v).xyz;
                vb = F(v + 1u).xyz;
            }
            let axis = sb.xyz + vb * time - sa.xyz - va * time;
            let along = lin * axis;
            let stretch = length(along) / max(length(axis), 1e-12);
            s.curve = true;
            s.along = normalize_or(along, up);
            s.radius = 0.5 * (sa.w + sb.w) * stretch;
            s.color = tint * F(b + 2u).xyz;
            s.material = Q(b + 2u).w;
            own = (va + vb) * 0.5;
        } else {
            let b = BASE1.w + SPHERE_QUADS * (o1.w + hit.prim);
            s.color = tint * F(b + 2u).xyz;
            s.material = o2.z;
            own = F(b + 1u).xyz;
        }
        s.smooth_position = position;
        s.object_position = p;
        s.geometric_normal = normal;
        s.normal = normal;
        s.id = id;
        s.velocity = velocity + lin * own;
    }
    return s;
}
