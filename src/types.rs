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

//! Core strict type traits ([`StrictDumb`], [`StrictType`], [`StrictProduct`], [`StrictTuple`],
//! [`StrictStruct`], [`StrictSum`], [`StrictUnion`], [`StrictEnum`]) and runtime type metadata.

use alloc::collections::BTreeSet;
use alloc::string::String;
use core::any;
use core::fmt::{Debug, Display};
use core::marker::PhantomData;

use crate::{
    IDENT_MAX_LEN, IoError, LIB_EMBEDDED, LibName, Primitive, TypeName, TypedWrite, VariantName,
};

/// Sanitizes a raw Rust `core::any::type_name` string into a valid strict [`TypeName`] string.
///
/// Strips module paths, lifetimes, punctuation, and non-ASCII-alphanumeric characters, ensures the
/// leading character is an uppercase ASCII letter (capitalizing a leading lowercase letter or
/// prefixing `'T'` otherwise), and truncates the result to [`IDENT_MAX_LEN`] bytes.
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

/// Returns a condensed ASCII identifier stem for Rust type `T` derived from
/// [`core::any::type_name`], stripping module prefixes, lifetimes, and punctuation and truncating
/// to [`IDENT_MAX_LEN`] bytes.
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

/// Helper used by `#[derive(StrictType)]` to assemble monomorphized [`TypeName`]s for generic
/// types.
#[doc(hidden)]
pub struct TypeNameBuilder(String);

impl TypeNameBuilder {
    /// Starts building a generic [`TypeName`] from `base`.
    #[inline]
    pub fn new(base: &'static str) -> Self { Self(String::from(base)) }

    /// Appends the strict type name (or sanitized Rust type name if unnamed) of type parameter `T`.
    #[inline]
    pub fn push_strict<T: StrictType>(mut self) -> Self {
        match T::strict_name() {
            Some(tn) => self.0.push_str(tn.as_str()),
            None => self.0.push_str(&type_name::<T>()),
        }
        self
    }

    /// Appends the condensed Rust [`type_name`] of non-strict type parameter `T`.
    #[inline]
    pub fn push_raw<T: ?Sized>(mut self) -> Self {
        self.0.push_str(&type_name::<T>());
        self
    }

    /// Appends a formatted `const` generic argument `val`.
    #[inline]
    pub fn push_const<T: Display>(mut self, val: T) -> Self {
        use core::fmt::Write as _;
        let _ = write!(&mut self.0, "{val}");
        self
    }

    /// Finalizes and validates the composed [`TypeName`], truncating to [`IDENT_MAX_LEN`] bytes.
    #[inline]
    pub fn finish(mut self) -> TypeName {
        self.0.truncate(IDENT_MAX_LEN);
        TypeName::try_from(self.0).expect("valid composed generic TypeName")
    }
}

/// Error returned when converting an unrecognized discriminant or variant name into a strict enum
/// or union.
#[derive(Clone, Eq, PartialEq, Debug, Display, Error)]
#[display("unexpected variant {1} for enum or union {0:?}")]
pub struct VariantError<V: Debug + Display>(pub Option<String>, pub V);

impl<V: Debug + Display> VariantError<V> {
    /// Constructs a [`VariantError`] tagged with the condensed Rust [`type_name`] of `T`.
    pub fn with<T>(val: V) -> Self { VariantError(Some(type_name::<T>()), val) }
    /// Constructs a [`VariantError`] tagged with an explicit type `name`.
    pub fn typed(name: impl Into<String>, val: V) -> Self { VariantError(Some(name.into()), val) }
    /// Constructs a [`VariantError`] without an associated type name.
    pub fn untyped(val: V) -> Self { VariantError(None, val) }
}

/// Constructs a valid placeholder ("dumb") instance of a type for schema introspection.
///
/// Automatically implemented for all types implementing both [`StrictType`] and [`Default`]. Types
/// without a sensible `Default` (such as [`NonEmptyAscii`](crate::NonEmptyAscii) containers or
/// enums without a default variant) implement or `#[derive(StrictDumb)]` directly.
pub trait StrictDumb: Sized {
    /// Returns a placeholder value used to traverse the type's structure during schema building.
    fn strict_dumb() -> Self;
}

impl<T> StrictDumb for T
where T: StrictType + Default
{
    fn strict_dumb() -> T { T::default() }
}

/// Core trait associating a Rust type with a strict type library and structural schema builder.
pub trait StrictType: Sized {
    /// Name of the strict library defining this type, or [`LIB_EMBEDDED`] (`"_"`) for anonymous
    /// built-in/collection types.
    const STRICT_LIB_NAME: &'static str;
    #[doc(hidden)]
    const IS_U8: bool = false;
    /// Returns the strict [`TypeName`] of this type, or `None` for anonymous embedded types (such
    /// as tuples, arrays, `Option<T>`, and confined collections).
    fn strict_name() -> Option<TypeName> {
        Some(tn!(sanitize_type_ident(any::type_name::<Self>())))
    }
    /// Reports the structural definition (and/or value) of `self` into a [`TypedWrite`] builder.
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

/// Marker trait for strict product types (non-empty tuples/newtypes and named structs).
pub trait StrictProduct: StrictType + StrictDumb {}

/// Strict unnamed product type (tuple or newtype) with at least one non-skipped field.
pub trait StrictTuple: StrictProduct {
    /// Number of non-skipped positional fields (`1..=255`).
    const FIELD_COUNT: u8;

    /// Panics if [`Self::FIELD_COUNT`] is zero.
    fn strict_check_fields() {
        let name = Self::strict_name().unwrap_or(tn!("__unnamed"));
        assert_ne!(
            Self::FIELD_COUNT,
            0,
            "tuple type {} does not contain a single field defined",
            name
        );
    }

    /// Validates field invariants and returns runtime [`TypeInfo`] metadata for this tuple type.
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

/// Strict named product type (struct) with `1..=255` uniquely named fields.
pub trait StrictStruct: StrictProduct {
    /// Ordered list of strict field names declared on this struct.
    const ALL_FIELDS: &'static [&'static str];

    /// Panics if [`Self::ALL_FIELDS`] is empty or contains duplicate field names.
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

    /// Validates field invariants and returns runtime [`TypeInfo`] metadata for this struct type.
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

/// Base trait for strict sum types (both primitive enums and tagged unions).
pub trait StrictSum: StrictType {
    /// Exhaustive list of `(tag, name)` pairs for all variants of this sum type.
    const ALL_VARIANTS: &'static [(u8, &'static str)];

    /// Panics if [`Self::ALL_VARIANTS`] is empty or contains duplicate variant tags or names.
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

    /// Looks up the validated [`VariantName`] corresponding to numeric `tag`, if defined.
    #[inline]
    fn variant_name_by_tag(tag: u8) -> Option<VariantName> {
        Self::ALL_VARIANTS
            .iter()
            .find(|(n, _)| *n == tag)
            .map(|(_, variant_name)| VariantName::from_static(variant_name))
    }

    /// Returns the `u8` tag discriminant of the active variant of `self`.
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

    /// Returns the strict variant name of the active variant of `self`.
    fn variant_name(&self) -> &'static str;
}

/// Strict sum type whose variants may carry associated data (tagged union).
pub trait StrictUnion: StrictSum + StrictDumb {
    /// Validates variant invariants and returns runtime [`TypeInfo`] metadata for this union type.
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

/// Strict unit-only sum type convertible to and from a `u8` discriminant tag.
pub trait StrictEnum
where
    Self: StrictSum + Copy + TryFrom<u8>,
    u8: From<Self>,
{
    /// Resolves a strict enum value from its [`VariantName`].
    fn from_variant_name(name: &VariantName) -> Result<Self, VariantError<&VariantName>> {
        for (tag, n) in Self::ALL_VARIANTS {
            if *n == name.as_str() {
                return Self::try_from(*tag).map_err(|_| VariantError::with::<Self>(name));
            }
        }
        Err(VariantError::with::<Self>(name))
    }

    /// Validates variant invariants and returns runtime [`TypeInfo`] metadata for this enum type.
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

/// Structural category of a Rust [`StrictType`] implementation.
pub enum TypeClass {
    /// Built-in primitive or embedded collection type.
    Embedded,
    /// Unit-only enum with `(tag, variant_name)` descriptors.
    Enum(&'static [(u8, &'static str)]),
    /// Tagged union with `(tag, variant_name)` descriptors.
    Union(&'static [(u8, &'static str)]),
    /// Positional tuple or newtype with its field count.
    Tuple(u8),
    /// Named-field struct with its ordered field names.
    Struct(&'static [&'static str]),
}

/// Runtime descriptor bundling library origin, optional [`TypeName`], [`TypeClass`], and
/// placeholder instance for a [`StrictType`] `T`.
pub struct TypeInfo<T: StrictType> {
    /// Library defining `T`.
    pub lib: LibName,
    /// Strict type name of `T`, or `None` if anonymous/embedded.
    pub name: Option<TypeName>,
    /// Algebraic [`TypeClass`] of `T`.
    pub cls: TypeClass,
    /// Placeholder value of `T`.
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
