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

//! Cryptographic [`TypeSysId`] commitment computation for linked [`TypeSystem`]s.

use core::fmt::{self, Display, Formatter};
use core::str::FromStr;

use amplify::Bytes32;
use amplify::stringly::{impl_into_stringly_standard, impl_try_from_stringly_standard};
use baid64::{Baid64ParseError, DisplayBaid64, FromBaid64Str};
use sha2::{Digest, Sha256};

use crate::ast::SemCommit;
use crate::{CommitConsume, STRICT_TYPES_LIB, TypeSystem};

/// Domain-separation tag (`"urn:ubideco:strict-types:sys:v01"`) used in SHA-256 midstate hashing
/// of [`TypeSysId`] commitments.
pub const TYPESYS_ID_TAG: [u8; 32] = *b"urn:ubideco:strict-types:sys:v01";
const TYPESYS_ID_TAG_MID: [u8; 64] = [
    0x20, 0x34, 0x96, 0x9e, 0x66, 0x66, 0xf1, 0xcd, 0xe0, 0xca, 0x5e, 0xb4, 0x78, 0x25, 0x38, 0x96,
    0x6a, 0xa8, 0x26, 0x18, 0x77, 0x6c, 0x77, 0xcd, 0x06, 0x01, 0xce, 0x37, 0xca, 0x30, 0x99, 0xe5,
    0x20, 0x34, 0x96, 0x9e, 0x66, 0x66, 0xf1, 0xcd, 0xe0, 0xca, 0x5e, 0xb4, 0x78, 0x25, 0x38, 0x96,
    0x6a, 0xa8, 0x26, 0x18, 0x77, 0x6c, 0x77, 0xcd, 0x06, 0x01, 0xce, 0x37, 0xca, 0x30, 0x99, 0xe5,
];

/// Cryptographic 256-bit type system identifier (`sts:...`), committing to the sorted set of all
/// [`SemId`](crate::SemId)s present in a [`TypeSystem`].
#[derive(
    Wrapper, Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, From
)]
#[wrapper(Deref, BorrowSlice, Hex, Index, RangeOps)]
#[derive(StrictType, StrictDumb, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(transparent))]
pub struct TypeSysId(
    #[from]
    #[from([u8; 32])]
    Bytes32,
);

impl TypeSysId {
    /// Wraps a raw 32-byte digest into a [`TypeSysId`].
    pub fn from_byte_array(bytes: impl Into<[u8; 32]>) -> Self { Self(Bytes32::from(bytes.into())) }
}

impl DisplayBaid64 for TypeSysId {
    const HRI: &'static str = "sts";
    const CHUNKING: bool = true;
    const PREFIX: bool = true;
    const EMBED_CHECKSUM: bool = false;
    const MNEMONIC: bool = true;
    fn to_baid64_payload(&self) -> [u8; 32] { self.to_byte_array() }
}
impl FromBaid64Str for TypeSysId {}
impl FromStr for TypeSysId {
    type Err = Baid64ParseError;
    fn from_str(s: &str) -> Result<Self, Self::Err> { Self::from_baid64_str(s) }
}
impl Display for TypeSysId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result { self.fmt_baid64(f) }
}
impl_try_from_stringly_standard!(TypeSysId);
impl_into_stringly_standard!(TypeSysId);

impl SemCommit for TypeSystem {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) {
        hasher.commit_consume(self.len_u24().to_le_bytes());
        for sem_id in self.keys() {
            sem_id.sem_commit(hasher);
        }
    }
}

impl TypeSystem {
    /// Computes the cryptographic [`TypeSysId`] commitment of this type system.
    pub fn id(&self) -> TypeSysId {
        let mut hasher = Sha256::new_with_prefix(TYPESYS_ID_TAG_MID);
        self.sem_commit(&mut hasher);
        TypeSysId::from_byte_array(hasher.finalize())
    }
}
