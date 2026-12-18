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
    dead_code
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
//!
//! All four macros default the target crate path to `strict_types` when `crate` is omitted, so
//! downstream crates depending only on `strict_types` can derive all four traits with
//! `#[strict_type(lib = ...)]` and no `crate = ...` attribute or `strict_encoding` dependency.
//!
//! # Attributes
//!
//! Behavior of the derivation macros can be customized with the `#[strict_type(...)]`
//! attribute (and optionally `#[strict_encoding(...)]` on `StrictEncode` / `StrictDecode`) at
//! container, variant, and field levels:
//! - **Container level**: `lib = ...` (required for `StrictType` / `StrictDumb`, optional for
//!   `StrictEncode` / `StrictDecode`), `crate` / `crate = ...`, `rename = "..."`, `dumb = ...`,
//!   `tags = repr | order | custom`, `into_u8`, `try_from_u8`.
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

use proc_macro::TokenStream;
use syn::DeriveInput;

use crate::params::StrictDerive;

/// Derives `StrictDumb` implementation for the type.
#[proc_macro_derive(StrictDumb, attributes(strict_type))]
pub fn derive_strict_dumb(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as DeriveInput);
    StrictDerive::try_from(derive_input)
        .and_then(|engine| engine.derive_dumb())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Derives `StrictType` implementation (including schema introspection) for the type.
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
#[proc_macro_derive(StrictDecode, attributes(strict_type, strict_encoding))]
pub fn derive_strict_decode(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as DeriveInput);
    StrictDerive::from_encoding(derive_input)
        .and_then(|engine| engine.derive_decode())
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
}
