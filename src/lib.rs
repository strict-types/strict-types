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
    missing_docs
)]
#![allow(unused_braces)] // Due to rust compiler bug not understanding proc macro expressions
#![allow(clippy::result_large_err)]
#![cfg_attr(docsrs, feature(doc_cfg))]

//! **Strict Types**: confined generalized algebraic data types (GADT) with deterministic binary
//! serialization, cryptographic semantic type commitments, composable type libraries, and memory
//! layout introspection.
//!
//! Strict types bridge Rust data structures with a formal, language-independent schema system:
//!
//! - **Schema introspection & encoding**: Rust types derive [`StrictDumb`], [`StrictType`],
//!   [`StrictEncode`], [`StrictDecode`], [`StrictSerialize`], and [`StrictDeserialize`] (via
//!   `#[strict_type(...)]`) to expose both deterministic binary serialization and structural type
//!   metadata.
//! - **Type AST & semantic commitments** ([`ast`]): Every type reduces to a canonical [`Ty`]
//!   expression committed to a 256-bit SHA-256 tagged hash ([`SemId`]) covering its memory layout,
//!   type name, field names, variant tags/names, and collection [`Sizing`] bounds.
//! - **Type libraries** ([`typelib`]): Related Rust types are transpiled via [`LibBuilder`] into a
//!   [`SymbolicLib`] and compiled into a [`TypeLib`] identified by a cryptographic [`TypeLibId`].
//! - **Type systems** ([`typesys`]): [`SystemBuilder`] links one or more [`TypeLib`]s (resolving
//!   and verifying cross-library dependencies) into a self-contained [`SymbolicSys`] or minimal
//!   [`TypeSystem`] identified by [`TypeSysId`].
//! - **Layouts** ([`layout`]): Linked types can be projected into a flat [`layout::MemoryLayout`]
//!   and (with the `vesper` feature) rendered as human-auditable Vesper structural expressions.
//! - **Standard libraries** ([`stl`]): Built-in `Std` and `StrictTypes` libraries providing
//!   [`stl::Bool`], sub-byte unsigned integers ([`stl::U1`]..=[`stl::U7`]), validated ASCII
//!   character sets, and self-describing schema types.
//!
//! # Examples
//!
//! Deriving strict traits, round-tripping binary serialization, compiling a [`TypeLib`], linking a
//! [`SymbolicSys`] / [`TypeSystem`], computing [`SemId`], and inspecting [`layout::MemoryLayout`]:
//!
//! ```
//! use strict_types::stl::{AlphaNum, AlphaUpper, std_stl};
//! use strict_types::{
//!     LibBuilder, NonEmptyAscii, StrictDecode, StrictDeserialize, StrictDumb, StrictEncode,
//!     StrictSerialize, StrictType, SystemBuilder, tn,
//! };
//!
//! #[derive(Copy, Clone, PartialEq, Eq, Debug)]
//! #[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
//! #[strict_type(lib = "LedgerDemo", tags = repr, into_u8, try_from_u8)]
//! #[repr(u8)]
//! enum Side {
//!     #[strict_type(dumb)]
//!     Bid = 0,
//!     Ask = 1,
//! }
//!
//! #[derive(Clone, PartialEq, Eq, Debug)]
//! #[derive(
//!     StrictDumb,
//!     StrictType,
//!     StrictEncode,
//!     StrictDecode,
//!     StrictSerialize,
//!     StrictDeserialize
//! )]
//! #[strict_type(
//!     lib = "LedgerDemo",
//!     max_len = 64,
//!     dumb = Self {
//!         ticker: NonEmptyAscii::try_from_str("BTC").unwrap(),
//!         side: Side::Bid,
//!         quantity: 100,
//!     }
//! )]
//! struct Order {
//!     ticker: NonEmptyAscii<8, AlphaUpper, AlphaNum>,
//!     side: Side,
//!     quantity: u64,
//! }
//!
//! // 1. Deterministic binary serialization roundtrip
//! let order = Order {
//!     ticker: NonEmptyAscii::try_from_str("RGB20").unwrap(),
//!     side: Side::Ask,
//!     quantity: 50_000,
//! };
//! let raw = order.to_strict_serialized().unwrap();
//! assert_eq!(Order::from_strict_serialized(raw).unwrap(), order);
//!
//! // 2. Build a TypeLib with LibBuilder
//! let std = std_stl();
//! let lib = LibBuilder::with("LedgerDemo", [std.to_dependency_types()])
//!     .transpile::<Order>()
//!     .compile()
//!     .unwrap();
//!
//! // 3. Compute the cryptographic SemId of `LedgerDemo.Order`
//! let order_sem_id = lib
//!     .types
//!     .get(&tn!("Order"))
//!     .unwrap()
//!     .sem_id_named(&tn!("Order"));
//!
//! // 4. Link libraries into a SymbolicSys and extract a minimal TypeSystem
//! let sys = SystemBuilder::new()
//!     .import(lib)
//!     .unwrap()
//!     .import(std)
//!     .unwrap()
//!     .finalize()
//!     .unwrap();
//! assert_eq!(sys.resolve("LedgerDemo.Order"), Some(&order_sem_id));
//!
//! let minimal: strict_types::TypeSystem = sys.as_types().extract([order_sem_id]).unwrap();
//! assert!(minimal.get(order_sem_id).is_some());
//!
//! // 5. Inspect structural memory layout (and Vesper view when `vesper` feature is enabled)
//! let tree = sys.type_tree(order_sem_id).unwrap();
//! let layout = tree.to_layout();
//! #[cfg(feature = "vesper")]
//! {
//!     let rendered = layout.to_vesper().display().to_string();
//!     assert!(rendered.contains("struct Order"));
//! }
//! # let _ = layout;
//! ```

#[macro_use]
extern crate alloc;
extern crate core;

#[macro_use]
extern crate amplify;
/// Re-exported ASCII armoring crate (`armor`).
#[cfg(feature = "armor")]
pub extern crate armor;
#[cfg(feature = "serde")]
#[macro_use]
extern crate serde;
/// Re-exported [`strict_encoding`] crate aliased as `encoding`.
pub extern crate strict_encoding as encoding;
#[macro_use]
extern crate strict_types_derive;

#[doc(hidden)]
pub use alloc::collections::{BTreeMap as __BTreeMap, BTreeSet as __BTreeSet};
#[doc(hidden)]
pub use alloc::{format as __format, vec as __vec};

/// Re-exported deterministic binary serialization crate (`strict_encoding`).
pub use strict_encoding;

/// Procedural derive macros for strict types and strict binary encoding.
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
pub use ast::{Cls, Path, PathError, PrimitiveRef, SemId, Step, Translate, Ty, TypeRef};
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
pub use typesys::{SymbolicSys, SystemBuilder, TypeSpec, TypeSymbol, TypeSysId, TypeSystem};
#[cfg(feature = "std")]
pub use util::parse_args;
#[cfg(feature = "armor")]
pub use util::strict_armor::{StrictArmor, StrictArmorError};
pub use util::{
    BuildFragment, PreFragment, SemVer, SemVerError, SemVerIdent, Sizing, StlFormat, UnknownFormat,
    Urn, Variant,
};

/// Digest or commitment sink consuming raw byte slices during semantic commitment hashing.
pub trait CommitConsume {
    /// Absorbs `data` bytes into the underlying commitment state.
    fn commit_consume(&mut self, data: impl AsRef<[u8]>);
}

impl CommitConsume for sha2::Sha256 {
    fn commit_consume(&mut self, data: impl AsRef<[u8]>) {
        use sha2::Digest;
        self.update(data)
    }
}
