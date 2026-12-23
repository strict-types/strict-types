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

//! Code generation for `#[derive(StrictDecode)]`.

use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use syn::{Error, Path, Result};

use crate::params::{
    BoundMode, DataInner, NamedFieldInfo, ParsedFields, ResolvedEnum, StrictDerive,
    UnnamedFieldInfo,
};

fn derive_struct_fields(
    fields: &[NamedFieldInfo],
    self_name: TokenStream2,
    crate_name: &Path,
) -> TokenStream2 {
    let mut decoded = Vec::with_capacity(fields.len());
    let mut skipped = Vec::new();
    for named_field in fields {
        if named_field.attr.skip {
            skipped.push(&named_field.name);
        } else {
            decoded.push(&named_field.name);
        }
    }
    quote! {
        ::core::result::Result::Ok(#self_name {
            #( #decoded: #crate_name::StrictDecode::strict_decode(reader)?, )*
            #( #skipped: ::core::default::Default::default(), )*
        })
    }
}

fn derive_tuple_fields(
    fields: &[UnnamedFieldInfo],
    self_name: TokenStream2,
    crate_name: &Path,
) -> TokenStream2 {
    let mut field_idx = Vec::with_capacity(fields.len());
    let mut field_vars = Vec::with_capacity(fields.len());
    for (index, field) in fields.iter().enumerate() {
        if field.attr.skip {
            field_vars.push(quote! { ::core::default::Default::default() });
        } else {
            let bind = Ident::new(&format!("__field_{index}"), Span::call_site());
            field_vars.push(quote! { #bind });
            field_idx.push(bind);
        }
    }
    quote! {
        #( let #field_idx = #crate_name::StrictDecode::strict_decode(reader)?; )*
        ::core::result::Result::Ok(#self_name( #( #field_vars ),* ))
    }
}

impl StrictDerive {
    pub fn derive_decode(&self) -> Result<TokenStream2> {
        self.reject_unsupported("StrictDecode")?;

        let crate_name = &self.conf.strict_crate;
        let type_name = &self.conf.type_name;

        let body = match &self.inner {
            DataInner::Struct(ParsedFields::Unit) => {
                return Err(Error::new(
                    Span::call_site(),
                    "StrictDecode must not be derived on unit types. Use just a unit type instead \
                     when encoding parent structure.",
                ));
            }
            DataInner::Struct(parsed @ ParsedFields::Named(fields)) => {
                parsed.validate_field_count(self.conf.span, "struct")?;
                let inner = derive_struct_fields(fields, quote! { Self }, crate_name);
                quote! {
                    fn strict_decode(
                        reader: &mut impl #crate_name::ReadRaw,
                    ) -> ::core::result::Result<Self, #crate_name::DecodeError> {
                        #inner
                    }
                }
            }
            DataInner::Struct(parsed @ ParsedFields::Unnamed(fields)) => {
                parsed.validate_field_count(self.conf.span, "tuple struct")?;
                let inner = derive_tuple_fields(fields, quote! { Self }, crate_name);
                quote! {
                    fn strict_decode(
                        reader: &mut impl #crate_name::ReadRaw,
                    ) -> ::core::result::Result<Self, #crate_name::DecodeError> {
                        #inner
                    }
                }
            }
            DataInner::Enum {
                kind,
                attr,
                variants,
            } => match self.resolve_enum(*kind, attr, variants)? {
                ResolvedEnum::Primitive {
                    variants,
                    const_check,
                } => {
                    let var_name = variants.iter().map(|v| &v.name);
                    quote! {
                        fn strict_decode(
                            reader: &mut impl #crate_name::ReadRaw,
                        ) -> ::core::result::Result<Self, #crate_name::DecodeError> {
                            #const_check
                            let tag = <u8 as #crate_name::StrictDecode>::strict_decode(reader)?;
                            match tag {
                                #( x if x == (Self::#var_name as u8) => ::core::result::Result::Ok(Self::#var_name), )*
                                wrong => ::core::result::Result::Err(#crate_name::DecodeError::EnumTagNotKnown(
                                    #type_name,
                                    wrong,
                                )),
                            }
                        }
                    }
                }
                ResolvedEnum::Associated { variants } => {
                    let mut arms = Vec::with_capacity(variants.len());
                    for (var, tag) in variants {
                        let var_name = &var.name;
                        let arm = match &var.fields {
                            ParsedFields::Unit => {
                                quote! {
                                    #tag => ::core::result::Result::Ok(Self::#var_name),
                                }
                            }
                            ParsedFields::Unnamed(fields) => {
                                let inner = derive_tuple_fields(
                                    fields,
                                    quote! { Self::#var_name },
                                    crate_name,
                                );
                                quote! {
                                    #tag => {
                                        #inner
                                    }
                                }
                            }
                            ParsedFields::Named(fields) => {
                                let inner = derive_struct_fields(
                                    fields,
                                    quote! { Self::#var_name },
                                    crate_name,
                                );
                                quote! {
                                    #tag => #inner,
                                }
                            }
                        };
                        arms.push(arm);
                    }

                    quote! {
                        fn strict_decode(
                            reader: &mut impl #crate_name::ReadRaw,
                        ) -> ::core::result::Result<Self, #crate_name::DecodeError> {
                            let tag = <u8 as #crate_name::StrictDecode>::strict_decode(reader)?;
                            match tag {
                                #( #arms )*
                                #[allow(unreachable_patterns)]
                                wrong => ::core::result::Result::Err(#crate_name::DecodeError::UnionTagNotKnown(
                                    #type_name,
                                    wrong,
                                )),
                            }
                        }
                    }
                }
            },
            DataInner::Union | DataInner::Uninhabited => unreachable!(),
        };

        Ok(self.impl_trait(quote!(StrictDecode), BoundMode::Decode, body))
    }
}

#[cfg(test)]
mod test {
    use syn::{DeriveInput, parse_quote};

    use super::*;

    #[test]
    fn reject_unit_union_uninhabited_and_all_skipped() {
        let unit: DeriveInput = parse_quote! {
            struct UnitType;
        };
        assert!(
            StrictDerive::from_encoding(unit)
                .unwrap()
                .derive_decode()
                .unwrap_err()
                .to_string()
                .contains("StrictDecode must not be derived on unit types")
        );

        let raw_union: DeriveInput = parse_quote! {
            union RawUnion {
                a: u8,
            }
        };
        assert!(
            StrictDerive::from_encoding(raw_union)
                .unwrap()
                .derive_decode()
                .unwrap_err()
                .to_string()
                .contains("not supported in unions")
        );

        let uninhabited: DeriveInput = parse_quote! {
            enum EmptyEnum {}
        };
        assert!(
            StrictDerive::from_encoding(uninhabited)
                .unwrap()
                .derive_decode()
                .unwrap_err()
                .to_string()
                .contains("uninhabited enums")
        );

        let all_skipped_named: DeriveInput = parse_quote! {
            struct AllSkipped {
                #[strict_type(skip)]
                a: u8,
            }
        };
        assert!(
            StrictDerive::from_encoding(all_skipped_named)
                .unwrap()
                .derive_decode()
                .unwrap_err()
                .to_string()
                .contains("non-skipped field")
        );

        let all_skipped_tuple: DeriveInput = parse_quote! {
            struct AllSkippedTuple(#[strict_encoding(skip)] u8);
        };
        assert!(
            StrictDerive::from_encoding(all_skipped_tuple)
                .unwrap()
                .derive_decode()
                .unwrap_err()
                .to_string()
                .contains("non-skipped field")
        );
    }

    #[test]
    fn decode_primitive_and_associated_enums_all_variant_shapes() {
        let prim: DeriveInput = parse_quote! {
            #[strict_type(tags = repr)]
            #[repr(u8)]
            enum Prim {
                Zero = 0,
                One = 1,
            }
        };
        let ts = StrictDerive::from_encoding(prim)
            .unwrap()
            .derive_decode()
            .unwrap()
            .to_string();
        assert!(ts.contains("EnumTagNotKnown (\"Prim\" , wrong ,)"));

        let assoc: DeriveInput = parse_quote! {
            #[strict_encoding(tags = order, rename = "WireAssoc")]
            enum Assoc {
                Empty,
                Tuple(u8, #[strict_type(skip)] u16, u32),
                Named {
                    a: u8,
                    #[strict_encoding(skip)]
                    skipped: u32,
                },
            }
        };
        let ts = StrictDerive::from_encoding(assoc)
            .unwrap()
            .derive_decode()
            .unwrap()
            .to_string();
        assert!(ts.contains("0u8 => :: core :: result :: Result :: Ok (Self :: Empty)"));
        assert!(ts.contains(
            "Self :: Tuple (__field_0 , :: core :: default :: Default :: default () , __field_2)"
        ));
        assert!(ts.contains("UnionTagNotKnown (\"WireAssoc\" , wrong ,)"));
    }
}
