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

//! Cryptographic semantic type identifier ([`SemId`]) and tagged-SHA256 commitment trait
//! ([`SemCommit`]).

use core::fmt::{self, Display, Formatter};
use core::hash::Hash;
use core::str::FromStr;

use amplify::stringly::{impl_into_stringly_standard, impl_try_from_stringly_standard};
use amplify::{Bytes32, Wrapper};
use baid64::{Baid64ParseError, DisplayBaid64, FromBaid64Str};
use sha2::Digest;

use crate::ast::ty::{Field, UnionVariants, UnnamedFields};
use crate::ast::{EnumVariants, NamedFields, PrimitiveRef};
use crate::typelib::LibSubref;
use crate::{
    Cls, CommitConsume, FieldName, LibName, STRICT_TYPES_LIB, Sizing, Ty, TypeName, TypeRef,
    Variant, VariantName,
};

/// Semantic type id, which commits to the type memory layout, name and field/variant names.
#[derive(
    Wrapper, Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, From
)]
#[wrapper(Deref, BorrowSlice, Hex, Index, RangeOps)]
#[derive(StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(transparent))]
pub struct SemId(
    #[from]
    #[from([u8; 32])]
    Bytes32,
);

impl Default for SemId {
    /// Default implementation returns semantic id of a Unit type.
    fn default() -> Self { Self::UNIT }
}

impl DisplayBaid64 for SemId {
    const HRI: &'static str = "semid";
    const CHUNKING: bool = true;
    const PREFIX: bool = true;
    const EMBED_CHECKSUM: bool = false;
    const MNEMONIC: bool = true;
    fn to_baid64_payload(&self) -> [u8; 32] { self.to_byte_array() }
}
impl FromBaid64Str for SemId {}
impl FromStr for SemId {
    type Err = Baid64ParseError;
    fn from_str(s: &str) -> Result<Self, Self::Err> { Self::from_baid64_str(s) }
}
impl Display for SemId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result { self.fmt_baid64(f) }
}
impl_try_from_stringly_standard!(SemId);
impl_into_stringly_standard!(SemId);

/// Domain-separation tag (`"urn:ubideco:strict-types:typ:v01"`) used in SHA-256 midstate hashing
/// of [`SemId`] commitments.
pub const SEM_ID_TAG: [u8; 32] = *b"urn:ubideco:strict-types:typ:v01";
pub(crate) const SEM_ID_TAG_MID: [u8; 64] = [
    0x43, 0x1c, 0x70, 0x15, 0xc5, 0x87, 0xae, 0x05, 0x99, 0x39, 0xa7, 0x75, 0xca, 0x37, 0x84, 0xad,
    0x62, 0xb1, 0x74, 0xa7, 0x61, 0xd5, 0x58, 0xa4, 0xbe, 0x14, 0x19, 0x2f, 0x41, 0x66, 0xa1, 0xd8,
    0x43, 0x1c, 0x70, 0x15, 0xc5, 0x87, 0xae, 0x05, 0x99, 0x39, 0xa7, 0x75, 0xca, 0x37, 0x84, 0xad,
    0x62, 0xb1, 0x74, 0xa7, 0x61, 0xd5, 0x58, 0xa4, 0xbe, 0x14, 0x19, 0x2f, 0x41, 0x66, 0xa1, 0xd8,
];

impl SemId {
    /// Precomputed [`SemId`] of the anonymous [`Ty::UNIT`] (`()`) primitive.
    pub const UNIT: Self = Self(Bytes32::from_array([
        0xd8, 0x3f, 0xbe, 0xe0, 0x2f, 0x0d, 0xe5, 0xb4, 0x6c, 0xf8, 0x0f, 0xe1, 0x1e, 0xf7, 0xfd,
        0xf0, 0x61, 0xc7, 0x8d, 0x97, 0x5d, 0x31, 0xad, 0xe9, 0xee, 0xa2, 0xbc, 0x40, 0x99, 0x33,
        0x9e, 0x6c,
    ]));
    /// Precomputed [`SemId`] of the anonymous [`Ty::BYTE`] (`Byte`) primitive.
    pub const BYTE: Self = Self(Bytes32::from_array([
        0x1c, 0xab, 0xbf, 0xc3, 0xd8, 0x26, 0xc0, 0xbf, 0xd1, 0xe9, 0x77, 0x0a, 0x88, 0x9e, 0xfa,
        0xcc, 0x8b, 0x67, 0x16, 0xad, 0x01, 0x4a, 0x3e, 0xec, 0x10, 0xb6, 0x59, 0x15, 0x30, 0x22,
        0x90, 0x42,
    ]));
    /// Precomputed [`SemId`] of the anonymous [`Ty::U8`] (`U8`) primitive.
    pub const U8: Self = Self(Bytes32::from_array([
        0x77, 0xf0, 0xd0, 0x7d, 0xcc, 0xb3, 0xbb, 0x52, 0xa4, 0x83, 0xde, 0x90, 0xc1, 0xe8, 0x52,
        0x8e, 0xa0, 0x4e, 0x04, 0x0c, 0x04, 0x17, 0x82, 0x53, 0x41, 0x1c, 0x82, 0x1e, 0x21, 0x37,
        0x8f, 0x63,
    ]));
    /// Precomputed [`SemId`] of the anonymous [`Ty::UNICODE`] (`Unicode`) character type.
    pub const UNICODE: Self = Self(Bytes32::from_array([
        0xfb, 0xa9, 0x58, 0x72, 0x1a, 0x3d, 0x33, 0x54, 0x06, 0xb3, 0x68, 0xc3, 0x6f, 0x5a, 0x82,
        0x79, 0x09, 0x60, 0xcc, 0xe2, 0x39, 0xfe, 0xbc, 0xaf, 0xe1, 0x89, 0xba, 0x98, 0x39, 0xd5,
        0xda, 0x78,
    ]));

    /// Returns [`SemId::UNIT`], the semantic ID of the unit (`()`) primitive.
    #[inline]
    pub const fn unit() -> Self { Self::UNIT }

    /// Wraps a raw 32-byte digest into a [`SemId`].
    pub fn from_byte_array(bytes: impl Into<[u8; 32]>) -> Self { Self(Bytes32::from(bytes.into())) }
}

impl TypeRef for SemId {
    #[inline]
    fn is_unicode_char(&self) -> bool { Self::UNICODE == *self }
    #[inline]
    fn is_byte(&self) -> bool { Self::BYTE == *self || Self::U8 == *self }
}

impl PrimitiveRef for SemId {
    #[inline]
    fn byte() -> Self { Self::BYTE }
    #[inline]
    fn unicode_char() -> Self { Self::UNICODE }
}

impl<Ref: TypeRef + SemCommit> Ty<Ref> {
    pub(crate) fn sem_id_inner(&self, name: Option<&TypeName>) -> SemId {
        let mut hasher = sha2::Sha256::new_with_prefix(SEM_ID_TAG_MID);
        if let Some(name) = name {
            name.sem_commit(&mut hasher);
        }
        self.sem_commit(&mut hasher);
        SemId::from_byte_array(hasher.finalize())
    }
}

impl Ty<SemId> {
    /// Computes the [`SemId`] of an unnamed (inline/embedded) type, unwrapping 1-tuples so
    /// anonymous 1-tuples share the semantic ID of their inner type.
    pub fn sem_id_unnamed(&self) -> SemId {
        // For unnamed 1-tuples we must not produce a new sem id
        if let Some(inner) = self.as_wrapped_ty() {
            return inner.sem_id_unnamed();
        }

        self.sem_id_inner(None)
    }
}

impl<Ref: LibSubref> Ty<Ref> {
    /// Computes the [`SemId`] of a named type (`name` committed before the [`Ty`] structure).
    pub fn sem_id_named(&self, name: &TypeName) -> SemId { self.sem_id_inner(Some(name)) }
    /// Computes the [`SemId`] of an unnamed inline type, unwrapping 1-tuples.
    pub fn sem_id_unnamed(&self) -> SemId {
        // For unnamed 1-tuples we must not produce a new sem id
        if let Some(inner) = self.as_wrapped_ty() {
            return inner.sem_id_unnamed();
        }
        self.sem_id_inner(None)
    }
}

/// Deterministic cryptographic commitment encoding into a [`CommitConsume`] digest state.
pub trait SemCommit {
    /// Feeds the canonical semantic commitment representation of `self` into `hasher`.
    fn sem_commit(&self, hasher: &mut impl CommitConsume);
}

impl SemCommit for LibName {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        hasher.commit_consume([self.len() as u8]);
        hasher.commit_consume(self.as_bytes());
    }
}

impl SemCommit for TypeName {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        hasher.commit_consume([self.len() as u8]);
        hasher.commit_consume(self.as_bytes());
    }
}

impl SemCommit for FieldName {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        hasher.commit_consume([self.len() as u8]);
        hasher.commit_consume(self.as_bytes());
    }
}

impl SemCommit for VariantName {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        hasher.commit_consume([self.len() as u8]);
        hasher.commit_consume(self.as_bytes());
    }
}

impl SemCommit for SemId {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        hasher.commit_consume(self.as_slice());
    }
}

impl<Ref: TypeRef + SemCommit> SemCommit for Ty<Ref> {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        self.cls().sem_commit(hasher);
        match self {
            Ty::Primitive(prim) => {
                hasher.commit_consume([prim.into_code()]);
            }
            Ty::Enum(vars) => vars.sem_commit(hasher),
            Ty::Union(fields) => fields.sem_commit(hasher),
            Ty::Tuple(fields) => fields.sem_commit(hasher),
            Ty::Struct(fields) => fields.sem_commit(hasher),
            Ty::Array(ty, len) => {
                ty.sem_commit(hasher);
                hasher.commit_consume(len.to_le_bytes());
            }
            Ty::UnicodeChar => {}
            Ty::List(ty, sizing) => {
                ty.sem_commit(hasher);
                sizing.sem_commit(hasher);
            }
            Ty::Set(ty, sizing) => {
                ty.sem_commit(hasher);
                sizing.sem_commit(hasher);
            }
            Ty::Map(key, ty, sizing) => {
                key.sem_commit(hasher);
                ty.sem_commit(hasher);
                sizing.sem_commit(hasher);
            }
        };
    }
}

impl SemCommit for Cls {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) { hasher.commit_consume([*self as u8]); }
}

impl<Ref: TypeRef + SemCommit> SemCommit for Field<Ref> {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        self.name.sem_commit(hasher);
        self.ty.sem_commit(hasher);
    }
}

impl SemCommit for EnumVariants {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        for variant in self {
            variant.sem_commit(hasher);
        }
    }
}

impl<Ref: TypeRef + SemCommit> SemCommit for UnionVariants<Ref> {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        for (variant, ty) in self {
            variant.sem_commit(hasher);
            ty.sem_commit(hasher);
        }
    }
}

impl<Ref: TypeRef + SemCommit> SemCommit for NamedFields<Ref> {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        for field in self {
            field.sem_commit(hasher);
        }
    }
}

impl<Ref: TypeRef + SemCommit> SemCommit for UnnamedFields<Ref> {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        for ty in self {
            ty.sem_commit(hasher);
        }
    }
}

impl SemCommit for Variant {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        self.name.sem_commit(hasher);
        hasher.commit_consume([self.tag]);
    }
}

impl SemCommit for Sizing {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        let mut data = [0u8; 16];
        data[..8].copy_from_slice(&self.min.to_le_bytes());
        data[8..].copy_from_slice(&self.max.to_le_bytes());
        hasher.commit_consume(data);
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::Primitive;

    #[test]
    fn byte() {
        assert!(Ty::<SemId>::Primitive(Primitive::BYTE).is_byte());
        let tag = sha2::Sha256::new_with_prefix(SEM_ID_TAG).finalize();
        assert_eq!(&SEM_ID_TAG_MID[..32], tag.as_slice());
        assert_eq!(&SEM_ID_TAG_MID[32..], tag.as_slice());
        assert_eq!(SemId::UNIT, Ty::<SemId>::UNIT.sem_id_unnamed());
        assert_eq!(SemId::BYTE, Ty::<SemId>::BYTE.sem_id_unnamed());
        assert_eq!(SemId::U8, Ty::<SemId>::U8.sem_id_unnamed());
        assert_eq!(SemId::UNICODE, Ty::<SemId>::UNICODE.sem_id_unnamed());

        // TypeRef / PrimitiveRef helpers and 1-tuple unnamed unwrapping
        assert!(SemId::UNICODE.is_unicode_char());
        assert!(!SemId::UNIT.is_unicode_char());
        assert_eq!(<SemId as PrimitiveRef>::byte(), SemId::BYTE);
        assert_eq!(<SemId as PrimitiveRef>::unicode_char(), SemId::UNICODE);

        let wrapped_transpile =
            Ty::<crate::TranspileRef>::tuple(fields!(crate::TranspileRef::from(Ty::U8)));
        assert_eq!(wrapped_transpile.as_wrapped_ty(), Some(&Ty::U8));
        let wrapped_lib_ref = Ty::<crate::typelib::InlineRef>::tuple(fields!(
            crate::typelib::InlineRef::Inline(Ty::U8)
        ));
        assert_ne!(wrapped_lib_ref.sem_id_unnamed(), SemId::U8);
    }
}
