// Derivation macro library for strict encoding.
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

//! Code generation for `#[derive(StrictDumb)]`.

use proc_macro2::{Span, TokenStream as TokenStream2};
use syn::{Error, Result};

use crate::params::{BoundMode, DataInner, FieldAttr, ParsedFields, StrictDerive};

fn field_dumb_expr(attr: &FieldAttr, crate_name: &syn::Path) -> TokenStream2 {
    match (&attr.dumb, attr.skip) {
        (Some(val), _) => quote! { #val },
        (None, true) => quote! { ::core::default::Default::default() },
        (None, false) => quote! { #crate_name::StrictDumb::strict_dumb() },
    }
}

impl StrictDerive {
    pub fn derive_dumb(&self) -> Result<TokenStream2> {
        self.reject_unsupported("StrictDumb")?;

        let crate_name = &self.conf.strict_crate;

        if let DataInner::Enum { variants, .. } = &self.inner {
            let mut dumb_variants = variants.iter().filter(|var| var.attr.dumb);
            let _ = dumb_variants.next();
            if let Some(dup) = dumb_variants.next() {
                return Err(Error::new_spanned(
                    &dup.name,
                    "only a single enum variant may be marked with `#[strict_type(dumb)]`",
                ));
            }
        }

        let (mode, body) = if let Some(dumb_expr) = &self.conf.dumb {
            (BoundMode::None, quote! {
                fn strict_dumb() -> Self {
                    #dumb_expr
                }
            })
        } else {
            let body = match &self.inner {
                DataInner::Struct(ParsedFields::Unit) => quote! {
                    fn strict_dumb() -> Self {
                        Self
                    }
                },
                DataInner::Struct(ParsedFields::Named(fields)) => {
                    let items = fields.iter().map(|named| {
                        let name = &named.name;
                        let expr = field_dumb_expr(&named.attr, crate_name);
                        quote! { #name: #expr }
                    });
                    quote! {
                        fn strict_dumb() -> Self {
                            Self {
                                #( #items ),*
                            }
                        }
                    }
                }
                DataInner::Struct(ParsedFields::Unnamed(fields)) => {
                    let items = fields
                        .iter()
                        .map(|field| field_dumb_expr(&field.attr, crate_name));
                    quote! {
                        fn strict_dumb() -> Self {
                            Self(#( #items ),*)
                        }
                    }
                }
                DataInner::Enum { variants, .. } => {
                    let dumb_variant = variants
                        .iter()
                        .rfind(|var| var.attr.dumb)
                        .map(|var| {
                            let name = &var.name;
                            match &var.fields {
                                ParsedFields::Unit => quote! { Self::#name },
                                ParsedFields::Named(fields) => {
                                    let items = fields.iter().map(|named| {
                                        let fname = &named.name;
                                        let expr = field_dumb_expr(&named.attr, crate_name);
                                        quote! { #fname: #expr }
                                    });
                                    quote! { Self::#name { #( #items ),* } }
                                }
                                ParsedFields::Unnamed(fields) => {
                                    let items = fields
                                        .iter()
                                        .map(|field| field_dumb_expr(&field.attr, crate_name));
                                    quote! { Self::#name(#( #items ),*) }
                                }
                            }
                        })
                        .ok_or_else(|| {
                            Error::new(
                                Span::call_site(),
                                "enum must mark one of its variants with `#[strict_type(dumb)]` \
                                 attribute, or provide a dumb value in eponym attribute at \
                                 container level",
                            )
                        })?;
                    quote! {
                        fn strict_dumb() -> Self {
                            #dumb_variant
                        }
                    }
                }
                DataInner::Union | DataInner::Uninhabited => unreachable!(),
            };
            (BoundMode::Dumb, body)
        };

        Ok(self.impl_trait(quote!(StrictDumb), mode, body))
    }
}

#[cfg(test)]
mod test {
    use syn::{DeriveInput, parse_quote};

    use super::*;

    #[test]
    fn unit_named_tuple_container_and_enum_dumb_expansions() {
        let unit: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test")]
            struct UnitStruct;
        };
        let ts = StrictDerive::try_from(unit)
            .unwrap()
            .derive_dumb()
            .unwrap()
            .to_string();
        assert!(ts.contains("fn strict_dumb () -> Self { Self }"));

        let named: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test")]
            struct NamedStruct {
                normal: u8,
                #[strict_type(dumb = 42)]
                custom: u16,
                #[strict_type(skip)]
                skipped: u32,
            }
        };
        let ts = StrictDerive::try_from(named)
            .unwrap()
            .derive_dumb()
            .unwrap()
            .to_string();
        assert!(ts.contains("normal : strict_types :: StrictDumb :: strict_dumb ()"));
        assert!(ts.contains("custom : 42"));
        assert!(ts.contains("skipped : :: core :: default :: Default :: default ()"));

        let tuple: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test")]
            struct TupleStruct(u8, #[strict_type(dumb = 7)] u16, #[strict_type(skip)] u32);
        };
        let ts = StrictDerive::try_from(tuple)
            .unwrap()
            .derive_dumb()
            .unwrap()
            .to_string();
        assert!(ts.contains(
            "Self (strict_types :: StrictDumb :: strict_dumb () , 7 , :: core :: default :: \
             Default :: default ())"
        ));

        let cont_override: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", dumb = Self(99))]
            struct Override<T>(T);
        };
        let ts = StrictDerive::try_from(cont_override)
            .unwrap()
            .derive_dumb()
            .unwrap()
            .to_string();
        assert!(ts.contains("Self (99)"));
        assert!(!ts.contains("T :"));

        let enum_unit: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", tags = order)]
            enum EnumUnit {
                #[strict_type(dumb)]
                UnitVar,
                Other(u8),
            }
        };
        assert!(
            StrictDerive::try_from(enum_unit)
                .unwrap()
                .derive_dumb()
                .unwrap()
                .to_string()
                .contains("Self :: UnitVar")
        );

        let enum_named: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", tags = order)]
            enum EnumNamed {
                #[strict_type(dumb)]
                NamedVar {
                    a: u8,
                    #[strict_type(dumb = 5)]
                    b: u16,
                    #[strict_type(skip)]
                    c: u32,
                },
            }
        };
        let ts = StrictDerive::try_from(enum_named)
            .unwrap()
            .derive_dumb()
            .unwrap()
            .to_string();
        assert!(ts.contains("Self :: NamedVar"));
        assert!(ts.contains("b : 5"));

        let enum_unnamed: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", tags = order)]
            enum EnumUnnamed {
                #[strict_type(dumb)]
                TupleVar(u8, #[strict_type(dumb = 9)] u16, #[strict_type(skip)] u32),
            }
        };
        let ts = StrictDerive::try_from(enum_unnamed)
            .unwrap()
            .derive_dumb()
            .unwrap()
            .to_string();
        assert!(ts.contains("Self :: TupleVar"));
    }

    #[test]
    fn reject_missing_dumb_variant_union_and_uninhabited() {
        let missing_dumb: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", tags = order)]
            enum MissingDumb {
                A(u8),
                B(u16),
            }
        };
        assert!(
            StrictDerive::try_from(missing_dumb)
                .unwrap()
                .derive_dumb()
                .unwrap_err()
                .to_string()
                .contains("enum must mark one of its variants")
        );

        let raw_union: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test")]
            union RawUnion {
                a: u8,
            }
        };
        assert!(
            StrictDerive::try_from(raw_union)
                .unwrap()
                .derive_dumb()
                .unwrap_err()
                .to_string()
                .contains("not supported in unions")
        );

        let uninhabited: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test")]
            enum EmptyEnum {}
        };
        assert!(
            StrictDerive::try_from(uninhabited)
                .unwrap()
                .derive_dumb()
                .unwrap_err()
                .to_string()
                .contains("uninhabited enums")
        );
    }
}
