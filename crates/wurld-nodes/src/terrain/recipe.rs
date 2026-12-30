//! Outputs of a landscape recipe (web/scripts/sync-teven.mjs). All binary
//! scalars are little-endian. Coordinates are already in WURLD metres. Keep
//! authored heights even when the terrain mesh later changes resolution.

use super::{MAX_CELLS, set_layer};
use crate::util::archive::{take, word};
use wurld_core::field::Grid;
use wurld_core::math::{cos, sin};
use wurld_core::{Field, Geometry, HeightField, Vec3, Vec4, names};
use wurld_graph::{CookError, NodeDef, ParamDef, Registry, ValueType};
use wurld_io::deflate::zlib_decompress;

mod structures;

fn number(src: &mut &[u8]) -> Result<f32, CookError> {
    let value = f32::from_bits(word(src)?);
    if !value.is_finite() {
        return Err("non-finite landscape coordinate".into());
    }
    Ok(value)
}

fn vector(src: &mut &[u8]) -> Result<Vec3, CookError> {
    Ok(Vec3::new(number(src)?, number(src)?, number(src)?))
}

fn grade(bytes: &[u8]) -> Result<HeightField, CookError> {
    const LAYERS: [&str; 15] = [
        "fairway", "semi", "road", "path", "tee", "green", "collar", "bunker", "pond", "mud", "bed", "lawn", "mow_x",
        "mow_z", "canopy",
    ];
    let mut src = bytes.strip_prefix(b"WGD1").ok_or("expected a WGD1 terrain")?;
    let size = word(&mut src)?;
    let span = number(&mut src)?;
    if !(1..=8192).contains(&size) || span <= 0.0 {
        return Err("invalid survey grid".into());
    }
    let grid = Grid::square(span, size);
    let count = grid.len();
    let data = zlib_decompress(src)?;
    if count > MAX_CELLS || data.len() != (4 + LAYERS.len()) * count {
        return Err("incorrect survey layer sizes".into());
    }
    let mut pixels = data.as_slice();
    let heights = (0..count).map(|_| number(&mut pixels)).collect::<Result<Vec<_>, _>>()?;
    let mut terrain = HeightField::from_height(Field::from_data(grid, heights).ok_or("invalid terrain heights")?);
    for name in LAYERS {
        let layer = take(&mut pixels, count)?
            .iter()
            .map(|&n| match name {
                "canopy" => n as f32 * 0.2,
                "mow_x" | "mow_z" => n as f32 / 127.5 - 1.0,
                _ => n as f32 / 255.0,
            })
            .collect();
        set_layer(&mut terrain, name, layer)?;
    }
    Ok(terrain)
}

fn planting(bytes: &[u8]) -> Result<Geometry, CookError> {
    let mut src = bytes.strip_prefix(b"WSP1").ok_or("expected a WSP1 planting")?;
    let count = word(&mut src)? as usize;
    if count > 20_000_000 || src.len() != count * 32 {
        return Err("incorrect planting record count".into());
    }
    let mut positions = Vec::with_capacity(count);
    let mut rotations = Vec::with_capacity(count);
    let mut heights = Vec::with_capacity(count);
    let mut widths = Vec::with_capacity(count);
    let mut tints = Vec::with_capacity(count);
    let mut variants = Vec::with_capacity(count);
    for _ in 0..count {
        positions.push(vector(&mut src)?);
        let scale = number(&mut src)?;
        let angle = 0.5 * number(&mut src)?;
        let width = number(&mut src)?;
        let hue = number(&mut src)?;
        let form = i32::try_from(word(&mut src)?)?;
        if scale <= 0.0 || width <= 0.0 {
            return Err("invalid planting scale".into());
        }
        heights.push(scale);
        widths.push(Vec3::new(width, 1.0, width));
        rotations.push(Vec4::new(0.0, sin(angle), 0.0, cos(angle)));
        // Match castOfTree() in the browser. Sprigs already carry their
        // local pigments and the variation between high and low shoots.
        tints.push(Vec3::new(0.804, 0.837, 1.049).lerp(Vec3::new(1.296, 1.134, 0.951), hue));
        variants.push(form);
    }
    let mut geo = Geometry::from_points(positions);
    let points = geo.points_mut();
    points.set(names::PSCALE, heights)?;
    points.set(names::SCALE, widths)?;
    points.set(names::ORIENT, rotations)?;
    points.set(names::CD, tints)?;
    points.set(names::VARIANT, variants)?;
    points.set(names::ID, (0..count as i32).collect())?;
    Ok(geo)
}

fn channels(bytes: &[u8], main: bool) -> Result<Geometry, CookError> {
    let mut src = bytes.strip_prefix(b"WCH1").ok_or("expected WCH1 watercourses")?;
    let mut positions = Vec::new();
    let mut widths = Vec::new();
    let mut paths = Vec::new();
    while !src.is_empty() {
        let trunk = word(&mut src)?;
        let width = number(&mut src)?;
        let count = word(&mut src)? as usize;
        if trunk > 1 || width <= 0.0 || !(2..=1_000_000).contains(&count) {
            return Err("invalid watercourse".into());
        }
        let mut path = take(&mut src, 12 * count)?;
        if (trunk == 1) == main {
            let start = positions.len() as u32;
            for _ in 0..count {
                positions.push(vector(&mut path)?);
            }
            paths.push((start..positions.len() as u32).collect::<Vec<_>>());
            widths.push(width);
        }
    }
    let mut geo = Geometry::from_points(positions);
    for path in paths {
        geo.add_polyline(&path);
    }
    geo.prims_mut().set("width", widths)?;
    Ok(geo)
}

pub(super) fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new("survey_grade", "terrain", "The graded surface of a surveyed site, with turf, mowing directions, paving, bunker, bed and wet-bank masks and canopy height in metres on the same grid.")
            .param(ParamDef::string("path", "places/teven/survey/terrain.bin").doc("Library path to a WGD1 terrain."))
            .output(ValueType::HeightField)
            .reads_data(|p| vec![p.str("path").to_owned()])
            .cook(|c| Ok(grade(&c.data(c.str("path"))?)?.into())),
    );
    registry.add(
        NodeDef::new("survey_planting", "scatter", "Tree and shrub placements including size, width, bearing, tint and variant. Use with copy_to_points and the matching tree forms.")
            .param(ParamDef::string("path", "places/teven/survey/stands.bin").doc("Library path to a WSP1 planting."))
            .reads_data(|p| vec![p.str("path").to_owned()])
            .cook(|c| Ok(planting(&c.data(c.str("path"))?)?.into())),
    );
    registry.add(
        NodeDef::new("survey_channels", "water", "Centre lines of a graded site's watercourses at the water level, with width in metres. Wire to water_river with zero depth and smoothing.")
            .param(ParamDef::string("path", "places/teven/survey/channels.bin").doc("Library path to a WCH1 drainage network."))
            .param(ParamDef::bool("main", true).doc("Select the main river. Turn off for the tributaries."))
            .reads_data(|p| vec![p.str("path").to_owned()])
            .cook(|c| Ok(channels(&c.data(c.str("path"))?, c.bool("main"))?.into())),
    );
    structures::register(registry);
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_io::deflate::zlib_compress;

    #[test]
    fn graded_grid_preserves_elevations_and_wet_masks() {
        let mut bytes = b"WGD1".to_vec();
        bytes.extend(2u32.to_le_bytes());
        bytes.extend(2f32.to_le_bytes());
        let mut data: Vec<u8> = [5.0, 5.125, -2.25, 407.0]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        data.extend([0, 127, 254, 255]);
        data.extend([0; 4 * 8]);
        data.extend([255, 0, 0, 0, 0, 0, 0, 255]);
        data.extend([255, 0, 0, 0, 0, 127, 127, 255, 255, 127, 127, 0, 0, 0, 0, 65]);
        bytes.extend(zlib_compress(&data));
        let g = grade(&bytes).unwrap();
        assert_eq!(g.height().data(), &[5., 5.125, -2.25, 407.]);
        assert_eq!(g.layer("fairway").unwrap().data()[1], 127. / 255.);
        assert_eq!(g.layer("mud").unwrap().data()[0], 1.);
        assert_eq!(g.layer("bed").unwrap().data()[3], 1.);
        assert_eq!(g.layer("lawn").unwrap().data()[0], 1.);
        assert_eq!(g.layer("mow_x").unwrap().data()[0], -1.);
        assert_eq!(g.layer("mow_z").unwrap().data()[0], 1.);
        assert_eq!(g.layer("canopy").unwrap().data()[3], 13.);
        bytes[4] = 3;
        assert!(grade(&bytes).is_err());
    }

    #[test]
    fn planting_encodes_width_and_right_handed_yaw_without_reseeding() {
        let mut data = b"WSP1".to_vec();
        data.extend(1u32.to_le_bytes());
        data.extend(
            [1.25, 10.5, -7.0, 2., std::f32::consts::FRAC_PI_2, 0.75, 1.0]
                .into_iter()
                .flat_map(f32::to_le_bytes),
        );
        data.extend(19u32.to_le_bytes());
        let geo = planting(&data).unwrap();
        let at = geo.points();
        assert_eq!(geo.positions(), &[Vec3::new(1.25, 10.5, -7.)]);
        let rot = wurld_core::Quat::from_vec4(at.get::<Vec4>(names::ORIENT).unwrap()[0]);
        let x = Vec3::X * at.get::<Vec3>(names::SCALE).unwrap()[0] * at.get::<f32>(names::PSCALE).unwrap()[0];
        assert!((rot * x + 1.5 * Vec3::Z).length() < 1e-6);
        assert_eq!(at.get::<i32>(names::VARIANT).unwrap(), &[19]);
        assert_eq!(at.get::<Vec3>(names::CD).unwrap()[0], Vec3::new(1.296, 1.134, 0.951));
        data[8..12].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(planting(&data).is_err());
        data.pop();
        assert!(planting(&data).is_err());
    }

    #[test]
    fn main_and_side_channels_keep_their_water_surfaces() {
        let mut data = b"WCH1".to_vec();
        for (main, width) in [(0u32, 1.5f32), (1, 9.2), (0, 2.3)] {
            data.extend(main.to_le_bytes());
            data.extend(width.to_le_bytes());
            data.extend(2u32.to_le_bytes());
            data.extend([3., 7.5, 2., 6., 5., 2.].into_iter().flat_map(f32::to_le_bytes));
        }
        let side = channels(&data, false).unwrap();
        assert_eq!(side.prims().get::<f32>("width").unwrap(), &[1.5, 2.3]);
        assert_eq!(side.prim_points(1), &[2, 3]);
        let main = channels(&data, true).unwrap();
        assert_eq!(main.num_prims(), 1);
        assert_eq!(main.positions()[1].y, 5.);
        data.pop();
        assert!(channels(&data, false).is_err());
    }
}
