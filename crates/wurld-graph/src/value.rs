use serde::{Deserialize, Serialize};
use std::sync::Arc;
use wurld_core::{Clip, Field, Geometry, HeightField, Material, Scene, Skeleton, Vec3, Volume};

/// What flows along a wire. Large values are shared, so cloning is cheap.
/// A curve is a [`Geometry`] of polylines.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Geometry(Arc<Geometry>),
    Field(Arc<Field>),
    HeightField(Arc<HeightField>),
    Volume(Arc<Volume>),
    Scene(Arc<Scene>),
    Material(Arc<Material>),
    Skeleton(Arc<Skeleton>),
    Clip(Arc<Clip>),
    Number(f64),
    Vec3(Vec3),
    String(Arc<str>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueType {
    /// Accepts or produces any type; checked when the node cooks.
    Any,
    Geometry,
    Field,
    HeightField,
    Volume,
    Scene,
    Material,
    Skeleton,
    Clip,
    Number,
    Vec3,
    String,
}

impl Value {
    pub fn ty(&self) -> ValueType {
        match self {
            Value::Geometry(_) => ValueType::Geometry,
            Value::Field(_) => ValueType::Field,
            Value::HeightField(_) => ValueType::HeightField,
            Value::Volume(_) => ValueType::Volume,
            Value::Scene(_) => ValueType::Scene,
            Value::Material(_) => ValueType::Material,
            Value::Skeleton(_) => ValueType::Skeleton,
            Value::Clip(_) => ValueType::Clip,
            Value::Number(_) => ValueType::Number,
            Value::Vec3(_) => ValueType::Vec3,
            Value::String(_) => ValueType::String,
        }
    }

    /// One line for cook statistics, such as `geometry: 8 points, 6 prims`.
    pub fn summary(&self) -> String {
        fn geometry(g: &Geometry) -> String {
            let s = g.stats();
            let mut text = format!("{} points, {} prims", s.points, s.prims);
            if s.instances > 0 {
                text += &format!(", {} instances of {} prototypes", s.instances, s.prototypes);
            }
            text
        }
        match self {
            Value::Geometry(g) => format!("geometry: {}", geometry(g)),
            Value::Field(f) => format!("field: {} x {}", f.grid().nx, f.grid().nz),
            Value::HeightField(h) => format!(
                "heightfield: {} x {}, {} layers",
                h.grid().nx,
                h.grid().nz,
                h.layers().count()
            ),
            Value::Volume(v) => format!("volume: {:?}", v.dims()),
            Value::Scene(s) => {
                // Counted, not flattened: a forest can hold more placements than fit in memory.
                let census = s.root.census();
                format!(
                    "scene: {} meshes placed {} times, {} materials, {} lights, {} cameras, {} routes",
                    census.meshes.len(),
                    census.placements(),
                    s.materials.len(),
                    s.lights.len(),
                    s.cameras.len(),
                    s.routes.len()
                )
            }
            Value::Material(m) => format!("material: {}", m.name),
            Value::Skeleton(s) => format!("skeleton: {} joints", s.joints.len()),
            Value::Clip(c) => format!("clip: {} ({} s)", c.name, c.duration),
            Value::Number(n) => format!("number: {n}"),
            Value::Vec3(v) => format!("vec3: {v}"),
            Value::String(s) => format!("string: {s}"),
        }
    }
}

/// A Rust type that can be taken out of a [`Value`].
pub trait FromValue: Sized {
    const TYPE: ValueType;
    fn from_value(value: &Value) -> Option<Self>;
}

macro_rules! value_type {
    ($variant:ident, $inner:ty, $wire:ty) => {
        impl FromValue for $wire {
            const TYPE: ValueType = ValueType::$variant;
            fn from_value(value: &Value) -> Option<Self> {
                if let Value::$variant(v) = value {
                    Some(v.clone())
                } else {
                    None
                }
            }
        }
        impl From<$wire> for Value {
            fn from(v: $wire) -> Self {
                Value::$variant(v)
            }
        }
    };
    ($variant:ident, $inner:ty) => {
        value_type!($variant, $inner, Arc<$inner>);
        impl From<$inner> for Value {
            fn from(v: $inner) -> Self {
                Value::$variant(Arc::new(v))
            }
        }
    };
}
value_type!(Geometry, Geometry);
value_type!(Field, Field);
value_type!(HeightField, HeightField);
value_type!(Volume, Volume);
value_type!(Scene, Scene);
value_type!(Material, Material);
value_type!(Skeleton, Skeleton);
value_type!(Clip, Clip);
value_type!(Number, f64, f64);
value_type!(Vec3, Vec3, Vec3);
value_type!(String, str, Arc<str>);
