//! Reading legacy surveys: `geo.json` beside `geo.bin`, as baked for the
//! Three.js renderer in `legacy/`. x is east, z is south, in metres from the
//! centre of the site: the same frame as WURLD.

use crate::IoError;
use serde::Deserialize;
use std::collections::BTreeMap;
use wurld_core::field::Grid;
use wurld_core::{Field, Vec2};

/// A measured or generated site.
#[derive(Clone, Debug, PartialEq)]
pub struct Survey {
    pub id: String,
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
    /// Square grids centred on the site, in real units. Usually `near` and
    /// `far` (elevation in metres), `canopy` (height in metres) and `cover`
    /// (land cover class).
    pub grids: BTreeMap<String, Field>,
    /// Tree tops: x, z, height and crown radius, in metres.
    pub trees: Vec<[f32; 4]>,
    pub features: Vec<Feature>,
}

/// A mapped thing: a road, a creek, a building outline, a pole.
#[derive(Clone, Debug, PartialEq)]
pub struct Feature {
    pub id: u64,
    /// Map tags, such as `waterway = river`.
    pub tags: BTreeMap<String, String>,
    pub shape: Shape,
}

/// Coordinates are (x, z) in metres.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Point(Vec2),
    Line(Vec<Vec2>),
    /// An outline and its holes.
    Rings(Vec<Vec<Vec2>>),
}

#[derive(Deserialize)]
struct RawSurvey {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    lat: f64,
    #[serde(default)]
    lng: f64,
    parts: BTreeMap<String, RawPart>,
    #[serde(default)]
    features: Vec<RawFeature>,
}

#[derive(Deserialize)]
struct RawPart {
    at: usize,
    #[serde(rename = "type")]
    ty: String,
    shape: [usize; 2],
    span: Option<f32>,
    #[serde(default = "one")]
    scale: f32,
}

fn one() -> f32 {
    1.0
}

#[derive(Deserialize)]
struct RawFeature {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    t: BTreeMap<String, String>,
    p: Option<[f32; 2]>,
    l: Option<Vec<[f32; 2]>>,
    rings: Option<Vec<Vec<[f32; 2]>>>,
}

impl Survey {
    /// The features with a tag, whatever its value.
    pub fn tagged<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a Feature> {
        self.features.iter().filter(move |f| f.tags.contains_key(key))
    }
}

/// Reads a survey from the text of `geo.json` and the bytes of `geo.bin`.
pub fn read_survey(geo_json: &str, geo_bin: &[u8]) -> Result<Survey, IoError> {
    let error = |message: String| IoError::Format {
        format: "survey",
        message,
    };
    let raw: RawSurvey = serde_json::from_str(geo_json).map_err(|e| error(e.to_string()))?;
    let mut grids = BTreeMap::new();
    let mut trees = Vec::new();
    for (name, part) in &raw.parts {
        let count = part.shape[0] * part.shape[1];
        let width = match part.ty.as_str() {
            "int16" => 2,
            "uint8" => 1,
            "float32" => 4,
            other => return Err(error(format!("part `{name}` has the unknown encoding `{other}`"))),
        };
        let bytes = geo_bin
            .get(part.at..part.at + count * width)
            .ok_or_else(|| error(format!("part `{name}` runs past the end of geo.bin")))?;
        let values: Vec<f32> = bytes
            .chunks_exact(width)
            .map(|b| match width {
                1 => b[0] as f32,
                2 => i16::from_le_bytes([b[0], b[1]]) as f32,
                _ => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            })
            .map(|v| v * part.scale)
            .collect();
        match part.span {
            Some(span) if part.shape[0] == part.shape[1] => {
                let grid = Grid::square(span, part.shape[0] as u32);
                grids.insert(
                    name.clone(),
                    Field::from_data(grid, values).expect("the length was computed from the shape"),
                );
            }
            Some(_) => return Err(error(format!("grid `{name}` is not square"))),
            None if name == "trees" && part.shape[1] == 4 => trees = values.as_chunks::<4>().0.to_vec(),
            None => return Err(error(format!("part `{name}` is neither a grid nor the tree table"))),
        }
    }
    let point = |p: &[f32; 2]| Vec2::new(p[0], p[1]);
    let features = raw
        .features
        .iter()
        .map(|f| {
            let shape = match (&f.p, &f.l, &f.rings) {
                (Some(p), _, _) => Shape::Point(point(p)),
                (_, Some(l), _) => Shape::Line(l.iter().map(point).collect()),
                (_, _, Some(rings)) => Shape::Rings(rings.iter().map(|r| r.iter().map(point).collect()).collect()),
                _ => return Err(error(format!("feature {} has no shape", f.id))),
            };
            Ok(Feature {
                id: f.id,
                tags: f.t.clone(),
                shape,
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(Survey {
        id: raw.id,
        name: raw.name,
        latitude: raw.lat,
        longitude: raw.lng,
        grids,
        trees,
        features,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_small_survey() {
        let json = r#"{ "id": "t", "name": "Test", "lat": -28.8, "lng": 153.5,
            "parts": { "near": { "at": 0, "type": "int16", "shape": [2, 2], "span": 100, "scale": 0.01 },
                       "cover": { "at": 8, "type": "uint8", "shape": [2, 2], "span": 100 },
                       "trees": { "at": 12, "type": "int16", "shape": [1, 4], "scale": 0.1 } },
            "features": [ { "id": 7, "t": { "waterway": "river" }, "l": [[0, 0], [5, 9.5]] },
                          { "id": 8, "t": { "power": "pole" }, "p": [1, 2] },
                          { "id": 9, "t": { "building": "yes" }, "rings": [[[0, 0], [1, 0], [1, 1]]] } ] }"#;
        let mut bin = Vec::new();
        for v in [100i16, 200, -300, 400] {
            bin.extend(v.to_le_bytes());
        }
        bin.extend([10u8, 30, 30, 10]);
        for v in [50i16, -70, 180, 45] {
            bin.extend(v.to_le_bytes());
        }
        let survey = read_survey(json, &bin).unwrap();
        // Rows run north to south: the third sample is the south-west cell.
        assert_eq!(survey.grids["near"].linear(-25.0, 25.0), -3.0);
        assert_eq!(survey.grids["cover"].at(1, 0), 30.0);
        assert_eq!(survey.trees, [[5.0, -7.0, 18.0, 4.5]]);
        assert_eq!(survey.tagged("waterway").count(), 1);
        assert_eq!(
            survey.features[0].shape,
            Shape::Line(vec![Vec2::ZERO, Vec2::new(5.0, 9.5)])
        );
        assert!(matches!(survey.features[2].shape, Shape::Rings(ref r) if r[0].len() == 3));

        assert_eq!(
            read_survey(json, &bin[..10]).unwrap_err().to_string(),
            "survey: part `cover` runs past the end of geo.bin"
        );
    }

    #[test]
    fn reads_the_legacy_teven_survey() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../legacy/public/worlds/teven");
        let (Ok(json), Ok(bin)) = (
            std::fs::read_to_string(format!("{dir}/geo.json")),
            std::fs::read(format!("{dir}/geo.bin")),
        ) else {
            eprintln!("skipped: the legacy survey is not checked out");
            return;
        };
        let survey = read_survey(&json, &bin).unwrap();
        assert_eq!(
            (survey.id.as_str(), survey.features.len(), survey.trees.len()),
            ("teven", 195, 32745)
        );
        let near = &survey.grids["near"];
        assert_eq!((near.grid().nx, near.grid().size().x), (400, 1600.0));
        let (low, high) = near.range().unwrap();
        assert!(
            low > -50.0 && high < 500.0 && high - low > 10.0,
            "elevations {low}..{high} are metres"
        );
    }
}
