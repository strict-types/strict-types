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

//! Strict type AST definitions ([`Ty`], [`Cls`], [`Field`], [`NamedFields`], [`UnnamedFields`],
//! [`EnumVariants`], [`UnionVariants`], [`ItemCase`]) parameterized over [`TypeRef`].

use alloc::collections::{BTreeMap, BTreeSet, btree_map, btree_set};
use alloc::vec::{self, Vec};
use core::fmt::{self, Debug, Display, Formatter};
use core::ops::Deref;
use core::slice;

use amplify::Wrapper;
use amplify::confined::{self, Confined, NonEmptyOrdMap, NonEmptyOrdSet, NonEmptyVec};

use crate::ast::Iter;
use crate::{
    FieldName, Primitive, STRICT_TYPES_LIB, Sizing, StrictDecode, StrictDumb, StrictEncode,
    StrictType, Variant, VariantName,
};

/// Glue for constructing ASTs parameterized over subtype reference representations (such as
/// [`TranspileRef`](crate::TranspileRef), [`LibRef`](crate::LibRef), or [`SemId`](crate::SemId)).
pub trait TypeRef:
    Clone + StrictType + StrictEncode + StrictDecode + StrictDumb + Eq + Debug + Sized
{
    /// Returns a direct reference to an inline [`Ty`], if this reference embeds one.
    fn as_ty(&self) -> Option<&Ty<Self>> { None }
    /// Returns an iterator over immediate child type references when this reference embeds a
    /// [`Ty`].
    fn type_refs(&self) -> Iter<'_, Self> { Iter::from(self) }

    /// Returns `true` if this reference embeds a multi-field product or sum type requiring
    /// parenthesization in symbolic formatting.
    fn is_compound(&self) -> bool { false }
    /// Returns `true` if this reference represents `Byte` or `U8`.
    fn is_byte(&self) -> bool { false }
    /// Returns `true` if this reference represents a Unicode character (`Ty::UnicodeChar`).
    fn is_unicode_char(&self) -> bool { false }
}

/// Extension of [`TypeRef`] providing constructors for built-in byte and Unicode character
/// references.
pub trait PrimitiveRef: TypeRef {
    /// Returns the reference representing [`Primitive::BYTE`].
    fn byte() -> Self;
    /// Returns the reference representing [`Ty::UnicodeChar`].
    fn unicode_char() -> Self;
}

/// High-level structural class of a strict [`Ty`] definition.
#[derive(Copy, Clone, Eq, PartialEq, Debug, Display)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = repr, into_u8, try_from_u8, crate)]
#[display(lowercase)]
#[repr(u8)]
pub enum Cls {
    /// Fixed-size built-in primitive (`Unit`, `Byte`, integer, or float).
    #[strict_type(dumb)]
    Primitive = 0,
    /// Variable-length UTF-8 Unicode scalar character.
    Unicode = 1,
    /// Restricted-charset ASCII string.
    AsciiStr = 2,
    /// Unit-only enumeration of `u8` tags.
    Enum = 3,
    /// Tagged union with per-variant payload types.
    Union = 4,
    /// Product type with named fields.
    Struct = 5,
    /// Product type with unnamed positional fields.
    Tuple = 6,
    /// Fixed-length homogeneous array (`[T ^ N]`).
    Array = 7,
    /// Variable-length confined list (`[T ^ min..max]`).
    List = 8,
    /// Variable-length confined ordered set (`{T ^ min..max}`).
    Set = 9,
    /// Variable-length confined ordered map (`{K -> ^ min..max V}`).
    Map = 10,
}

impl Cls {
    /// Exhaustive list of all 11 [`Cls`] variants in discriminant order.
    pub const ALL: [Cls; 11] = [
        Cls::Primitive,
        Cls::Unicode,
        Cls::AsciiStr,
        Cls::Enum,
        Cls::Union,
        Cls::Struct,
        Cls::Tuple,
        Cls::Array,
        Cls::List,
        Cls::Set,
        Cls::Map,
    ];
}

impl<Ref: TypeRef> Ty<Ref> {
    /// Returns the [`Cls`] category of this [`Ty`] node.
    pub const fn cls(&self) -> Cls {
        match self {
            Ty::Primitive(_) => Cls::Primitive,
            Ty::Enum(_) => Cls::Enum,
            Ty::Union(_) => Cls::Union,
            Ty::Struct(_) => Cls::Struct,
            Ty::Tuple(_) => Cls::Tuple,
            Ty::Array(_, _) => Cls::Array,
            Ty::UnicodeChar => Cls::Unicode,
            Ty::List(_, _) => Cls::List,
            Ty::Set(_, _) => Cls::Set,
            Ty::Map(_, _, _) => Cls::Map,
        }
    }
}

/// Generalized algebraic data type (GADT) AST node parameterized over subtype reference `Ref`.
#[derive(Clone, PartialEq, Eq, Debug, From)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = custom, crate)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum Ty<Ref: TypeRef> {
    /// Built-in fixed-width primitive (`Unit`, `Byte`, integer, or float).
    #[strict_type(tag = 0)]
    #[from]
    Primitive(Primitive),

    /// Single Unicode scalar character (`Unicode`).
    ///
    /// We use separate type since unlike primitive it has variable length.
    /// While unicode character can be expressed as a composite type, it will be very verbose
    /// expression (union with 256 variants), so instead we built it in.
    #[strict_type(tag = 1, rename = "unicode", dumb)]
    UnicodeChar,

    /// Unit-only enumeration of `1..=255` named `u8` tag variants.
    #[strict_type(tag = 3)]
    #[from]
    Enum(EnumVariants),

    /// Tagged union of `1..=255` variants with associated payload types.
    #[strict_type(tag = 4)]
    #[from]
    Union(UnionVariants<Ref>),

    /// Unnamed product (tuple or newtype) of `1..=255` positional fields.
    #[strict_type(tag = 5)]
    #[from]
    Tuple(UnnamedFields<Ref>),

    /// Named product (struct) of `1..=255` uniquely named fields.
    #[strict_type(tag = 6)]
    #[from]
    Struct(NamedFields<Ref>),

    /// Fixed-size homogeneous array of `1..=65_535` (`u16`) elements.
    #[strict_type(tag = 7)]
    Array(Ref, u16),

    /// Confined variable-length sequence of elements bounded by [`Sizing`].
    #[strict_type(tag = 8)]
    List(Ref, Sizing),

    /// Confined variable-length ordered set of unique elements bounded by [`Sizing`].
    #[strict_type(tag = 9)]
    Set(Ref, Sizing),

    /// Confined variable-length ordered key-value map bounded by [`Sizing`].
    #[strict_type(tag = 10)]
    Map(Ref, Ref, Sizing),
}

impl<Ref: TypeRef> Ty<Ref> {
    /// Unit type (`()`).
    pub const UNIT: Ty<Ref> = Ty::Primitive(Primitive::UNIT);
    /// Raw untyped byte (`Byte`).
    pub const BYTE: Ty<Ref> = Ty::Primitive(Primitive::BYTE);

    /// 8-bit unsigned integer (`U8`).
    pub const U8: Ty<Ref> = Ty::Primitive(Primitive::U8);
    /// 16-bit unsigned integer (`U16`).
    pub const U16: Ty<Ref> = Ty::Primitive(Primitive::U16);
    /// 24-bit unsigned integer (`U24`).
    pub const U24: Ty<Ref> = Ty::Primitive(Primitive::U24);
    /// 32-bit unsigned integer (`U32`).
    pub const U32: Ty<Ref> = Ty::Primitive(Primitive::U32);
    /// 40-bit unsigned integer (`U40`).
    pub const U40: Ty<Ref> = Ty::Primitive(Primitive::U40);
    /// 48-bit unsigned integer (`U48`).
    pub const U48: Ty<Ref> = Ty::Primitive(Primitive::U48);
    /// 56-bit unsigned integer (`U56`).
    pub const U56: Ty<Ref> = Ty::Primitive(Primitive::U56);
    /// 64-bit unsigned integer (`U64`).
    pub const U64: Ty<Ref> = Ty::Primitive(Primitive::U64);
    /// 128-bit unsigned integer (`U128`).
    pub const U128: Ty<Ref> = Ty::Primitive(Primitive::U128);
    /// 256-bit unsigned integer (`U256`).
    pub const U256: Ty<Ref> = Ty::Primitive(Primitive::U256);
    /// 512-bit unsigned integer (`U512`).
    pub const U512: Ty<Ref> = Ty::Primitive(Primitive::U512);
    /// 1024-bit unsigned integer (`U1024`).
    pub const U1024: Ty<Ref> = Ty::Primitive(Primitive::U1024);

    /// 8-bit signed integer (`I8`).
    pub const I8: Ty<Ref> = Ty::Primitive(Primitive::I8);
    /// 16-bit signed integer (`I16`).
    pub const I16: Ty<Ref> = Ty::Primitive(Primitive::I16);
    /// 24-bit signed integer (`I24`).
    pub const I24: Ty<Ref> = Ty::Primitive(Primitive::I24);
    /// 32-bit signed integer (`I32`).
    pub const I32: Ty<Ref> = Ty::Primitive(Primitive::I32);
    /// 64-bit signed integer (`I64`).
    pub const I64: Ty<Ref> = Ty::Primitive(Primitive::I64);
    /// 128-bit signed integer (`I128`).
    pub const I128: Ty<Ref> = Ty::Primitive(Primitive::I128);
    /// 256-bit signed integer (`I256`).
    pub const I256: Ty<Ref> = Ty::Primitive(Primitive::I256);
    /// 512-bit signed integer (`I512`).
    pub const I512: Ty<Ref> = Ty::Primitive(Primitive::I512);
    /// 1024-bit signed integer (`I1024`).
    pub const I1024: Ty<Ref> = Ty::Primitive(Primitive::I1024);

    /// Brain floating-point 16-bit number (`F16b`).
    pub const F16B: Ty<Ref> = Ty::Primitive(Primitive::F16B);
    /// IEEE 754 half-precision floating-point number (`F16`).
    pub const F16: Ty<Ref> = Ty::Primitive(Primitive::F16);
    /// IEEE 754 single-precision floating-point number (`F32`).
    pub const F32: Ty<Ref> = Ty::Primitive(Primitive::F32);
    /// IEEE 754 double-precision floating-point number (`F64`).
    pub const F64: Ty<Ref> = Ty::Primitive(Primitive::F64);
    /// x87 80-bit extended-precision floating-point number (`F80`).
    pub const F80: Ty<Ref> = Ty::Primitive(Primitive::F80);
    /// IEEE 754 quadruple-precision floating-point number (`F128`).
    pub const F128: Ty<Ref> = Ty::Primitive(Primitive::F128);
    /// IEEE 754 octuple-precision floating-point number (`F256`).
    pub const F256: Ty<Ref> = Ty::Primitive(Primitive::F256);

    /// Single Unicode character (`Unicode`).
    pub const UNICODE: Ty<Ref> = Ty::UnicodeChar;

    /// Constructs a [`Ty::Enum`] from `variants`.
    pub fn enumerate(variants: EnumVariants) -> Self { Ty::Enum(variants) }
    /// Constructs a [`Ty::Union`] from `variants`.
    pub fn union(variants: UnionVariants<Ref>) -> Self { Ty::Union(variants) }
    /// Constructs a [`Ty::Struct`] from named `fields`.
    pub fn struc(fields: NamedFields<Ref>) -> Self { Ty::Struct(fields) }
    /// Constructs a [`Ty::Tuple`] from unnamed `fields`.
    pub fn tuple(fields: UnnamedFields<Ref>) -> Self { Ty::Tuple(fields) }

    /// Constructs a [`Ty::List`] of element type `ty` confined by `sizing`.
    pub fn list(ty: Ref, sizing: Sizing) -> Self { Ty::List(ty, sizing) }
    /// Constructs a [`Ty::Set`] of element type `ty` confined by `sizing`.
    pub fn set(ty: Ref, sizing: Sizing) -> Self { Ty::Set(ty, sizing) }
    /// Constructs a [`Ty::Map`] of `key` to `val` confined by `sizing`.
    pub fn map(key: Ref, val: Ref, sizing: Sizing) -> Self { Ty::Map(key, val, sizing) }

    /// Returns `true` if this type represents an ASCII character set enum (either printable ASCII
    /// subset in `32..=127` or the full 128-entry `Std.Ascii` enum).
    pub fn is_char_enum(&self) -> bool {
        if let Ty::Tuple(fields) = self {
            fields
                .first()
                .as_ty()
                .map(Self::is_char_enum)
                .unwrap_or_default()
        } else if let Ty::Enum(variants) = self {
            variants
                .iter()
                .all(|variant| (32..=127).contains(&variant.tag))
                || (variants.len() == 128
                    && variants
                        .first()
                        .is_some_and(|v| v.tag == 0 && v.name.as_str() == "nul")
                    && variants
                        .last()
                        .is_some_and(|v| v.tag == 127 && v.name.as_str() == "del"))
        } else {
            false
        }
    }
    /// Returns `true` if this type is a multi-field tuple/struct or an enum/union.
    pub fn is_compound(&self) -> bool {
        match self {
            Ty::Tuple(fields) if fields.len() > 1 => true,
            Ty::Struct(fields) if fields.len() > 1 => true,
            Ty::Enum(_) | Ty::Union(_) => true,
            _ => false,
        }
    }
    /// Returns `true` if this type is [`Ty::Primitive`] or [`Ty::UnicodeChar`].
    pub fn is_primitive(&self) -> bool { matches!(self, Ty::Primitive(_) | Ty::UnicodeChar) }
    /// Returns `true` if this type is [`Ty::Array`], [`Ty::List`], [`Ty::Set`], or [`Ty::Map`].
    pub fn is_collection(&self) -> bool {
        matches!(
            self,
            Ty::Array(..) | Ty::List(..) | Ty::Set(..) | Ty::Map(..)
        )
    }

    /// Returns `true` if this type is a single-field [`Ty::Tuple`] (newtype wrapper).
    pub fn is_newtype(&self) -> bool { matches!(self, Ty::Tuple(fields) if fields.len() == 1) }
    /// Returns `true` if this type is a fixed-size [`Ty::Array`] of bytes.
    pub fn is_byte_array(&self) -> bool { matches!(self, Ty::Array(ty, _) if ty.is_byte()) }
    /// Returns `true` if this type has the canonical `Option` union layout (`none#0 | some#1 T`).
    pub fn is_option(&self) -> bool { self.as_some().is_some() }
    /// If this type has the canonical `Option` union layout, returns a reference to its `some`
    /// payload type.
    pub fn as_some(&self) -> Option<&Ref> {
        match self {
            Ty::Union(variants)
                if variants.len() == 2
                    && variants.unwrap_first().name == vname!("none")
                    && variants.unwrap_first().tag == 0
                    && variants.unwrap_last().name == vname!("some")
                    && variants.unwrap_last().tag == 1 =>
            {
                Some(variants.last_key_value().unwrap().1)
            }
            _ => None,
        }
    }

    /// If this type is a 1-element [`Ty::Tuple`] wrapping an inline [`Ty`], returns the inner
    /// [`Ty`].
    pub fn as_wrapped_ty(&self) -> Option<&Ty<Ref>> {
        if let Ty::Tuple(fields) = self
            && fields.len() == 1
        {
            return fields.first().as_ty();
        }
        None
    }
}

impl<Ref: TypeRef> Display for Ty<Ref>
where Ref: Display
{
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Ty::Primitive(prim) => Display::fmt(prim, f),
            Ty::Enum(vars) => Display::fmt(vars, f),
            Ty::Union(fields) if self.is_option() => {
                let variant = fields.get(&Variant::some()).expect("optional");
                Display::fmt(variant, f)?;
                f.write_str("?")
            }
            Ty::Union(fields) => Display::fmt(fields, f),
            Ty::Struct(fields) => Display::fmt(fields, f),
            Ty::Tuple(fields) => Display::fmt(fields, f),
            Ty::Array(ty, len) => {
                f.write_str("[")?;
                Display::fmt(ty, f)?;
                write!(f, " ^ {len}]")
            }
            Ty::UnicodeChar => f.write_str("Unicode"),
            Ty::List(ty, sizing) => {
                f.write_str("[")?;
                Display::fmt(ty, f)?;
                write!(f, "{sizing}]")
            }
            Ty::Set(ty, sizing) => {
                f.write_str("{")?;
                Display::fmt(ty, f)?;
                write!(f, "{sizing}}}")
            }
            Ty::Map(key, ty, sizing) => {
                write!(f, "{{{key} ->{sizing} ")?;
                Display::fmt(ty, f)?;
                f.write_str("}")
            }
        }
    }
}

/// Structural role of a child subtype within an enclosing [`Ty`] node.
#[derive(Clone, Eq, PartialEq, Hash, Debug)]
#[derive(StrictType, StrictDumb, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = custom, crate)]
pub enum ItemCase {
    /// Positional field at index `0..=254` inside a [`Ty::Tuple`].
    #[strict_type(tag = 0)]
    UnnamedField(u8),
    /// Named field `(pos, name)` inside a [`Ty::Struct`].
    #[strict_type(tag = 1)]
    NamedField(u8, FieldName),
    /// Tagged variant `(tag, name)` inside a [`Ty::Union`].
    #[strict_type(tag = 2)]
    UnionVariant(u8, VariantName),
    /// Element type of a [`Ty::Array`].
    #[strict_type(tag = 0x10, dumb)]
    ArrayItem,
    /// Element type of a [`Ty::List`].
    #[strict_type(tag = 0x11)]
    ListItem,
    /// Element type of a [`Ty::Set`].
    #[strict_type(tag = 0x12)]
    SetItem,
    /// Key type of a [`Ty::Map`].
    #[strict_type(tag = 0x13)]
    MapKey,
    /// Value type of a [`Ty::Map`].
    #[strict_type(tag = 0x14)]
    MapValue,
}

impl<Ref: TypeRef> Ty<Ref> {
    /// Returns the child subtype reference at ordinal child position `pos`, if any.
    pub fn ty_at(&self, pos: u8) -> Option<&Ref> {
        match self {
            Ty::Union(fields) => fields.ty_by_pos(pos),
            Ty::Struct(fields) => fields.ty_by_pos(pos),
            Ty::Tuple(fields) => fields.ty_by_pos(pos),
            Ty::Array(ty, _) | Ty::List(ty, _) | Ty::Set(ty, _) | Ty::Map(ty, _, _) if pos == 0 => {
                Some(ty)
            }
            Ty::Map(_, ty, _) if pos == 1 => Some(ty),
            _ => None,
        }
    }

    /// Returns the [`ItemCase`] describing the child subtype at ordinal child position `pos`, if
    /// any.
    pub fn case_at(&self, pos: u8) -> Option<ItemCase> {
        match self {
            Ty::Union(fields) => fields
                .iter()
                .nth(pos as usize)
                .map(|(variant, _)| ItemCase::UnionVariant(variant.tag, variant.name.clone())),
            Ty::Struct(fields) => fields
                .get(pos as usize)
                .map(|field| ItemCase::NamedField(pos, field.name.clone())),
            Ty::Tuple(fields) if pos < fields.len_u8() => Some(ItemCase::UnnamedField(pos)),
            Ty::Array(_, _) if pos == 0 => Some(ItemCase::ArrayItem),
            Ty::List(_, _) if pos == 0 => Some(ItemCase::ListItem),
            Ty::Set(_, _) if pos == 0 => Some(ItemCase::SetItem),
            Ty::Map(_, _, _) if pos == 0 => Some(ItemCase::MapKey),
            Ty::Map(_, _, _) if pos == 1 => Some(ItemCase::MapValue),
            _ => None,
        }
    }

    /// Returns `true` if `self` is [`Ty::BYTE`] or [`Ty::U8`].
    pub fn is_byte(&self) -> bool { matches!(self, x if x == &Ty::BYTE || x == &Ty::U8) }
    /// Returns `true` if `self` is [`Ty::UNICODE`] (`Ty::UnicodeChar`).
    pub fn is_unicode_char(&self) -> bool { matches!(self, x if x == &Ty::UNICODE) }
}

/// Named field inside a strict [`Ty::Struct`] (`NamedFields`).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Field<Ref: TypeRef> {
    /// Strict field identifier.
    pub name: FieldName,
    /// Field type reference.
    pub ty: Ref,
}

impl<Ref: TypeRef> Display for Field<Ref>
where Ref: Display
{
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.name, f)?;
        f.write_str(" ")?;
        Display::fmt(&self.ty, f)
    }
}

/// Non-empty ordered list (`1..=255`) of uniquely named [`Field`]s belonging to a [`Ty::Struct`].
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, From)]
#[derive(StrictDumb, StrictType, StrictEncode)]
#[strict_type(lib = STRICT_TYPES_LIB, dumb = fields!("dumb" => Ref::strict_dumb()), crate)]
#[cfg_attr(feature = "serde", derive(Serialize), serde(transparent))]
pub struct NamedFields<Ref: TypeRef>(
    #[from] pub(super) NonEmptyVec<Field<Ref>, { u8::MAX as usize }>,
);

impl<Ref: TypeRef> Wrapper for NamedFields<Ref> {
    type Inner = NonEmptyVec<Field<Ref>, { u8::MAX as usize }>;

    fn from_inner(inner: Self::Inner) -> Self { Self(inner) }

    fn as_inner(&self) -> &Self::Inner { &self.0 }

    fn into_inner(self) -> Self::Inner { self.0 }
}

impl<Ref: TypeRef> Deref for NamedFields<Ref> {
    type Target = NonEmptyVec<Field<Ref>, { u8::MAX as usize }>;

    fn deref(&self) -> &Self::Target { &self.0 }
}

impl<Ref: TypeRef> TryFrom<Vec<Field<Ref>>> for NamedFields<Ref> {
    type Error = confined::Error;

    fn try_from(inner: Vec<Field<Ref>>) -> Result<Self, Self::Error> {
        Confined::try_from(inner).map(NamedFields::from)
    }
}

impl<Ref: TypeRef> IntoIterator for NamedFields<Ref> {
    type Item = Field<Ref>;
    type IntoIter = vec::IntoIter<Field<Ref>>;

    fn into_iter(self) -> Self::IntoIter { self.0.into_iter() }
}

impl<'a, Ref: TypeRef> IntoIterator for &'a NamedFields<Ref> {
    type Item = &'a Field<Ref>;
    type IntoIter = slice::Iter<'a, Field<Ref>>;

    fn into_iter(self) -> Self::IntoIter { self.0.iter() }
}

impl<Ref: TypeRef> NamedFields<Ref> {
    /// Releases confinement and returns the underlying `Vec<Field<Ref>>`.
    pub fn into_inner(self) -> Vec<Field<Ref>> { self.0.release() }

    /// Returns the field type reference at 0-based field index `pos`, if in bounds.
    pub fn ty_by_pos(&self, pos: u8) -> Option<&Ref> { self.0.get(pos as usize).map(|f| &f.ty) }
    /// Looks up a field's type reference by its [`FieldName`].
    pub fn ty_by_name(&self, name: &FieldName) -> Option<&Ref> {
        self.0.iter().find(|f| &f.name == name).map(|f| &f.ty)
    }
}

impl<Ref: TypeRef> Display for NamedFields<Ref>
where Ref: Display
{
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let len = self.len();
        let mut iter = self.iter();
        let last = iter.next_back();
        for field in iter {
            Display::fmt(field, f)?;
            if len >= 3 {
                f.write_str("\n                       , ")?;
            } else {
                f.write_str(", ")?;
            }
        }
        if let Some(field) = last {
            Display::fmt(field, f)?;
        }
        Ok(())
    }
}

/// Non-empty positional list (`1..=255`) of unnamed field type references belonging to a
/// [`Ty::Tuple`].
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, From)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, dumb = fields!(Ref::strict_dumb()), crate)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(transparent))]
pub struct UnnamedFields<Ref: TypeRef>(#[from] NonEmptyVec<Ref, { u8::MAX as usize }>);

impl<Ref: TypeRef> Wrapper for UnnamedFields<Ref> {
    type Inner = NonEmptyVec<Ref, { u8::MAX as usize }>;

    fn from_inner(inner: Self::Inner) -> Self { Self(inner) }

    fn as_inner(&self) -> &Self::Inner { &self.0 }

    fn into_inner(self) -> Self::Inner { self.0 }
}

impl<Ref: TypeRef> Deref for UnnamedFields<Ref> {
    type Target = NonEmptyVec<Ref, { u8::MAX as usize }>;

    fn deref(&self) -> &Self::Target { &self.0 }
}

impl<Ref: TypeRef> TryFrom<Vec<Ref>> for UnnamedFields<Ref> {
    type Error = confined::Error;

    fn try_from(inner: Vec<Ref>) -> Result<Self, Self::Error> {
        Confined::try_from(inner).map(UnnamedFields::from)
    }
}

impl<Ref: TypeRef> IntoIterator for UnnamedFields<Ref> {
    type Item = Ref;
    type IntoIter = vec::IntoIter<Ref>;

    fn into_iter(self) -> Self::IntoIter { self.0.into_iter() }
}

impl<'a, Ref: TypeRef> IntoIterator for &'a UnnamedFields<Ref> {
    type Item = &'a Ref;
    type IntoIter = slice::Iter<'a, Ref>;

    fn into_iter(self) -> Self::IntoIter { self.0.iter() }
}

impl<Ref: TypeRef> UnnamedFields<Ref> {
    /// Releases confinement and returns the underlying `Vec<Ref>`.
    pub fn into_inner(self) -> Vec<Ref> { self.0.release() }

    /// Returns the field type reference at 0-based tuple index `pos`, if in bounds.
    pub fn ty_by_pos(&self, pos: u8) -> Option<&Ref> { self.0.get(pos as usize) }
}

impl<Ref: TypeRef> Display for UnnamedFields<Ref>
where Ref: Display
{
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let mut iter = self.iter();
        let last = iter.next_back();
        for ty in iter {
            Display::fmt(ty, f)?;
            f.write_str(", ")?;
        }
        if let Some(ty) = last {
            Display::fmt(ty, f)?;
        }
        Ok(())
    }
}

/// Non-empty tag-ordered map (`1..=255`) of [`Variant`]s to payload type references in a
/// [`Ty::Union`].
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, From)]
#[derive(StrictDumb)]
#[strict_type(lib = STRICT_TYPES_LIB, dumb = variants!("dumb" => Ref::strict_dumb()), crate)]
#[cfg_attr(feature = "serde", derive(Serialize), serde(transparent))]
pub struct UnionVariants<Ref: TypeRef>(
    #[from] pub(super) NonEmptyOrdMap<Variant, Ref, { u8::MAX as usize }>,
);

impl<Ref: TypeRef> Wrapper for UnionVariants<Ref> {
    type Inner = NonEmptyOrdMap<Variant, Ref, { u8::MAX as usize }>;

    fn from_inner(inner: Self::Inner) -> Self { Self(inner) }

    fn as_inner(&self) -> &Self::Inner { &self.0 }

    fn into_inner(self) -> Self::Inner { self.0 }
}

impl<Ref: TypeRef> Deref for UnionVariants<Ref> {
    type Target = NonEmptyOrdMap<Variant, Ref, { u8::MAX as usize }>;

    fn deref(&self) -> &Self::Target { &self.0 }
}

impl<Ref: TypeRef> TryFrom<BTreeMap<Variant, Ref>> for UnionVariants<Ref> {
    type Error = confined::Error;

    fn try_from(inner: BTreeMap<Variant, Ref>) -> Result<Self, Self::Error> {
        Confined::try_from(inner).map(UnionVariants::from)
    }
}

impl<Ref: TypeRef> IntoIterator for UnionVariants<Ref> {
    type Item = (Variant, Ref);
    type IntoIter = btree_map::IntoIter<Variant, Ref>;

    fn into_iter(self) -> Self::IntoIter { self.0.into_iter() }
}

impl<'a, Ref: TypeRef> IntoIterator for &'a UnionVariants<Ref> {
    type Item = (&'a Variant, &'a Ref);
    type IntoIter = btree_map::Iter<'a, Variant, Ref>;

    fn into_iter(self) -> Self::IntoIter { self.0.iter() }
}

impl<Ref: TypeRef> UnionVariants<Ref> {
    /// Releases confinement and returns the underlying `BTreeMap<Variant, Ref>`.
    pub fn into_inner(self) -> BTreeMap<Variant, Ref> { self.0.release() }

    /// Returns the variant with the lowest tag.
    pub fn unwrap_first(&self) -> &Variant { self.0.first_key_value().unwrap().0 }
    /// Returns the variant with the highest tag.
    pub fn unwrap_last(&self) -> &Variant { self.0.last_key_value().unwrap().0 }

    /// Consumes the map and returns an iterator over its [`Variant`] keys.
    pub fn into_keys(self) -> btree_map::IntoKeys<Variant, Ref> { self.0.release().into_keys() }

    /// Consumes the map and returns an iterator over its payload `Ref` values.
    pub fn into_values(self) -> btree_map::IntoValues<Variant, Ref> {
        self.0.release().into_values()
    }

    /// Returns `true` if a variant with discriminant `tag` exists.
    pub fn has_tag(&self, tag: u8) -> bool { self.0.keys().any(|v| v.tag == tag) }
    /// Looks up `(variant, ty)` by discriminant `tag`.
    pub fn by_tag(&self, tag: u8) -> Option<(&Variant, &Ref)> {
        self.0.iter().find(|(v, _)| v.tag == tag)
    }
    /// Looks up `(variant, ty)` by [`VariantName`].
    pub fn by_name(&self, name: &VariantName) -> Option<(&Variant, &Ref)> {
        self.0.iter().find(|(v, _)| &v.name == name)
    }
    /// Looks up a variant's payload type reference by [`VariantName`].
    pub fn ty_by_name(&self, name: &VariantName) -> Option<&Ref> {
        self.0
            .iter()
            .find(|(v, _)| &v.name == name)
            .map(|(_, ty)| ty)
    }
    /// Looks up a variant's payload type reference by discriminant `tag`.
    pub fn ty_by_tag(&self, tag: u8) -> Option<&Ref> {
        self.0.iter().find(|(v, _)| v.tag == tag).map(|(_, ty)| ty)
    }
    /// Returns the payload type reference at 0-based ordinal position `pos` in tag order.
    pub fn ty_by_pos(&self, pos: u8) -> Option<&Ref> { self.0.values().nth(pos as usize) }
    /// Looks up the `u8` discriminant tag for `name`.
    pub fn tag_by_name(&self, name: &VariantName) -> Option<u8> {
        self.0.keys().find(|v| &v.name == name).map(|v| v.tag)
    }
    /// Looks up the [`VariantName`] for discriminant `tag`.
    pub fn name_by_tag(&self, tag: u8) -> Option<&VariantName> {
        self.0.keys().find(|v| v.tag == tag).map(|v| &v.name)
    }
    /// Returns the [`VariantName`] at 0-based ordinal position `pos` in tag order.
    pub fn name_by_pos(&self, pos: u8) -> Option<&VariantName> {
        self.0.keys().nth(pos as usize).map(|v| &v.name)
    }
}

impl<Ref: TypeRef> Display for UnionVariants<Ref>
where Ref: Display
{
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let mut iter = self.iter();
        let last = iter.next_back();
        let mut last_tag = 0u8;
        for (variant, ty) in iter {
            write!(f, "{variant}")?;
            if last_tag != variant.tag {
                last_tag = variant.tag;
                write!(f, "~{last_tag} ")?;
            } else {
                f.write_str(" ")?;
            }
            last_tag = last_tag.saturating_add(1);
            if ty.is_compound() {
                f.write_str("(")?;
                Display::fmt(ty, f)?;
                f.write_str(")")?;
            } else {
                Display::fmt(ty, f)?;
            }
            write!(f, "\n                       | ")?;
        }
        if let Some((variant, ty)) = last {
            write!(f, "{variant}")?;
            if last_tag != variant.tag {
                last_tag = variant.tag;
                write!(f, "~{last_tag} ")?;
            } else {
                f.write_str(" ")?;
            }
            if ty.is_compound() {
                f.write_str("(")?;
                Display::fmt(ty, f)?;
                f.write_str(")")?;
            } else {
                Display::fmt(ty, f)?;
            }
            if self.len() == 1 {
                f.write_str(" | (|)")?;
            }
        } else {
            f.write_str("(|)")?;
        }
        Ok(())
    }
}

/// Non-empty tag-ordered set (`1..=255`) of unit [`Variant`]s belonging to a [`Ty::Enum`].
#[derive(Wrapper, Clone, PartialEq, Eq, PartialOrd, Ord, Debug, From)]
#[wrapper(Deref)]
#[derive(StrictDumb, StrictType, StrictEncode)]
#[strict_type(lib = STRICT_TYPES_LIB, dumb = variants!("dumb"), crate)]
#[cfg_attr(feature = "serde", derive(Serialize), serde(transparent))]
pub struct EnumVariants(#[from] pub(super) NonEmptyOrdSet<Variant, { u8::MAX as usize }>);

impl TryFrom<BTreeSet<Variant>> for EnumVariants {
    type Error = confined::Error;

    fn try_from(inner: BTreeSet<Variant>) -> Result<Self, Self::Error> {
        Confined::try_from(inner).map(EnumVariants::from)
    }
}

impl IntoIterator for EnumVariants {
    type Item = Variant;
    type IntoIter = btree_set::IntoIter<Variant>;

    fn into_iter(self) -> Self::IntoIter { self.0.into_iter() }
}

impl<'a> IntoIterator for &'a EnumVariants {
    type Item = &'a Variant;
    type IntoIter = btree_set::Iter<'a, Variant>;

    fn into_iter(self) -> Self::IntoIter { self.0.iter() }
}

impl EnumVariants {
    /// Releases confinement and returns the underlying `BTreeSet<Variant>`.
    pub fn into_inner(self) -> BTreeSet<Variant> { self.0.release() }

    /// Looks up the `u8` discriminant tag for `name`.
    pub fn tag_by_name(&self, name: &VariantName) -> Option<u8> {
        self.0.iter().find(|v| &v.name == name).map(|v| v.tag)
    }
    /// Looks up the [`VariantName`] for discriminant `tag`.
    pub fn name_by_tag(&self, tag: u8) -> Option<&VariantName> {
        self.0.iter().find(|v| v.tag == tag).map(|v| &v.name)
    }
    /// Returns `true` if a variant with discriminant `tag` exists.
    pub fn has_tag(&self, tag: u8) -> bool { self.0.iter().any(|v| v.tag == tag) }
    /// Returns `true` if a variant with `name` exists.
    pub fn has_name(&self, name: &VariantName) -> bool { self.0.iter().any(|v| &v.name == name) }
    /// Looks up a [`Variant`] by discriminant `tag`.
    pub fn by_tag(&self, tag: u8) -> Option<&Variant> { self.0.iter().find(|v| v.tag == tag) }
    /// Looks up a [`Variant`] by [`VariantName`].
    pub fn by_name(&self, name: &VariantName) -> Option<&Variant> {
        self.0.iter().find(|v| &v.name == name)
    }
}

impl Display for EnumVariants {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            return f.write_str("(|)");
        }
        let mut iter = self.iter();
        let mut last_tag = 0;
        if let Some(variant) = iter.next() {
            write!(f, "{variant}")?;
            if variant.tag != last_tag {
                last_tag = variant.tag;
                write!(f, "~{last_tag}")?;
            }
            last_tag = last_tag.saturating_add(1);
        }
        let mut chunk_size = None;
        if self.len() == 1 {
            f.write_str(" | (|)")?;
        }
        loop {
            for variant in iter.by_ref().take(chunk_size.unwrap_or(3)) {
                write!(f, " | {variant}")?;
                if variant.tag != last_tag {
                    last_tag = variant.tag;
                    write!(f, "~{last_tag}")?;
                }
                last_tag = last_tag.saturating_add(1);
            }
            chunk_size = Some(4);
            if iter.len() == 0 {
                break;
            }
            write!(f, "\n                      ")?;
        }
        writeln!(f)
    }
}

#[cfg(test)]
mod test {
    use alloc::string::ToString as _;
    use alloc::vec::Vec;

    use super::*;
    use crate::{SemId, TranspileRef};

    #[derive(
        Clone,
        Eq,
        PartialEq,
        Debug,
        Default,
        StrictType,
        StrictEncode,
        StrictDecode
    )]
    #[strict_type(lib = "TestRef", crate)]
    struct MinimalRef(u8);
    impl TypeRef for MinimalRef {}

    #[test]
    fn ty_predicates_wrappers_and_collection_accessors() {
        // Default TypeRef methods
        let mr = MinimalRef(0);
        assert_eq!(mr.as_ty(), None);
        assert_eq!(mr.type_refs().count(), 0);
        assert!(!mr.is_compound());
        assert!(!mr.is_byte());
        assert!(!mr.is_unicode_char());

        // Constructors and classification predicates
        let enum_printable: EnumVariants = {
            let mut s = BTreeSet::new();
            s.insert(Variant::named(b'A', vname!("a")));
            s.insert(Variant::named(b'B', vname!("b")));
            EnumVariants::try_from(s).unwrap()
        };
        let ty_enum = Ty::<SemId>::enumerate(enum_printable.clone());
        assert!(ty_enum.is_char_enum());
        assert!(ty_enum.is_compound());
        assert!(!ty_enum.is_primitive());
        assert!(!ty_enum.is_collection());

        // Full 128-variant ASCII enum (`0 = nul` .. `127 = del`) branch in `is_char_enum`
        let mut full_ascii = BTreeSet::new();
        full_ascii.insert(Variant::named(0, vname!("nul")));
        for tag in 1u8..127 {
            full_ascii.insert(Variant::named(tag, vname!("v_{}", tag)));
        }
        full_ascii.insert(Variant::named(127, vname!("del")));
        let ty_ascii_128 = Ty::<SemId>::enumerate(EnumVariants::try_from(full_ascii).unwrap());
        assert!(ty_ascii_128.is_char_enum());

        // 1-tuple wrapping char enum in `is_char_enum` and `as_wrapped_ty`
        let wrapped_char = Ty::<TranspileRef>::tuple(fields!(ty_enum_transpile()));
        assert!(wrapped_char.is_char_enum());
        assert!(wrapped_char.is_newtype());
        assert!(wrapped_char.as_wrapped_ty().is_some());
        assert!(!Ty::<SemId>::U8.is_char_enum());
        assert!(Ty::<SemId>::U8.is_primitive());
        assert!(Ty::<SemId>::UNICODE.is_primitive());
        assert!(Ty::<SemId>::UNICODE.is_unicode_char());
        assert!(Ty::<SemId>::BYTE.is_byte());
        assert!(Ty::<SemId>::U8.is_byte());

        let list_ty = Ty::<SemId>::list(SemId::U8, Sizing::U8);
        let set_ty = Ty::<SemId>::set(SemId::U8, Sizing::U8);
        let map_ty = Ty::<SemId>::map(SemId::U8, SemId::BYTE, Sizing::U8);
        let byte_arr = Ty::<SemId>::Array(SemId::BYTE, 32);
        assert!(list_ty.is_collection());
        assert!(set_ty.is_collection());
        assert!(map_ty.is_collection());
        assert!(byte_arr.is_collection());
        assert!(byte_arr.is_byte_array());

        // NamedFields Wrapper / Display / IntoIterator / accessors
        let nf: NamedFields<SemId> = fields!("first" => SemId::U8, "second" => SemId::BYTE);
        assert_eq!(
            nf.to_string(),
            alloc::format!("first {}, second {}", SemId::U8, SemId::BYTE)
        );
        let nf_inner = nf.as_inner().clone();
        let nf_rebuilt = NamedFields::from_inner(nf_inner);
        assert_eq!(nf_rebuilt.ty_by_pos(0), Some(&SemId::U8));
        assert_eq!(nf_rebuilt.ty_by_name(&fname!("first")), Some(&SemId::U8));
        let nf_vec: Vec<_> = nf_rebuilt.clone().into_inner();
        assert_eq!(nf_vec.len(), 2);
        let nf_iter_owned: Vec<_> = nf_rebuilt.clone().into_iter().collect();
        assert_eq!(nf_iter_owned.len(), 2);
        let _: <NamedFields<SemId> as Wrapper>::Inner = Wrapper::into_inner(nf_rebuilt);

        // UnnamedFields Wrapper / IntoIterator / into_inner
        let uf: UnnamedFields<SemId> = fields!(SemId::U8, SemId::BYTE);
        let uf_rebuilt = UnnamedFields::from_inner(uf.as_inner().clone());
        assert_eq!(uf_rebuilt.clone().into_inner().len(), 2);
        assert_eq!(uf_rebuilt.clone().into_iter().count(), 2);
        let _: <UnnamedFields<SemId> as Wrapper>::Inner = Wrapper::into_inner(uf_rebuilt);

        // UnionVariants accessors & single-variant / compound Display
        let single_uv: UnionVariants<TranspileRef> = variants!("only" => 5 => Ty::U8);
        assert!(single_uv.to_string().contains("only~5 U8 | (|)"));
        let compound_inner: TranspileRef =
            Ty::<TranspileRef>::tuple(fields!(Ty::U8.into(), Ty::U16.into())).into();
        let comp_uv: UnionVariants<TranspileRef> =
            variants!("first" => 0 => compound_inner.clone(), "second" => 4 => compound_inner);
        let comp_str = comp_uv.to_string();
        assert!(comp_str.contains("(U8, U16)"));
        assert!(comp_str.contains("second~4 (U8, U16)"));

        let uv_rebuilt = UnionVariants::from_inner(comp_uv.as_inner().clone());
        assert!(uv_rebuilt.has_tag(0));
        assert!(!uv_rebuilt.has_tag(2));
        assert!(uv_rebuilt.by_tag(4).is_some());
        assert!(uv_rebuilt.by_name(&vname!("first")).is_some());
        assert_eq!(uv_rebuilt.tag_by_name(&vname!("second")), Some(4));
        assert_eq!(uv_rebuilt.name_by_tag(4), Some(&vname!("second")));
        assert_eq!(uv_rebuilt.name_by_pos(0), Some(&vname!("first")));
        assert_eq!(uv_rebuilt.clone().into_keys().count(), 2);
        assert_eq!(uv_rebuilt.clone().into_values().count(), 2);
        assert_eq!(uv_rebuilt.clone().into_inner().len(), 2);
        let _: <UnionVariants<TranspileRef> as Wrapper>::Inner = Wrapper::into_inner(uv_rebuilt);

        // EnumVariants accessors & single-variant / non-zero tag Display
        let single_ev: EnumVariants = {
            let mut s = BTreeSet::new();
            s.insert(Variant::named(3, vname!("solo")));
            EnumVariants::try_from(s).unwrap()
        };
        assert_eq!(single_ev.to_string(), "solo~3 | (|)\n");
        assert_eq!(single_ev.tag_by_name(&vname!("solo")), Some(3));
        assert_eq!(single_ev.name_by_tag(3), Some(&vname!("solo")));
        assert!(single_ev.has_tag(3));
        assert!(single_ev.has_name(&vname!("solo")));
        assert!(single_ev.by_tag(3).is_some());
        assert!(single_ev.by_name(&vname!("solo")).is_some());
        assert_eq!(single_ev.into_inner().len(), 1);
        assert_eq!(enum_printable.into_iter().count(), 2);
    }

    fn ty_enum_transpile() -> TranspileRef {
        let mut s = BTreeSet::new();
        s.insert(Variant::named(b'a', vname!("a")));
        Ty::<TranspileRef>::enumerate(EnumVariants::try_from(s).unwrap()).into()
    }
}
