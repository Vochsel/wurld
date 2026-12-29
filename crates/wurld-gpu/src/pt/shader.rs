//! Puts the path tracer's shader together: constants generated from
//! `wurld_render::pack`, the accessor for a heap split over `pages` storage
//! buffers, and the WGSL files.

use super::MATERIAL_QUADS;
use std::fmt::Write;
use wurld_render::pack;

/// The whole shader for a heap of `pages` buffers of `2^shift` quads each.
pub fn source(pages: usize, shift: u32) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "const SLOT_COUNT: u32 = {}u;", pack::SLOT_NAMES.len());
    for (i, name) in pack::SLOT_NAMES.iter().enumerate() {
        let _ = writeln!(s, "const S_{name}: u32 = {i}u;");
    }
    for (name, value) in [
        ("OBJECT_QUADS", pack::OBJECT_QUADS),
        ("CHILD_QUADS", pack::CHILD_QUADS),
        ("MOTION_QUADS", pack::MOTION_QUADS),
        ("SEGMENT_QUADS", pack::SEGMENT_QUADS),
        ("SPHERE_QUADS", pack::SPHERE_QUADS),
        ("LIGHT_QUADS", pack::LIGHT_QUADS),
        ("WATER_QUADS", pack::WATER_QUADS),
        ("VOLUME_QUADS", pack::VOLUME_QUADS),
        ("MATERIAL_QUADS", MATERIAL_QUADS),
    ] {
        let _ = writeln!(s, "const {name}: u32 = {value}u;");
    }
    for page in 0..pages {
        let _ = writeln!(
            s,
            "@group(0) @binding({}) var<storage, read> heap{page}: array<vec4<u32>>;",
            page + 2
        );
    }
    s.push_str("// One quad of the scene, by its index.\nfn Q(i: u32) -> vec4<u32> {\n");
    if pages == 1 {
        s.push_str("    return heap0[i];\n");
    } else {
        let _ = writeln!(
            s,
            "    let at = i & {}u;\n    switch i >> {shift}u {{",
            (1u32 << shift) - 1
        );
        for page in 0..pages - 1 {
            let _ = writeln!(s, "        case {page}u {{ return heap{page}[at]; }}");
        }
        let _ = writeln!(s, "        default {{ return heap{}[at]; }}\n    }}", pages - 1);
    }
    s.push_str("}\n");
    // Where the sections of the heap start, read once per invocation.
    for i in 0..4 {
        let _ = writeln!(s, "var<private> BASE{i}: vec4<u32>;");
    }
    s.push_str("fn load_bases() {\n");
    for i in 0..4 {
        let _ = writeln!(s, "    BASE{i} = G.v[S_BASE{i}];");
    }
    s.push_str("}\n");
    for part in [
        include_str!("../shaders/noise.wgsl"),
        include_str!("../shaders/pt/common.wgsl"),
        include_str!("../shaders/pt/accel.wgsl"),
        include_str!("../shaders/pt/shade.wgsl"),
        include_str!("../shaders/pt/media.wgsl"),
        include_str!("../shaders/pt/trace.wgsl"),
    ] {
        s.push_str(part);
        s.push('\n');
    }
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_shader_is_valid_wgsl() {
        use wgpu::naga;
        for pages in [1, 3] {
            let source = super::source(pages, 12);
            let module =
                naga::front::wgsl::parse_str(&source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
            let mut validator =
                naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty());
            validator
                .validate(&module)
                .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        }
    }

    #[test]
    fn splits_the_heap_over_pages() {
        let one = super::source(1, 20);
        assert!(one.contains("return heap0[i];") && !one.contains("heap1"));
        let three = super::source(3, 10);
        assert!(three.contains("switch i >> 10u") && three.contains("default { return heap2[at]; }"));
        assert!(three.contains("const S_FRAME: u32 = 0u;"));
    }
}
