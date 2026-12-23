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

//! Cryptographic [`TypeLibId`] commitment computation for compiled [`TypeLib`]s.

use core::fmt::{self, Display, Formatter};
use core::str::FromStr;

use amplify::Bytes32;
use amplify::stringly::{impl_into_stringly_standard, impl_try_from_stringly_standard};
use baid64::{Baid64ParseError, DisplayBaid64, FromBaid64Str};
use sha2::{Digest, Sha256};

use crate::ast::SemCommit;
use crate::typelib::{ExternRef, InlineRef, InlineRef1, InlineRef2, TypeLib};
use crate::{CommitConsume, Dependency, LibRef, STRICT_TYPES_LIB, SymbolRef};

/// Domain-separation tag (`"urn:ubideco:strict-types:lib:v01"`) used in SHA-256 midstate hashing
/// of [`TypeLibId`] commitments.
pub const LIB_ID_TAG: [u8; 32] = *b"urn:ubideco:strict-types:lib:v01";
const LIB_ID_TAG_MID: [u8; 64] = [
    0x87, 0x0e, 0x7e, 0x3c, 0xb5, 0xce, 0x22, 0xd9, 0x9b, 0x9b, 0xff, 0xf7, 0x83, 0x92, 0x5d, 0x75,
    0x71, 0x7f, 0xf1, 0x72, 0x4a, 0x25, 0x2f, 0x52, 0xca, 0xe5, 0x37, 0xd3, 0xde, 0xa6, 0x2f, 0x18,
    0x87, 0x0e, 0x7e, 0x3c, 0xb5, 0xce, 0x22, 0xd9, 0x9b, 0x9b, 0xff, 0xf7, 0x83, 0x92, 0x5d, 0x75,
    0x71, 0x7f, 0xf1, 0x72, 0x4a, 0x25, 0x2f, 0x52, 0xca, 0xe5, 0x37, 0xd3, 0xde, 0xa6, 0x2f, 0x18,
];

/// Cryptographic 256-bit type library identifier (`stl:...`), committing to the library name,
/// dependency IDs, and semantic IDs of all types in a [`TypeLib`].
#[derive(
    Wrapper, Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Default, From
)]
#[wrapper(Deref, BorrowSlice, Hex, Index, RangeOps)]
#[derive(StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(transparent))]
pub struct TypeLibId(
    #[from]
    #[from([u8; 32])]
    Bytes32,
);

impl TypeLibId {
    /// Wraps a raw 32-byte digest into a [`TypeLibId`].
    pub fn from_byte_array(bytes: impl Into<[u8; 32]>) -> Self { Self(Bytes32::from(bytes.into())) }
}

impl DisplayBaid64 for TypeLibId {
    const HRI: &'static str = "stl";
    const CHUNKING: bool = true;
    const PREFIX: bool = true;
    const EMBED_CHECKSUM: bool = false;
    const MNEMONIC: bool = true;
    fn to_baid64_payload(&self) -> [u8; 32] { self.to_byte_array() }
}
impl FromBaid64Str for TypeLibId {}
impl FromStr for TypeLibId {
    type Err = Baid64ParseError;
    fn from_str(s: &str) -> Result<Self, Self::Err> { Self::from_baid64_str(s) }
}
impl Display for TypeLibId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result { self.fmt_baid64(f) }
}
impl_try_from_stringly_standard!(TypeLibId);
impl_into_stringly_standard!(TypeLibId);

impl SemCommit for TypeLibId {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        hasher.commit_consume(self.as_slice());
    }
}

impl SemCommit for TypeLib {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        self.name.sem_commit(hasher);
        hasher.commit_consume([self.dependencies.len_u8()]);
        for dep in &self.dependencies {
            dep.sem_commit(hasher);
        }
        hasher.commit_consume(self.types.len_u16().to_le_bytes());
        for (name, ty) in &self.types {
            let sem_id = ty.sem_id_named(name);
            sem_id.sem_commit(hasher);
        }
    }
}

impl SemCommit for Dependency {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) { self.id.sem_commit(hasher); }
}

impl SemCommit for SymbolRef {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) { self.sem_id.sem_commit(hasher); }
}

impl SemCommit for LibRef {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        match self {
            LibRef::Inline(ty) => ty.sem_commit(hasher),
            LibRef::Named(id) => id.sem_commit(hasher),
            LibRef::Extern(ext) => ext.sem_commit(hasher),
        }
    }
}

impl SemCommit for InlineRef2 {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        match self {
            InlineRef2::Named(sem_id) => sem_id.sem_commit(hasher),
            InlineRef2::Extern(ext) => ext.sem_commit(hasher),
        }
    }
}

impl SemCommit for InlineRef1 {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        match self {
            InlineRef1::Inline(ty) => ty.sem_commit(hasher),
            InlineRef1::Named(id) => id.sem_commit(hasher),
            InlineRef1::Extern(ext) => ext.sem_commit(hasher),
        }
    }
}

impl SemCommit for InlineRef {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        match self {
            InlineRef::Inline(ty) => ty.sem_commit(hasher),
            InlineRef::Named(id) => id.sem_commit(hasher),
            InlineRef::Extern(ext) => ext.sem_commit(hasher),
        }
    }
}

impl SemCommit for ExternRef {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) { self.sem_id.sem_commit(hasher); }
}

impl TypeLib {
    /// Computes the cryptographic [`TypeLibId`] commitment of this library.
    pub fn id(&self) -> TypeLibId {
        let mut hasher = Sha256::new_with_prefix(LIB_ID_TAG_MID);
        self.sem_commit(&mut hasher);
        TypeLibId::from_byte_array(hasher.finalize())
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::{SemId, Ty};

    #[test]
    fn lib_id_midstate_and_inline_ref_sem_commit() {
        let tag = Sha256::new_with_prefix(LIB_ID_TAG).finalize();
        assert_eq!(&LIB_ID_TAG_MID[..32], tag.as_slice());
        assert_eq!(&LIB_ID_TAG_MID[32..], tag.as_slice());

        let ext = ExternRef::with(TypeLibId::from_byte_array([7u8; 32]), SemId::U8);
        let mut h1 = Sha256::new();
        LibRef::Extern(ext.clone()).sem_commit(&mut h1);
        let mut h2 = Sha256::new();
        InlineRef2::Extern(ext.clone()).sem_commit(&mut h2);
        assert_eq!(h1.finalize(), h2.finalize());

        let ty_inline2 = Ty::<InlineRef2>::tuple(fields!(
            InlineRef2::Named(SemId::UNIT),
            InlineRef2::Extern(ext)
        ));
        let ty_lib = Ty::<LibRef>::tuple(fields!(LibRef::Inline(Ty::tuple(fields!(
            InlineRef::Inline(Ty::tuple(fields!(InlineRef1::Inline(ty_inline2))))
        )))));
        let _ = ty_lib.sem_id_named(&tn!("Deep"));
    }
}
