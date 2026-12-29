//! Typed attribute columns. Columns are `Arc`s that copy on write, so cloning
//! a geometry is cheap and nodes only pay for the columns they change.

use crate::math::{Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Which elements an attribute describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttribClass {
    Point,
    /// A corner of a primitive.
    Vertex,
    Prim,
    /// One value for the whole geometry.
    Detail,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttribType {
    F32,
    Vec2,
    Vec3,
    Vec4,
    I32,
    Str,
}

/// Interned strings: a table of distinct values and an index per element.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StrColumn {
    table: Arc<Vec<Arc<str>>>,
    index: Arc<Vec<u32>>,
}

impl StrColumn {
    pub fn constant(len: usize, value: &str) -> Self {
        Self {
            table: Arc::new(vec![value.into()]),
            index: Arc::new(vec![0; len]),
        }
    }

    pub fn len(&self) -> usize {
        self.index.len()
    }

    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    pub fn get(&self, i: usize) -> &str {
        &self.table[self.index[i] as usize]
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.index.iter().map(|&i| &*self.table[i as usize])
    }

    /// The distinct values, in order of first use, and the index of each element into them.
    pub fn table(&self) -> (&[Arc<str>], &[u32]) {
        (&self.table, &self.index)
    }

    pub fn push(&mut self, value: &str) {
        let id = self.intern(value);
        Arc::make_mut(&mut self.index).push(id);
    }

    pub fn set(&mut self, i: usize, value: &str) {
        let id = self.intern(value);
        Arc::make_mut(&mut self.index)[i] = id;
    }

    fn intern(&mut self, value: &str) -> u32 {
        match self.table.iter().position(|s| &**s == value) {
            Some(i) => i as u32,
            None => {
                Arc::make_mut(&mut self.table).push(value.into());
                self.table.len() as u32 - 1
            }
        }
    }
}

impl StrColumn {
    pub fn into_column(self) -> Column {
        Column::Str(self)
    }
}

impl<'a> FromIterator<&'a str> for StrColumn {
    fn from_iter<T: IntoIterator<Item = &'a str>>(iter: T) -> Self {
        let mut column = Self::default();
        for s in iter {
            column.push(s);
        }
        column
    }
}

/// One attribute: a value per element.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Column {
    F32(Arc<Vec<f32>>),
    Vec2(Arc<Vec<Vec2>>),
    Vec3(Arc<Vec<Vec3>>),
    Vec4(Arc<Vec<Vec4>>),
    I32(Arc<Vec<i32>>),
    Str(StrColumn),
}

/// A Rust type that can be stored in a numeric [`Column`].
pub trait AttribValue: Copy + Send + Sync + 'static {
    const TYPE: AttribType;
    fn slice(column: &Column) -> Option<&[Self]>;
    fn vec_mut(column: &mut Column) -> Option<&mut Vec<Self>>;
    fn column(values: Vec<Self>) -> Column;
}

macro_rules! attrib_value {
    ($ty:ty, $variant:ident) => {
        impl AttribValue for $ty {
            const TYPE: AttribType = AttribType::$variant;
            fn slice(column: &Column) -> Option<&[Self]> {
                if let Column::$variant(v) = column {
                    Some(v)
                } else {
                    None
                }
            }
            fn vec_mut(column: &mut Column) -> Option<&mut Vec<Self>> {
                if let Column::$variant(v) = column {
                    Some(Arc::make_mut(v))
                } else {
                    None
                }
            }
            fn column(values: Vec<Self>) -> Column {
                Column::$variant(Arc::new(values))
            }
        }
    };
}
attrib_value!(f32, F32);
attrib_value!(Vec2, Vec2);
attrib_value!(Vec3, Vec3);
attrib_value!(Vec4, Vec4);
attrib_value!(i32, I32);

/// The value a well-known attribute takes where it is missing, for example
/// after merging with a geometry that lacks it. Everything else is zero.
fn fill_of(name: &str, ty: AttribType) -> Column {
    match (name, ty) {
        ("Cd" | "scale", AttribType::Vec3) => Column::from(vec![Vec3::ONE]),
        ("pscale" | "Alpha", AttribType::F32) => Column::from(vec![1.0f32]),
        ("orient", AttribType::Vec4) => Column::from(vec![Vec4::W]),
        _ => Column::new(ty, 1),
    }
}

impl<T: AttribValue> From<Vec<T>> for Column {
    fn from(values: Vec<T>) -> Self {
        T::column(values)
    }
}

impl Column {
    /// A column of `len` zeros or empty strings.
    pub fn new(ty: AttribType, len: usize) -> Self {
        match ty {
            AttribType::F32 => vec![0.0f32; len].into(),
            AttribType::Vec2 => vec![Vec2::ZERO; len].into(),
            AttribType::Vec3 => vec![Vec3::ZERO; len].into(),
            AttribType::Vec4 => vec![Vec4::ZERO; len].into(),
            AttribType::I32 => vec![0i32; len].into(),
            AttribType::Str => Column::Str(StrColumn::constant(len, "")),
        }
    }

    pub fn ty(&self) -> AttribType {
        match self {
            Column::F32(_) => AttribType::F32,
            Column::Vec2(_) => AttribType::Vec2,
            Column::Vec3(_) => AttribType::Vec3,
            Column::Vec4(_) => AttribType::Vec4,
            Column::I32(_) => AttribType::I32,
            Column::Str(_) => AttribType::Str,
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Column::F32(v) => v.len(),
            Column::Vec2(v) => v.len(),
            Column::Vec3(v) => v.len(),
            Column::Vec4(v) => v.len(),
            Column::I32(v) => v.len(),
            Column::Str(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// A new column with element `i` taken from element `indices[i]` of this one.
    pub fn gather(&self, indices: &[u32]) -> Column {
        fn pick<T: Copy>(v: &[T], indices: &[u32]) -> Vec<T> {
            indices.iter().map(|&i| v[i as usize]).collect()
        }
        match self {
            Column::F32(v) => pick(v, indices).into(),
            Column::Vec2(v) => pick(v, indices).into(),
            Column::Vec3(v) => pick(v, indices).into(),
            Column::Vec4(v) => pick(v, indices).into(),
            Column::I32(v) => pick(v, indices).into(),
            Column::Str(v) => Column::Str(StrColumn {
                table: v.table.clone(),
                index: Arc::new(pick(&v.index, indices)),
            }),
        }
    }

    /// Appends `other`, which must have the same type.
    fn extend(&mut self, other: &Column) {
        match (self, other) {
            (Column::F32(a), Column::F32(b)) => Arc::make_mut(a).extend_from_slice(b),
            (Column::Vec2(a), Column::Vec2(b)) => Arc::make_mut(a).extend_from_slice(b),
            (Column::Vec3(a), Column::Vec3(b)) => Arc::make_mut(a).extend_from_slice(b),
            (Column::Vec4(a), Column::Vec4(b)) => Arc::make_mut(a).extend_from_slice(b),
            (Column::I32(a), Column::I32(b)) => Arc::make_mut(a).extend_from_slice(b),
            (Column::Str(a), Column::Str(b)) => b.iter().for_each(|s| a.push(s)),
            _ => unreachable!("extend is only called with matching column types"),
        }
    }

    /// Grows by repeating the last element of `fill`, or shrinks.
    fn resize(&mut self, len: usize, fill: &Column) {
        match (self, fill) {
            (Column::F32(a), Column::F32(f)) => Arc::make_mut(a).resize(len, f[0]),
            (Column::Vec2(a), Column::Vec2(f)) => Arc::make_mut(a).resize(len, f[0]),
            (Column::Vec3(a), Column::Vec3(f)) => Arc::make_mut(a).resize(len, f[0]),
            (Column::Vec4(a), Column::Vec4(f)) => Arc::make_mut(a).resize(len, f[0]),
            (Column::I32(a), Column::I32(f)) => Arc::make_mut(a).resize(len, f[0]),
            (Column::Str(a), Column::Str(_)) => {
                let empty = a.intern("");
                Arc::make_mut(&mut a.index).resize(len, empty);
            }
            _ => unreachable!("resize is only called with a matching fill"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum AttribError {
    #[error("attribute `{name}` has {got} elements, expected {expected}")]
    Length { name: String, got: usize, expected: usize },
    #[error("attribute `{name}` is {got:?}, expected {expected:?}")]
    Type {
        name: String,
        got: AttribType,
        expected: AttribType,
    },
}

/// The attributes of one element class: named columns of the same length.
/// Names are kept sorted so iteration order is stable.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AttribSet {
    len: usize,
    columns: BTreeMap<String, Column>,
}

impl AttribSet {
    pub fn with_len(len: usize) -> Self {
        Self {
            len,
            columns: BTreeMap::new(),
        }
    }

    /// Number of elements (not attributes).
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.columns.keys().map(String::as_str)
    }

    pub fn columns(&self) -> impl Iterator<Item = (&str, &Column)> {
        self.columns.iter().map(|(k, v)| (k.as_str(), v))
    }

    pub fn has(&self, name: &str) -> bool {
        self.columns.contains_key(name)
    }

    pub fn column(&self, name: &str) -> Option<&Column> {
        self.columns.get(name)
    }

    /// The values of a numeric attribute, if it exists with this type.
    pub fn get<T: AttribValue>(&self, name: &str) -> Option<&[T]> {
        self.columns.get(name).and_then(T::slice)
    }

    /// Mutable values of a numeric attribute. Copies the column if it is shared.
    /// The length must not be changed.
    pub fn get_mut<T: AttribValue>(&mut self, name: &str) -> Option<&mut Vec<T>> {
        self.columns.get_mut(name).and_then(T::vec_mut)
    }

    /// Like [`AttribSet::get_mut`], creating the attribute filled with `fill`
    /// if it is missing or has another type.
    pub fn ensure<T: AttribValue>(&mut self, name: &str, fill: T) -> &mut Vec<T> {
        if self.get::<T>(name).is_none() {
            self.columns.insert(name.to_owned(), T::column(vec![fill; self.len]));
        }
        self.get_mut(name).expect("the column was just ensured")
    }

    pub fn strings(&self, name: &str) -> Option<&StrColumn> {
        match self.columns.get(name) {
            Some(Column::Str(s)) => Some(s),
            _ => None,
        }
    }

    /// Sets or replaces a numeric attribute.
    pub fn set<T: AttribValue>(&mut self, name: &str, values: Vec<T>) -> Result<(), AttribError> {
        self.insert(name, T::column(values))
    }

    /// Sets or replaces an attribute. The column must have one value per element.
    pub fn insert(&mut self, name: &str, column: Column) -> Result<(), AttribError> {
        if column.len() != self.len {
            return Err(AttribError::Length {
                name: name.to_owned(),
                got: column.len(),
                expected: self.len,
            });
        }
        self.columns.insert(name.to_owned(), column);
        Ok(())
    }

    /// Gives every element the same string, for example a material name.
    pub fn set_constant_str(&mut self, name: &str, value: &str) {
        self.columns
            .insert(name.to_owned(), Column::Str(StrColumn::constant(self.len, value)));
    }

    pub fn remove(&mut self, name: &str) -> Option<Column> {
        self.columns.remove(name)
    }

    /// Adds or removes elements at the end. New elements get each attribute's fill value.
    pub fn resize(&mut self, len: usize) {
        for (name, column) in &mut self.columns {
            let fill = fill_of(name, column.ty());
            column.resize(len, &fill);
        }
        self.len = len;
    }

    /// Appends the elements of `other`. An attribute that only one side has is
    /// filled on the other side; one with different types on each side is an error.
    pub fn append(&mut self, other: &AttribSet) -> Result<(), AttribError> {
        for (name, theirs) in &other.columns {
            if let Some(ours) = self.columns.get(name)
                && ours.ty() != theirs.ty()
            {
                return Err(AttribError::Type {
                    name: name.clone(),
                    got: theirs.ty(),
                    expected: ours.ty(),
                });
            }
        }
        let old_len = self.len;
        for (name, theirs) in &other.columns {
            if old_len == 0 {
                self.columns.insert(name.clone(), theirs.clone());
                continue;
            }
            let ours = self.columns.entry(name.clone()).or_insert_with(|| {
                let fill = fill_of(name, theirs.ty());
                let mut column = Column::new(theirs.ty(), 0);
                column.resize(old_len, &fill);
                column
            });
            ours.extend(theirs);
        }
        self.len = old_len + other.len;
        for (name, column) in &mut self.columns {
            if column.len() != self.len {
                let fill = fill_of(name, column.ty());
                column.resize(self.len, &fill);
            }
        }
        Ok(())
    }

    /// A new set with element `i` taken from element `indices[i]` of this one.
    pub fn gather(&self, indices: &[u32]) -> AttribSet {
        AttribSet {
            len: indices.len(),
            columns: self
                .columns
                .iter()
                .map(|(k, v)| (k.clone(), v.gather(indices)))
                .collect(),
        }
    }

    /// Checks that every column has one value per element.
    pub fn validate(&self) -> Result<(), AttribError> {
        match self.columns.iter().find(|(_, c)| c.len() != self.len) {
            Some((name, c)) => Err(AttribError::Length {
                name: name.clone(),
                got: c.len(),
                expected: self.len,
            }),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_copy_on_write() {
        let mut a = AttribSet::with_len(3);
        a.set("pscale", vec![1.0f32, 2.0, 3.0]).unwrap();
        let b = a.clone();
        a.get_mut::<f32>("pscale").unwrap()[0] = 9.0;
        assert_eq!(a.get::<f32>("pscale").unwrap(), [9.0, 2.0, 3.0]);
        assert_eq!(b.get::<f32>("pscale").unwrap(), [1.0, 2.0, 3.0]);
        assert!(a.get::<Vec3>("pscale").is_none());
        assert!(a.set("bad", vec![1i32]).is_err());
    }

    #[test]
    fn append_fills_missing_attributes() {
        let mut a = AttribSet::with_len(1);
        a.set("pscale", vec![2.0f32]).unwrap();
        let mut b = AttribSet::with_len(2);
        b.set("Cd", vec![Vec3::X, Vec3::Y]).unwrap();
        b.insert("material", Column::Str(["bark", "leaf"].into_iter().collect()))
            .unwrap();
        a.append(&b).unwrap();
        assert_eq!(a.len(), 3);
        assert_eq!(a.get::<f32>("pscale").unwrap(), [2.0, 1.0, 1.0]);
        assert_eq!(a.get::<Vec3>("Cd").unwrap(), [Vec3::ONE, Vec3::X, Vec3::Y]);
        assert_eq!(
            a.strings("material").unwrap().iter().collect::<Vec<_>>(),
            ["", "bark", "leaf"]
        );
        a.validate().unwrap();

        let mut wrong = AttribSet::with_len(1);
        wrong.set("Cd", vec![1.0f32]).unwrap();
        assert!(matches!(a.append(&wrong), Err(AttribError::Type { .. })));
        assert_eq!(a.len(), 3, "a failed append changes nothing");
    }

    #[test]
    fn gather_and_resize() {
        let mut a = AttribSet::with_len(3);
        a.set("id", vec![10, 11, 12]).unwrap();
        a.set_constant_str("material", "stone");
        let g = a.gather(&[2, 2, 0]);
        assert_eq!(g.get::<i32>("id").unwrap(), [12, 12, 10]);
        assert_eq!(g.strings("material").unwrap().get(1), "stone");
        a.resize(4);
        assert_eq!(a.get::<i32>("id").unwrap(), [10, 11, 12, 0]);
        assert_eq!(a.strings("material").unwrap().get(3), "");
        *a.ensure::<f32>("pscale", 1.0) = vec![0.5; 4];
        a.validate().unwrap();
    }
}
