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

#![cfg_attr(not(feature = "std"), no_std)]
#![deny(
    non_upper_case_globals,
    non_camel_case_types,
    non_snake_case,
    unused_mut,
    unused_imports,
    //dead_code,
    //missing_docs
)]
#![allow(unused_braces)] // Due to rust compiler bug not understanding proc macro expressions
#![allow(clippy::result_large_err)]
#![cfg_attr(docsrs, feature(doc_cfg))]

#[macro_use]
extern crate alloc;
extern crate core;

#[macro_use]
extern crate amplify;
#[cfg(feature = "armor")]
pub extern crate armor;
#[cfg(feature = "serde")]
#[macro_use]
extern crate serde;
pub extern crate strict_encoding as encoding;
#[macro_use]
extern crate strict_types_derive;

#[doc(hidden)]
pub use alloc::collections::{BTreeMap as __BTreeMap, BTreeSet as __BTreeSet};
#[doc(hidden)]
pub use alloc::{format as __format, vec as __vec};

pub use strict_encoding;

pub mod derive {
    pub use strict_types_derive::{
        StrictDecode, StrictDeserialize, StrictDumb, StrictEncode, StrictSerialize, StrictType,
    };
}
pub use strict_types_derive::{
    StrictDecode, StrictDeserialize, StrictDumb, StrictEncode, StrictSerialize, StrictType,
};

#[macro_use]
mod macros;
mod ident;
mod primitives;
mod types;
mod builder;
mod util;
pub mod ast;
pub mod typelib;
pub mod typesys;
pub mod value;
pub mod stl;
pub mod layout;

pub use amplify::ascii::{
    AsciiChar, AsciiCharset, AsciiError, AsciiPrintable, AsciiStr, AsciiString, FromAsciiError,
    InvalidAsciiChar,
};
#[cfg(feature = "heapless")]
pub use amplify::ascii::{HeaplessAscii, HeaplessAsciiError};
pub use amplify::astr;
pub use amplify::confined::{ConfinedAscii, ConfinedAsciiError, NonEmptyAscii};
#[cfg(feature = "heapless")]
pub use amplify::confined::{ConfinedHeaplessAscii, NonEmptyHeaplessAscii, heapless};
pub use ast::{Cls, PrimitiveRef, SemId, Translate, Ty, TypeRef};
pub use builder::{
    Byte, DefineEnum, DefineStruct, DefineTuple, DefineUnion, LIB_EMBEDDED, LIB_NAME_STD,
    STRICT_TYPES_LIB, StructWriter, TypedParent, TypedWrite, UnionWriter, WriteEnum, WriteStruct,
    WriteTuple, WriteUnion,
};
pub use ident::{FieldName, IDENT_MAX_LEN, Ident, LibName, TypeName, VariantName};
pub use primitives::{NumCls, NumInfo, NumSize, Primitive};
pub use strict_encoding::traits::{
    MaxLen, ReadRaw, SerializedBytes, StrictDecode, StrictDeserialize, StrictEncode, StrictMaxLen,
    StrictSerialize, WriteRaw,
};
pub use strict_encoding::{
    DecodeError, DecodeRawLe, DeserializeError, IoError, SerializeError, StrictReader, StrictWriter,
};
pub use typelib::{
    CompileError, Dependency, LibBuilder, LibRef, SymbolRef, SymbolicLib, TranspileError,
    TranspileRef, TypeLib, TypeLibId,
};
pub use types::{
    StrictDumb, StrictEnum, StrictProduct, StrictStruct, StrictSum, StrictTuple, StrictType,
    StrictUnion, TypeClass, TypeInfo, TypeNameBuilder, VariantError, sanitize_type_ident,
    type_name,
};
pub use typesys::{SymbolicSys, SystemBuilder, TypeSymbol, TypeSysId, TypeSystem};
#[cfg(feature = "std")]
pub use util::parse_args;
#[cfg(feature = "armor")]
pub use util::strict_armor::{StrictArmor, StrictArmorError};
pub use util::{
    BuildFragment, PreFragment, SemVer, SemVerError, SemVerIdent, Sizing, StlFormat, UnknownFormat,
    Urn, Variant,
};
pub use value::{KeyStep, Path, PathError, Step, StrictVal, decode, ston, typify};

pub trait CommitConsume {
    fn commit_consume(&mut self, data: impl AsRef<[u8]>);
}

impl CommitConsume for sha2::Sha256 {
    fn commit_consume(&mut self, data: impl AsRef<[u8]>) {
        use sha2::Digest;
        self.update(data)
    }
}
