// Derivation macro library for strict types.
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

// Coding conventions
#![recursion_limit = "256"]
#![forbid(unsafe_code)]
#![deny(
    non_upper_case_globals,
    non_camel_case_types,
    non_snake_case,
    unused_mut,
    unused_imports,
    dead_code,
    missing_docs
)]

//! Derivation macros for strict types. To learn more about strict types
//! please check the `strict_types` crate.
//!
//! # Derivation macros
//!
//! This library exports the following derivation macros:
//! - `#[derive(`[`StrictDumb`]`)]`
//! - `#[derive(`[`StrictType`]`)]`
//! - `#[derive(`[`StrictEncode`]`)]`
//! - `#[derive(`[`StrictDecode`]`)]`
//! - `#[derive(`[`StrictSerialize`]`)]`
//! - `#[derive(`[`StrictDeserialize`]`)]`
//!
//! All six macros default the target crate path to `strict_types` when `crate` is omitted, so
//! downstream crates depending only on `strict_types` can derive all six traits with
//! `#[strict_type(lib = ..., max_len = ...)]` and no `crate = ...` attribute or `strict_encoding`
//! dependency.
//!
//! # Attributes
//!
//! Behavior of the derivation macros can be customized with the `#[strict_type(...)]`
//! attribute (and optionally `#[strict_encoding(...)]` on `StrictEncode` / `StrictDecode` /
//! `StrictSerialize` / `StrictDeserialize`) at container, variant, and field levels:
//! - **Container level**: `lib = ...` (required for `StrictType` / `StrictDumb`, optional for
//!   `StrictEncode` / `StrictDecode` / `StrictSerialize` / `StrictDeserialize`), `max_len = ...`
//!   (required for `StrictSerialize` / `StrictDeserialize`), `crate` / `crate = ...`, `rename =
//!   "..."`, `dumb = ...`, `tags = repr | order | custom`, `into_u8`, `try_from_u8`.
//! - **Variant level**: `tag = ...`, `rename = "..."`, `dumb`.
//! - **Field level**: `rename = "..."`, `dumb = ...`, `skip`.

#[macro_use]
extern crate quote;
extern crate proc_macro;
#[macro_use]
extern crate syn;

pub(crate) mod params;
mod derive_dumb;
mod derive_type;
mod derive_encode;
mod derive_decode;
mod derive_serialize;
mod derive_deserialize;

use proc_macro::TokenStream;
use syn::DeriveInput;

use crate::params::StrictDerive;

/// Derives `StrictDumb` implementation for the type, providing a placeholder instance used during
/// strict schema introspection and library transpilation.
///
/// Requires `#[strict_type(lib = "...")]` at the container level.
///
/// # Behavior
///
/// - **Container override**: `#[strict_type(dumb = expr)]` returns `expr` directly without adding
///   `StrictDumb` bounds on generic type parameters.
/// - **Structs**: unit structs construct `Self`; named and tuple structs initialize each field
///   using `StrictDumb::strict_dumb()`, `Default::default()` when `#[strict_type(skip)]` is set, or
///   `expr` when `#[strict_type(dumb = expr)]` is specified on the field.
/// - **Enums**: constructs the single variant marked with `#[strict_type(dumb)]` unless a
///   container-level `dumb = ...` expression is provided.
///
/// # Examples
///
/// ```
/// use strict_types::{StrictDumb, StrictType};
///
/// #[derive(Clone, PartialEq, Eq, Debug, StrictDumb, StrictType)]
/// #[strict_type(lib = "Example")]
/// struct Packet {
///     version: u8,
///     #[strict_type(dumb = 42)]
///     port: u16,
///     #[strict_type(skip)]
///     cached_tag: Option<u32>,
/// }
///
/// #[derive(Clone, PartialEq, Eq, Debug, StrictDumb, StrictType)]
/// #[strict_type(lib = "Example", tags = order)]
/// enum Command {
///     Ping,
///     #[strict_type(dumb)]
///     Reset(Packet),
/// }
///
/// let dumb = Command::strict_dumb();
/// assert_eq!(
///     dumb,
///     Command::Reset(Packet {
///         version: 0,
///         port: 42,
///         cached_tag: None,
///     })
/// );
/// ```
///
/// Marking zero (or more than one) enum variants with `#[strict_type(dumb)]` without a
/// container-level `dumb = ...` expression is rejected at compile time:
///
/// ```compile_fail
/// use strict_types::StrictDumb;
///
/// #[derive(StrictDumb)]
/// #[strict_type(lib = "Example", tags = order)]
/// enum MissingDumbVariant {
///     First(u8),
///     Second(u16),
/// }
/// ```
#[proc_macro_derive(StrictDumb, attributes(strict_type))]
pub fn derive_strict_dumb(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as DeriveInput);
    StrictDerive::try_from(derive_input)
        .and_then(|engine| engine.derive_dumb())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Derives `StrictType` implementation (including schema introspection and structural subtraits)
/// for the type, defaulting the target crate to `strict_types`.
///
/// Requires `#[strict_type(lib = "...")]` at the container level.
///
/// # Generated trait implementations
///
/// Depending on the Rust data definition, this macro implements `StrictType` together with the
/// matching strict algebraic category traits:
/// - **Unit structs**: `StrictType` only (represented as `Primitive::UNIT`).
/// - **Tuple structs**: `StrictType`, `StrictProduct`, and `StrictTuple`.
/// - **Named structs**: `StrictType`, `StrictProduct`, and `StrictStruct` (converting `snake_case`
///   Rust field identifiers into `lowerCamelCase` strict field names unless overridden with
///   `#[strict_type(rename = "...")]`).
/// - **Primitive (unit-only) enums** (`#[strict_type(tags = repr)]`): `StrictType`, `StrictSum`,
///   and `StrictEnum`, plus optional `From<Self> for u8` (`into_u8`) and `TryFrom<u8>`
///   (`try_from_u8`).
/// - **Associated-data enums** (`#[strict_type(tags = order)]` or `#[strict_type(tags = custom)]`):
///   `StrictType`, `StrictSum`, and `StrictUnion` (converting `PascalCase` variant names into
///   `lowerCamelCase` unless overridden with `#[strict_type(rename = "...")]`).
///
/// # Examples
///
/// ```
/// use strict_types::{LibBuilder, StrictDumb, StrictStruct, StrictSum, StrictType};
///
/// #[derive(Clone, PartialEq, Eq, Debug, StrictDumb, StrictType)]
/// #[strict_type(lib = "Example")]
/// struct TxOut {
///     amount_sats: u64,
///     #[strict_type(rename = "scriptPubkey")]
///     script: [u8; 32],
/// }
///
/// #[derive(Clone, PartialEq, Eq, Debug, StrictDumb, StrictType)]
/// #[strict_type(lib = "Example", tags = custom)]
/// enum Action {
///     #[strict_type(tag = 0x01, dumb)]
///     Noop,
///     #[strict_type(tag = 0x10)]
///     Transfer(TxOut),
/// }
///
/// assert_eq!(TxOut::ALL_FIELDS, &["amountSats", "scriptPubkey"]);
/// assert_eq!(Action::ALL_VARIANTS, &[(0x01, "noop"), (0x10, "transfer")]);
///
/// let lib = LibBuilder::with("Example", None)
///     .transpile::<Action>()
///     .compile()
///     .unwrap();
/// assert!(lib.types.contains_key("Action"));
/// assert!(lib.types.contains_key("TxOut"));
/// ```
///
/// Enums without an explicit `tags = repr | order | custom` strategy are rejected at compile time:
///
/// ```compile_fail
/// use strict_types::{StrictDumb, StrictType};
///
/// #[derive(StrictDumb, StrictType)]
/// #[strict_type(lib = "Example")]
/// enum MissingTags {
///     #[strict_type(dumb)]
///     A(u8),
/// }
/// ```
#[proc_macro_derive(StrictType, attributes(strict_type))]
pub fn derive_strict_type(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as DeriveInput);
    StrictDerive::try_from(derive_input)
        .and_then(|engine| engine.derive_type())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Derives `StrictEncode` implementation for the type, defaulting the target crate to
/// `strict_types`.
///
/// ```
/// use strict_types::{StrictDecode, StrictDumb, StrictEncode, StrictType};
///
/// #[derive(Copy, Clone, PartialEq, Eq, Debug)]
/// #[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
/// #[strict_type(lib = "Example", tags = repr, into_u8, try_from_u8)]
/// #[repr(u8)]
/// enum ValidRepr {
///     #[strict_type(dumb)]
///     Zero = 0,
///     Max = 255,
/// }
/// ```
///
/// Out-of-range (`> 255` or negative) enum discriminants on `tags = repr` enums are rejected at
/// compile time via `const` evaluation:
///
/// ```compile_fail
/// use strict_types::StrictEncode;
///
/// #[derive(StrictEncode)]
/// #[strict_type(tags = repr)]
/// #[repr(u16)]
/// enum OverflowRepr {
///     Small = 1,
///     TooLarge = 256,
/// }
/// ```
///
/// ```compile_fail
/// use strict_types::StrictEncode;
///
/// #[derive(StrictEncode)]
/// struct UnitEncode;
/// ```
#[proc_macro_derive(StrictEncode, attributes(strict_type, strict_encoding))]
pub fn derive_strict_encode(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as DeriveInput);
    StrictDerive::from_encoding(derive_input)
        .and_then(|engine| engine.derive_encode())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Derives `StrictDecode` implementation for the type, defaulting the target crate to
/// `strict_types`.
///
/// Fields marked with `#[strict_type(skip)]` or `#[strict_encoding(skip)]` are omitted from the
/// binary stream and initialized via `Default::default()` upon decoding.
///
/// ```
/// use strict_types::{StrictDecode, StrictDeserialize, StrictEncode, StrictSerialize};
///
/// #[derive(Clone, PartialEq, Eq, Debug)]
/// #[derive(StrictEncode, StrictDecode, StrictSerialize, StrictDeserialize)]
/// #[strict_type(max_len = 32)]
/// struct Header {
///     magic: u32,
///     #[strict_type(skip)]
///     verified: bool,
/// }
///
/// let orig = Header {
///     magic: 0xDEAD_BEEF,
///     verified: true,
/// };
/// let raw = orig.to_strict_serialized().unwrap();
/// let decoded = Header::from_strict_serialized(raw).unwrap();
/// assert_eq!(decoded.magic, 0xDEAD_BEEF);
/// assert!(!decoded.verified);
/// ```
///
/// Truncated `u8` tag collisions on `tags = repr` enums are rejected at compile time:
///
/// ```compile_fail
/// use strict_types::StrictDecode;
///
/// #[derive(StrictDecode)]
/// #[strict_type(tags = repr)]
/// #[repr(u16)]
/// enum TruncatedCollision {
///     One = 1,
///     TwoFiftySeven = 257,
/// }
/// ```
///
/// ```compile_fail
/// use strict_types::StrictDecode;
///
/// #[derive(StrictDecode)]
/// struct UnitDecode;
/// ```
#[proc_macro_derive(StrictDecode, attributes(strict_type, strict_encoding))]
pub fn derive_strict_decode(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as DeriveInput);
    StrictDerive::from_encoding(derive_input)
        .and_then(|engine| engine.derive_decode())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Derives `StrictSerialize` implementation for the type using the container `max_len` parameter,
/// defaulting the target crate to `strict_types`.
///
/// ```
/// use strict_types::{
///     StrictDecode, StrictDeserialize, StrictDumb, StrictEncode, StrictSerialize, StrictType,
/// };
///
/// #[derive(Clone, PartialEq, Eq, Debug)]
/// #[derive(
///     StrictDumb,
///     StrictType,
///     StrictEncode,
///     StrictDecode,
///     StrictSerialize,
///     StrictDeserialize
/// )]
/// #[strict_type(lib = "Example", max_len = 64)]
/// struct Frame(u16, [u8; 4]);
///
/// let frame = Frame(0x0102, [1, 2, 3, 4]);
/// let bytes = frame.to_strict_serialized().unwrap();
/// assert_eq!(Frame::from_strict_serialized(bytes).unwrap(), frame);
/// ```
///
/// Omitting `max_len` is rejected at compile time:
///
/// ```compile_fail
/// use strict_types::{StrictEncode, StrictSerialize};
///
/// #[derive(StrictEncode, StrictSerialize)]
/// struct MissingMaxLen(u8);
/// ```
#[proc_macro_derive(StrictSerialize, attributes(strict_type, strict_encoding))]
pub fn derive_strict_serialize(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as DeriveInput);
    StrictDerive::from_encoding(derive_input)
        .and_then(|engine| engine.derive_serialize())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Derives `StrictDeserialize` implementation for the type, enforcing that `max_len` matches
/// `<Self as StrictSerialize>::MaxLen` at compile time and defaulting the target crate to
/// `strict_types`.
///
/// Omitting `max_len` or mismatching a manual `StrictSerialize` implementation is rejected at
/// compile time:
///
/// ```compile_fail
/// use strict_types::{StrictDecode, StrictDeserialize, StrictEncode};
///
/// #[derive(StrictEncode, StrictDecode, StrictDeserialize)]
/// struct MissingMaxLen(u8);
/// ```
///
/// ```compile_fail
/// use strict_types::{MaxLen, StrictDecode, StrictDeserialize, StrictEncode, StrictSerialize};
///
/// #[derive(StrictEncode, StrictDecode, StrictDeserialize)]
/// #[strict_type(max_len = 32)]
/// struct MismatchedMaxLen(u8);
///
/// impl StrictSerialize for MismatchedMaxLen {
///     type MaxLen = MaxLen<16>;
/// }
/// ```
#[proc_macro_derive(StrictDeserialize, attributes(strict_type, strict_encoding))]
pub fn derive_strict_deserialize(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as DeriveInput);
    StrictDerive::from_encoding(derive_input)
        .and_then(|engine| engine.derive_deserialize())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

#[cfg(test)]
mod tests {
    use syn::DeriveInput;

    use crate::params::StrictDerive;

    #[test]
    fn reject_all_skipped_struct_and_tuple() {
        let input: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib")]
            struct AllSkippedNamed {
                #[strict_type(skip)]
                a: u8,
            }
        };
        let engine = StrictDerive::try_from(input).unwrap();
        assert!(
            engine
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("non-skipped field")
        );

        let input: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib")]
            struct AllSkippedTuple(#[strict_type(skip)] u8, #[strict_type(skip)] u16);
        };
        let engine = StrictDerive::try_from(input).unwrap();
        assert!(
            engine
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("non-skipped field")
        );
    }

    #[test]
    fn reject_all_skipped_enum_variant() {
        let input: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", tags = order)]
            enum BadEnum {
                Ok(u8),
                Bad(#[strict_type(skip)] u16),
            }
        };
        let engine = StrictDerive::try_from(input).unwrap();
        assert!(
            engine
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("non-skipped field")
        );
    }

    #[test]
    fn reject_duplicate_dumb_variants() {
        let input: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", tags = repr)]
            #[repr(u8)]
            enum TwoDumbs {
                #[strict_type(dumb)]
                A = 0,
                #[strict_type(dumb)]
                B = 1,
            }
        };
        let engine = StrictDerive::try_from(input).unwrap();
        assert!(
            engine
                .derive_dumb()
                .unwrap_err()
                .to_string()
                .contains("only a single")
        );
    }

    #[test]
    fn reject_removed_with_attribute_and_missing_lib() {
        let input: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", with = custom_mod)]
            struct Unsupported(u8);
        };
        assert!(StrictDerive::try_from(input).is_err());

        let missing_lib: DeriveInput = parse_quote! {
            struct MissingLib(u8);
        };
        assert!(StrictDerive::try_from(missing_lib).is_err());
    }

    #[test]
    fn default_crate_is_strict_types_and_override_works() {
        let default_crate: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib")]
            struct Sample {
                field_one: u8,
            }
        };
        let engine = StrictDerive::try_from(default_crate).unwrap();
        let ts = engine.derive_type().unwrap().to_string();
        assert!(ts.contains("strict_types :: StrictType"));
        assert!(ts.contains("strict_build"));

        let local_crate: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", crate)]
            struct Internal(u16);
        };
        let engine = StrictDerive::try_from(local_crate).unwrap();
        let ts = engine.derive_type().unwrap().to_string();
        assert!(ts.contains("crate :: StrictType"));

        let custom_crate: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", crate = custom::reexport)]
            struct External(u16);
        };
        let engine = StrictDerive::try_from(custom_crate).unwrap();
        let ts = engine.derive_type().unwrap().to_string();
        assert!(ts.contains("custom :: reexport :: StrictType"));

        let bad_crate: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", crate = 123)]
            struct InvalidCrate(u16);
        };
        assert!(
            StrictDerive::try_from(bad_crate)
                .err()
                .unwrap()
                .to_string()
                .contains("expected a path")
        );

        let unit_struct: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib")]
            struct Marker;
        };
        let engine = StrictDerive::try_from(unit_struct).unwrap();
        let ts = engine.derive_type().unwrap().to_string();
        assert!(ts.contains("write_unit :: < Self > ()"));
    }

    #[test]
    fn encode_decode_default_to_strict_types_and_support_overrides() {
        let with_strict_type: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib")]
            struct Sample {
                field_one: u8,
            }
        };
        let engine = StrictDerive::from_encoding(with_strict_type).unwrap();
        let enc = engine.derive_encode().unwrap().to_string();
        let dec = engine.derive_decode().unwrap().to_string();
        assert!(enc.contains("strict_types :: StrictEncode"));
        assert!(enc.contains("strict_types :: WriteRaw"));
        assert!(!enc.contains("strict_encoding"));
        assert!(dec.contains("strict_types :: StrictDecode"));
        assert!(dec.contains("strict_types :: ReadRaw"));
        assert!(!dec.contains("strict_encoding"));

        let without_lib: DeriveInput = parse_quote! {
            struct BinaryOnly(u16);
        };
        let engine = StrictDerive::from_encoding(without_lib).unwrap();
        assert!(
            engine
                .derive_encode()
                .unwrap()
                .to_string()
                .contains("strict_types :: StrictEncode")
        );
        assert!(
            engine
                .derive_decode()
                .unwrap()
                .to_string()
                .contains("strict_types :: StrictDecode")
        );

        let bare_crate: DeriveInput = parse_quote! {
            #[strict_type(crate)]
            struct InternalByte(u8);
        };
        let engine = StrictDerive::from_encoding(bare_crate).unwrap();
        assert!(
            engine
                .derive_encode()
                .unwrap()
                .to_string()
                .contains("crate :: StrictEncode")
        );
        assert!(
            engine
                .derive_decode()
                .unwrap()
                .to_string()
                .contains("crate :: StrictDecode")
        );

        let encoding_override: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", crate = my_types)]
            #[strict_encoding(crate = my_encoding)]
            enum Payload {
                #[strict_type(tag = 0x10)]
                Empty,
                #[strict_encoding(tag = 0x20)]
                Value(u8, #[strict_type(skip)] u16),
            }
        };
        let enc_only_missing_tags = StrictDerive::from_encoding(encoding_override).unwrap();
        assert!(
            enc_only_missing_tags
                .derive_encode()
                .unwrap_err()
                .to_string()
                .contains("`tags` argument")
        );

        let full_override: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", crate = my_types, tags = custom)]
            #[strict_encoding(crate = my_encoding)]
            enum Payload {
                #[strict_type(tag = 0x10)]
                Empty,
                #[strict_type(tag = 0x20)]
                Value(u8, #[strict_type(skip)] u16),
            }
        };
        let type_engine = StrictDerive::try_from(full_override.clone()).unwrap();
        assert!(
            type_engine
                .derive_type()
                .unwrap()
                .to_string()
                .contains("my_types :: StrictType")
        );

        let enc_engine = StrictDerive::from_encoding(full_override).unwrap();
        let enc = enc_engine.derive_encode().unwrap().to_string();
        let dec = enc_engine.derive_decode().unwrap().to_string();
        assert!(enc.contains("my_encoding :: StrictEncode"));
        assert!(!enc.contains("my_types"));
        assert!(dec.contains("my_encoding :: StrictDecode"));

        let enc_tag_only: DeriveInput = parse_quote! {
            #[strict_encoding(tags = custom)]
            enum EncOnly {
                #[strict_encoding(tag = 0x20)]
                Value(u8, #[strict_encoding(skip)] u16),
            }
        };
        let enc_only_engine = StrictDerive::from_encoding(enc_tag_only).unwrap();
        assert!(
            enc_only_engine
                .derive_encode()
                .unwrap()
                .to_string()
                .contains("strict_types :: StrictEncode")
        );
    }

    #[test]
    fn serialize_and_deserialize_max_len_validation_and_bounds() {
        let missing_max_len: DeriveInput = parse_quote! {
            struct NoMaxLen(u8);
        };
        let engine = StrictDerive::from_encoding(missing_max_len).unwrap();
        assert!(
            engine
                .derive_serialize()
                .unwrap_err()
                .to_string()
                .contains("`max_len`")
        );
        assert!(
            engine
                .derive_deserialize()
                .unwrap_err()
                .to_string()
                .contains("`max_len`")
        );

        let unit_struct: DeriveInput = parse_quote! {
            #[strict_type(max_len = 8)]
            struct UnitMaxLen;
        };
        let engine = StrictDerive::from_encoding(unit_struct).unwrap();
        assert!(
            engine
                .derive_serialize()
                .unwrap_err()
                .to_string()
                .contains("unit types")
        );
        assert!(
            engine
                .derive_deserialize()
                .unwrap_err()
                .to_string()
                .contains("unit types")
        );

        let dup_max_len: DeriveInput = parse_quote! {
            #[strict_type(max_len = 16)]
            #[strict_encoding(max_len = 32)]
            struct DupMaxLen(u8);
        };
        assert!(
            StrictDerive::from_encoding(dup_max_len)
                .err()
                .unwrap()
                .to_string()
                .contains("duplicate `max_len`")
        );

        let neg_max_len: DeriveInput = parse_quote! {
            #[strict_type(max_len = -1)]
            struct NegMaxLen(u8);
        };
        assert!(
            StrictDerive::from_encoding(neg_max_len)
                .err()
                .unwrap()
                .to_string()
                .contains("cannot be negative")
        );

        let overflow_max_len: DeriveInput = parse_quote! {
            #[strict_type(max_len = 0x1_0000_0000_0000_0000)]
            struct OverflowMaxLen(u8);
        };
        assert!(
            StrictDerive::from_encoding(overflow_max_len)
                .err()
                .unwrap()
                .to_string()
                .contains("u64::MAX")
        );

        let coexist_with_type: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", max_len = amplify::confined::U24MAX)]
            struct FullType(u8);
        };
        let type_engine = StrictDerive::try_from(coexist_with_type.clone()).unwrap();
        assert!(type_engine.derive_type().is_ok());
        let enc_engine = StrictDerive::from_encoding(coexist_with_type).unwrap();
        let ser_ts = enc_engine.derive_serialize().unwrap().to_string();
        assert!(ser_ts.contains("strict_types :: StrictSerialize"));
        assert!(ser_ts.contains("strict_types :: MaxLen < { amplify :: confined :: U24MAX } >"));

        let generic_skip: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", max_len = 128)]
            struct GenericPacket<A, B>(A, #[strict_type(skip)] B);
        };
        let engine = StrictDerive::from_encoding(generic_skip).unwrap();
        let ser_ts = engine.derive_serialize().unwrap().to_string();
        let deser_ts = engine.derive_deserialize().unwrap().to_string();
        assert!(ser_ts.contains("A : strict_types :: StrictEncode"));
        assert!(!ser_ts.contains("B :"));
        assert!(
            deser_ts.contains("A : strict_types :: StrictEncode + strict_types :: StrictDecode")
        );
        assert!(deser_ts.contains("B : :: core :: default :: Default"));

        let raw_union: DeriveInput = parse_quote! {
            #[strict_type(max_len = 8)]
            union RawUnion {
                a: u8,
            }
        };
        let union_eng = StrictDerive::from_encoding(raw_union).unwrap();
        assert!(
            union_eng
                .derive_serialize()
                .unwrap_err()
                .to_string()
                .contains("not supported in unions")
        );
        assert!(
            union_eng
                .derive_deserialize()
                .unwrap_err()
                .to_string()
                .contains("not supported in unions")
        );
    }
}
