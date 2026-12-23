// Strict encoding schema library, implementing validation and parsing of strict encoded data
// against a schema.
//
// SPDX-License-Identifier: Apache-2.0
//
// Designed in 2019-2025 by Dr Maxim Orlovsky <orlovsky@ubideco.org>
// Written in 2024-2025 by Dr Maxim Orlovsky <orlovsky@ubideco.org>
//
// Copyright (C) 2022-2025 Laboratories for Ubiquitous Deterministic Computing (UBIDECO),
//                         Institute for Distributed and Cognitive Systems (InDCS), Switzerland.
// Copyright (C) 2022-2025 Dr Maxim Orlovsky.
// All rights under the above copyrights are reserved.
//
// Licensed under the Apache License, Version 2.0 (the "License"); you may not use this file except
// in compliance with the License. You may obtain a copy of the License at
//
//        http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software distributed under the License
// is distributed on an "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express
// or implied. See the License for the specific language governing permissions and limitations under
// the License.

//! Structural paths ([`Path`], [`Step`]) for navigating nested [`Ty`] definitions.

use core::fmt::{self, Display, Formatter};
use core::slice;

use amplify::Wrapper;
use amplify::confined::SmallVec;

use crate::{FieldName, STRICT_TYPES_LIB, Ty, TypeRef, VariantName};

/// Single navigation step along a strict type [`Path`].
#[derive(Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Display, From)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = order, crate)]
pub enum Step {
    /// Selects a named struct field (`.fieldName`).
    #[display(".{0}")]
    #[from]
    NamedField(FieldName),

    /// Selects a positional tuple/struct field or union tag (`.0`).
    #[display(".{0}")]
    #[from]
    UnnamedField(u8),

    /// Selects a union variant by [`VariantName`] (`.variantName`).
    #[display(".{0}")]
    #[from]
    Variant(VariantName),

    /// Descends into the element type of a fixed-size array (`#`).
    #[strict_type(dumb)]
    #[display("#")]
    Index,

    /// Descends into the element type of a variable-length list (`[]`).
    #[display("[]")]
    List,

    /// Descends into the element type of a set (`{}`).
    #[display("{{}}")]
    Set,

    /// Descends into the key type of a map (`[key]`).
    #[display("[key]")]
    MapKey,

    /// Descends into the value type of a map (`[value]`).
    #[display("[value]")]
    MapValue,
}

/// Sequence of [`Step`]s addressing a nested subtype inside a [`Ty`] tree.
#[derive(
    Wrapper, WrapperMut, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Default, From
)]
#[wrapper(Deref)]
#[wrapper_mut(DerefMut)]
pub struct Path(SmallVec<Step>);

impl Path {
    /// Constructs an empty root [`Path`].
    pub fn new() -> Path { Path::default() }

    /// Constructs a single-step [`Path`] containing `step`.
    pub fn with(step: Step) -> Path { Path(small_vec!(step)) }

    /// Returns an iterator over the [`Step`]s in this path.
    pub fn iter(&self) -> slice::Iter<'_, Step> { self.0.iter() }
}

impl<'path> IntoIterator for &'path Path {
    type Item = &'path Step;
    type IntoIter = slice::Iter<'path, Step>;

    fn into_iter(self) -> Self::IntoIter { self.0.iter() }
}

impl Display for Path {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        for step in self {
            Display::fmt(step, f)?;
        }
        Ok(())
    }
}

/// Error returned by [`Ty::at_path`] when a [`Path`] cannot be resolved inside a [`Ty`] tree.
#[derive(Debug, Display, Error)]
#[display("no type path {path} exists within type {ty:?}")]
pub struct PathError<'ty, Ref: TypeRef> {
    /// Root [`Ty`] on which traversal was attempted.
    pub ty: &'ty Ty<Ref>,
    /// Prefix [`Path`] up to and including the failing [`Step`].
    pub path: Path,
}

impl<'ty, Ref: TypeRef> PathError<'ty, Ref> {
    /// Constructs a [`PathError`] for root `ty` failing at `path`.
    pub fn new(ty: &'ty Ty<Ref>, path: Path) -> Self { PathError { ty, path } }
}

impl<Ref: TypeRef> Ty<Ref> {
    /// Traverses inline subtypes along `path`, returning the target [`Ty`] or a [`PathError`]
    /// recording the prefix step where resolution failed.
    pub fn at_path(&self, path: &Path) -> Result<&Self, PathError<'_, Ref>> {
        let mut ty = self;
        let mut path_so_far = Path::new();
        for step in path {
            let res = match (ty, step) {
                (Ty::Struct(fields), Step::NamedField(name)) => fields.ty_by_name(name),
                (Ty::Union(variants), Step::Variant(name)) => variants.ty_by_name(name),
                (Ty::Struct(fields), Step::UnnamedField(pos)) => fields.ty_by_pos(*pos),
                (Ty::Tuple(fields), Step::UnnamedField(pos)) => fields.ty_by_pos(*pos),
                (Ty::Union(variants), Step::UnnamedField(tag)) => variants.ty_by_tag(*tag),
                (Ty::Array(inner, _), Step::Index) => Some(inner),
                (Ty::List(inner, _), Step::List) => Some(inner),
                (Ty::Set(inner, _), Step::Set) => Some(inner),
                (Ty::Map(key, _, _), Step::MapKey) => Some(key),
                (Ty::Map(_, val, _), Step::MapValue) => Some(val),
                (_, _) => None,
            };
            path_so_far
                .push(step.clone())
                .expect("confinement collection guarantees");
            ty = res
                .and_then(TypeRef::as_ty)
                .ok_or_else(|| PathError::new(self, path_so_far.clone()))?;
        }
        Ok(ty)
    }

    /// Returns the number of direct child [`TypeRef`]s referenced by this [`Ty`] node.
    pub fn count_type_refs(&self) -> u8 {
        match self {
            Ty::Primitive(_) => 0,
            Ty::Enum(_) => 0,
            Ty::Union(fields) => fields.len_u8(),
            Ty::Struct(fields) => fields.len_u8(),
            Ty::Tuple(fields) => fields.len_u8(),
            Ty::Array(_, _) => 1,
            Ty::UnicodeChar => 0,
            Ty::List(_, _) | Ty::Set(_, _) => 1,
            Ty::Map(_, _, _) => 2,
        }
    }
}

#[cfg(test)]
mod test {
    use alloc::string::ToString as _;

    use super::*;
    use crate::{Sizing, TranspileRef};

    #[test]
    fn multi_step_ast_path_traversal() {
        // Outer struct -> field "payload" (Tuple(U16, [U32 ^ ..0xff])) -> .1 -> []
        let inner_list: TranspileRef = Ty::<TranspileRef>::List(Ty::U32.into(), Sizing::U8).into();
        let inner_tuple: TranspileRef =
            Ty::<TranspileRef>::tuple(fields!(Ty::U16.into(), inner_list)).into();
        let root = Ty::<TranspileRef>::struc(fields!("payload" => inner_tuple));

        let mut path = Path::new();
        path.push(Step::NamedField(fname!("payload"))).unwrap();
        path.push(Step::UnnamedField(1)).unwrap();
        path.push(Step::List).unwrap();

        assert_eq!(root.at_path(&path).unwrap(), &Ty::U32);
        assert_eq!(path.to_string(), ".payload.1[]");

        let mut bad = Path::new();
        bad.push(Step::NamedField(fname!("payload"))).unwrap();
        bad.push(Step::UnnamedField(5)).unwrap();
        let err = root.at_path(&bad).unwrap_err();
        assert_eq!(err.path.to_string(), ".payload.5");
        assert!(err.to_string().contains(".payload.5"));

        // Exercise remaining Step variants, Path::with / Path::iter, and count_type_refs
        let arr_ty = Ty::<TranspileRef>::Array(Ty::U8.into(), 4);
        assert_eq!(arr_ty.count_type_refs(), 1);
        let p_arr = Path::with(Step::Index);
        assert_eq!(p_arr.iter().count(), 1);
        assert_eq!(arr_ty.at_path(&p_arr).unwrap(), &Ty::U8);

        let set_ty = Ty::<TranspileRef>::Set(Ty::U16.into(), Sizing::U8);
        assert_eq!(set_ty.count_type_refs(), 1);
        assert_eq!(set_ty.at_path(&Path::with(Step::Set)).unwrap(), &Ty::U16);

        let map_ty = Ty::<TranspileRef>::Map(Ty::U8.into(), Ty::U64.into(), Sizing::U8);
        assert_eq!(map_ty.count_type_refs(), 2);
        assert_eq!(map_ty.at_path(&Path::with(Step::MapKey)).unwrap(), &Ty::U8);
        assert_eq!(
            map_ty.at_path(&Path::with(Step::MapValue)).unwrap(),
            &Ty::U64
        );

        let union_ty =
            Ty::<TranspileRef>::union(variants!("alpha" => 3 => Ty::U8, "beta" => 9 => Ty::U16));
        assert_eq!(union_ty.count_type_refs(), 2);
        assert_eq!(
            union_ty
                .at_path(&Path::with(Step::Variant(vname!("alpha"))))
                .unwrap(),
            &Ty::U8
        );
        assert_eq!(
            union_ty
                .at_path(&Path::with(Step::UnnamedField(9)))
                .unwrap(),
            &Ty::U16
        );

        let expected_tuple = Ty::<TranspileRef>::tuple(fields!(
            Ty::U16.into(),
            Ty::<TranspileRef>::List(Ty::U32.into(), Sizing::U8).into()
        ));
        assert_eq!(
            root.at_path(&Path::with(Step::UnnamedField(0))).unwrap(),
            &expected_tuple
        );
        assert_eq!(root.count_type_refs(), 1);
        assert_eq!(Ty::<TranspileRef>::UNIT.count_type_refs(), 0);
        assert_eq!(Ty::<TranspileRef>::UNICODE.count_type_refs(), 0);
        assert_eq!(
            Ty::<TranspileRef>::enumerate(variants!("a", "b")).count_type_refs(),
            0
        );
        assert!(Ty::<TranspileRef>::UNIT.at_path(&p_arr).is_err());
    }
}
