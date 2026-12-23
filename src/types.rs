// Strict encoding schema library, implementing validation and parsing of strict encoded data
// against a schema.
//
// SPDX-License-Identifier: Apache-2.0
//
// Designed in 2019-2025 by Dr Maxim Orlovsky <orlovsky@ubideco.org>
// Written in 2024-2025 by Dr Maxim Orlovsky <orlovsky@ubideco.org>
//
// Copyright (C) 2019-2022 LNP/BP Standards Association.
// Copyright (C) 2022-2025 Laboratories for Ubiquitous Deterministic Computing (UBIDECO),
//                         Institute for Distributed and Cognitive Systems (InDCS), Switzerland.
// Copyright (C) 2019-2025 Dr Maxim Orlovsky.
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

use alloc::collections::BTreeSet;
use alloc::string::String;
use core::any;
use core::fmt::{Debug, Display};
use core::marker::PhantomData;

use crate::{
    IDENT_MAX_LEN, IoError, LIB_EMBEDDED, LibName, Primitive, TypeName, TypedWrite, VariantName,
};

pub fn sanitize_type_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for seg in raw.split([',', '<', '>', '(', ')', '&', '[', ']', ';', '*', ' ']) {
        let seg = seg.trim();
        if seg.is_empty() || seg.starts_with('\'') {
            continue;
        }
        let ident = seg.rsplit_once("::").map(|(_, n)| n.trim()).unwrap_or(seg);
        for ch in ident.chars() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                out.push(ch);
            }
        }
    }
    if out.is_empty() {
        out.push('T');
    } else if !out.as_bytes()[0].is_ascii_uppercase() {
        if out.as_bytes()[0].is_ascii_lowercase() {
            let upper = (out.as_bytes()[0].to_ascii_uppercase()) as char;
            out.replace_range(0..1, &String::from(upper));
        } else {
            out.insert(0, 'T');
        }
    }
    out.truncate(IDENT_MAX_LEN);
    out
}

pub fn type_name<T: ?Sized>() -> String {
    let raw = any::type_name::<T>();
    let mut out = String::with_capacity(raw.len());
    for seg in raw.split([',', '<', '>', '(', ')', '&', '[', ']', ';', '*', ' ']) {
        let seg = seg.trim();
        if seg.is_empty() || seg.starts_with('\'') {
            continue;
        }
        let ident = seg.rsplit_once("::").map(|(_, n)| n.trim()).unwrap_or(seg);
        for ch in ident.chars() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                out.push(ch);
            }
        }
    }
    out.truncate(IDENT_MAX_LEN);
    out
}

#[doc(hidden)]
pub struct TypeNameBuilder(String);

impl TypeNameBuilder {
    #[inline]
    pub fn new(base: &'static str) -> Self { Self(String::from(base)) }

    #[inline]
    pub fn push_strict<T: StrictType>(mut self) -> Self {
        match T::strict_name() {
            Some(tn) => self.0.push_str(tn.as_str()),
            None => self.0.push_str(&type_name::<T>()),
        }
        self
    }

    #[inline]
    pub fn push_raw<T: ?Sized>(mut self) -> Self {
        self.0.push_str(&type_name::<T>());
        self
    }

    #[inline]
    pub fn push_const<T: Display>(mut self, val: T) -> Self {
        use core::fmt::Write as _;
        let _ = write!(&mut self.0, "{val}");
        self
    }

    #[inline]
    pub fn finish(mut self) -> TypeName {
        self.0.truncate(IDENT_MAX_LEN);
        TypeName::try_from(self.0).expect("valid composed generic TypeName")
    }
}

#[derive(Clone, Eq, PartialEq, Debug, Display, Error)]
#[display("unexpected variant {1} for enum or union {0:?}")]
pub struct VariantError<V: Debug + Display>(pub Option<String>, pub V);

impl<V: Debug + Display> VariantError<V> {
    pub fn with<T>(val: V) -> Self { VariantError(Some(type_name::<T>()), val) }
    pub fn typed(name: impl Into<String>, val: V) -> Self { VariantError(Some(name.into()), val) }
    pub fn untyped(val: V) -> Self { VariantError(None, val) }
}

pub trait StrictDumb: Sized {
    fn strict_dumb() -> Self;
}

impl<T> StrictDumb for T
where T: StrictType + Default
{
    fn strict_dumb() -> T { T::default() }
}

pub trait StrictType: Sized {
    const STRICT_LIB_NAME: &'static str;
    #[doc(hidden)]
    const IS_U8: bool = false;
    fn strict_name() -> Option<TypeName> {
        Some(tn!(sanitize_type_ident(any::type_name::<Self>())))
    }
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError>;
}

impl<T: StrictType> StrictType for &T {
    const STRICT_LIB_NAME: &'static str = T::STRICT_LIB_NAME;
    const IS_U8: bool = T::IS_U8;

    #[inline]
    fn strict_name() -> Option<TypeName> { T::strict_name() }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        (*self).strict_build(writer)
    }
}

impl<T> StrictType for PhantomData<T> {
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        Ok(writer.register_primitive(Primitive::UNIT))
    }
}

pub trait StrictProduct: StrictType + StrictDumb {}

pub trait StrictTuple: StrictProduct {
    const FIELD_COUNT: u8;
    fn strict_check_fields() {
        let name = Self::strict_name().unwrap_or(tn!("__unnamed"));
        assert_ne!(
            Self::FIELD_COUNT,
            0,
            "tuple type {} does not contain a single field defined",
            name
        );
    }

    fn strict_type_info() -> TypeInfo<Self> {
        Self::strict_check_fields();
        TypeInfo {
            lib: libname!(Self::STRICT_LIB_NAME),
            name: Self::strict_name(),
            cls: TypeClass::Tuple(Self::FIELD_COUNT),
            dumb: Self::strict_dumb(),
        }
    }
}

pub trait StrictStruct: StrictProduct {
    const ALL_FIELDS: &'static [&'static str];

    fn strict_check_fields() {
        let name = Self::strict_name().unwrap_or(tn!("__unnamed"));
        assert!(
            !Self::ALL_FIELDS.is_empty(),
            "struct type {} does not contain a single field defined",
            name
        );
        let names: BTreeSet<_> = Self::ALL_FIELDS.iter().copied().collect();
        assert_eq!(
            names.len(),
            Self::ALL_FIELDS.len(),
            "struct type {} contains repeated field names",
            name
        );
    }

    fn strict_type_info() -> TypeInfo<Self> {
        Self::strict_check_fields();
        TypeInfo {
            lib: libname!(Self::STRICT_LIB_NAME),
            name: Self::strict_name(),
            cls: TypeClass::Struct(Self::ALL_FIELDS),
            dumb: Self::strict_dumb(),
        }
    }
}

pub trait StrictSum: StrictType {
    const ALL_VARIANTS: &'static [(u8, &'static str)];

    fn strict_check_variants() {
        let name = Self::strict_name().unwrap_or(tn!("__unnamed"));
        assert!(
            !Self::ALL_VARIANTS.is_empty(),
            "type {} does not contain a single variant defined",
            name
        );
        let (ords, names): (BTreeSet<_>, BTreeSet<_>) = Self::ALL_VARIANTS.iter().copied().unzip();
        assert_eq!(
            ords.len(),
            Self::ALL_VARIANTS.len(),
            "type {} contains repeated variant ids",
            name
        );
        assert_eq!(
            names.len(),
            Self::ALL_VARIANTS.len(),
            "type {} contains repeated variant names",
            name
        );
    }

    #[inline]
    fn variant_name_by_tag(tag: u8) -> Option<VariantName> {
        Self::ALL_VARIANTS
            .iter()
            .find(|(n, _)| *n == tag)
            .map(|(_, variant_name)| VariantName::from_static(variant_name))
    }

    fn variant_ord(&self) -> u8 {
        let variant = self.variant_name();
        for (tag, name) in Self::ALL_VARIANTS {
            if *name == variant {
                return *tag;
            }
        }
        unreachable!(
            "not all variants are enumerated for {} enum in StrictSum::ALL_VARIANTS implementation",
            type_name::<Self>()
        )
    }
    fn variant_name(&self) -> &'static str;
}

pub trait StrictUnion: StrictSum + StrictDumb {
    fn strict_type_info() -> TypeInfo<Self> {
        Self::strict_check_variants();
        TypeInfo {
            lib: libname!(Self::STRICT_LIB_NAME),
            name: Self::strict_name(),
            cls: TypeClass::Union(Self::ALL_VARIANTS),
            dumb: Self::strict_dumb(),
        }
    }
}

pub trait StrictEnum
where
    Self: StrictSum + Copy + TryFrom<u8>,
    u8: From<Self>,
{
    fn from_variant_name(name: &VariantName) -> Result<Self, VariantError<&VariantName>> {
        for (tag, n) in Self::ALL_VARIANTS {
            if *n == name.as_str() {
                return Self::try_from(*tag).map_err(|_| VariantError::with::<Self>(name));
            }
        }
        Err(VariantError::with::<Self>(name))
    }

    fn strict_type_info() -> TypeInfo<Self> {
        Self::strict_check_variants();
        TypeInfo {
            lib: libname!(Self::STRICT_LIB_NAME),
            name: Self::strict_name(),
            cls: TypeClass::Enum(Self::ALL_VARIANTS),
            dumb: Self::try_from(Self::ALL_VARIANTS[0].0)
                .unwrap_or_else(|_| panic!("first variant contains invalid value")),
        }
    }
}

pub enum TypeClass {
    Embedded,
    Enum(&'static [(u8, &'static str)]),
    Union(&'static [(u8, &'static str)]),
    Tuple(u8),
    Struct(&'static [&'static str]),
}

pub struct TypeInfo<T: StrictType> {
    pub lib: LibName,
    pub name: Option<TypeName>,
    pub cls: TypeClass,
    pub dumb: T,
}

#[cfg(test)]
mod test {
    use amplify::confined::TinyVec;

    use super::*;

    #[test]
    fn name_derivation() {
        assert_eq!(Option::<TinyVec<u8>>::strict_name(), None);
        assert_eq!(type_name::<&'static [u8; 32]>(), "u832");
        assert_eq!(sanitize_type_ident("&'a [u8; 32]"), "U832");
    }
}
