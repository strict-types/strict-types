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

//! Code generation for `#[derive(StrictType)]` and associated structural subtraits.

use std::collections::BTreeMap;

use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use quote::ToTokens;
use syn::ext::IdentExt as _;
use syn::{Error, GenericParam, Index, LitStr, Path, Result};

use crate::params::{
    BoundMode, DataInner, EnumKind, NamedFieldInfo, ParsedFields, ParsedVariant, StrictDerive,
    VariantTags,
};

fn validate_type_name_str(s: &str, span: Span) -> Result<()> {
    if s.is_empty() || s.len() > 100 {
        return Err(Error::new(
            span,
            format!("strict type name `{s}` length must be between 1 and 100 characters"),
        ));
    }
    let bytes = s.as_bytes();
    if !bytes[0].is_ascii_uppercase() {
        return Err(Error::new(
            span,
            format!("strict type name `{s}` must start with an uppercase ASCII letter"),
        ));
    }
    if !bytes[1..]
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        return Err(Error::new(
            span,
            format!(
                "strict type name `{s}` must contain only ASCII alphanumeric or `_` characters"
            ),
        ));
    }
    Ok(())
}

fn validate_member_name_str(s: &str, span: Span, kind: &str) -> Result<()> {
    if s.is_empty() || s.len() > 100 {
        return Err(Error::new(
            span,
            format!("strict {kind} name `{s}` length must be between 1 and 100 characters"),
        ));
    }
    let bytes = s.as_bytes();
    if !(bytes[0].is_ascii_lowercase() || bytes[0] == b'_') {
        return Err(Error::new(
            span,
            format!("strict {kind} name `{s}` must start with a lowercase ASCII letter or `_`"),
        ));
    }
    if !bytes[1..]
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        return Err(Error::new(
            span,
            format!(
                "strict {kind} name `{s}` must contain only ASCII alphanumeric or `_` characters"
            ),
        ));
    }
    Ok(())
}

fn validate_unique_named_fields(fields: &[&NamedFieldInfo], context: &str) -> Result<Vec<LitStr>> {
    let mut names = Vec::with_capacity(fields.len());
    let mut seen: BTreeMap<String, &Ident> = BTreeMap::new();
    for f in fields {
        let lit = f.attr.field_name(&f.name);
        let val = lit.value();
        validate_member_name_str(&val, lit.span(), "field")?;
        if let Some(prev) = seen.insert(val.clone(), &f.name) {
            return Err(Error::new(
                lit.span(),
                format!(
                    "duplicate strict field name `{val}` in {context} (collides with field \
                     `{prev}`)"
                ),
            ));
        }
        names.push(lit);
    }
    Ok(names)
}

impl StrictDerive {
    fn emit_strict_name(&self, mode: BoundMode) -> Result<TokenStream2> {
        let trait_crate = &self.conf.strict_crate;
        if let Some(rename) = &self.conf.rename {
            validate_type_name_str(&rename.value(), rename.span())?;
            return Ok(quote! {
                fn strict_name() -> ::core::option::Option<#trait_crate::TypeName> {
                    ::core::option::Option::Some(
                        const { #trait_crate::TypeName::from_static(#rename) }
                    )
                }
            });
        }

        let base_name = self.name.unraw().to_string();
        validate_type_name_str(&base_name, self.name.span())?;

        let has_type_or_const = self
            .generics
            .params
            .iter()
            .any(|p| matches!(p, GenericParam::Type(_) | GenericParam::Const(_)));
        if !has_type_or_const {
            return Ok(quote! {
                fn strict_name() -> ::core::option::Option<#trait_crate::TypeName> {
                    ::core::option::Option::Some(
                        const { #trait_crate::TypeName::from_static(#base_name) }
                    )
                }
            });
        }

        let strict_params = self.strict_type_params(mode);
        let mut steps = Vec::new();
        for param in &self.generics.params {
            match param {
                GenericParam::Lifetime(_) => {}
                GenericParam::Type(tp) => {
                    let id = &tp.ident;
                    if strict_params.contains(id) {
                        steps.push(quote! { .push_strict::<#id>() });
                    } else {
                        steps.push(quote! { .push_raw::<#id>() });
                    }
                }
                GenericParam::Const(cp) => {
                    let id = &cp.ident;
                    steps.push(quote! { .push_const(#id) });
                }
            }
        }
        Ok(quote! {
            fn strict_name() -> ::core::option::Option<#trait_crate::TypeName> {
                ::core::option::Option::Some(
                    #trait_crate::TypeNameBuilder::new(#base_name)
                        #( #steps )*
                        .finish()
                )
            }
        })
    }

    pub fn derive_type(&self) -> Result<TokenStream2> {
        self.reject_unsupported("StrictType")?;

        let trait_crate = &self.conf.strict_crate;
        let type_name = &self.name;
        let lib_name = self
            .conf
            .lib
            .as_ref()
            .expect("`lib` checked in StrictDerive::try_from");

        match &self.inner {
            DataInner::Struct(fields) => {
                let (type_mode, impl_product) = match fields {
                    ParsedFields::Unit => (BoundMode::None, TokenStream2::new()),
                    ParsedFields::Named(_) | ParsedFields::Unnamed(_) => (
                        BoundMode::TypeStruct,
                        self.impl_trait(
                            quote!(StrictProduct),
                            BoundMode::TypeStruct,
                            TokenStream2::new(),
                        ),
                    ),
                };
                let (strict_build, impl_inner) = match fields {
                    ParsedFields::Unit => {
                        let build_fn = quote! {
                            fn strict_build<W: #trait_crate::TypedWrite>(
                                &self,
                                writer: W,
                            ) -> ::core::result::Result<W, #trait_crate::IoError> {
                                writer.write_unit::<Self>()
                            }
                        };
                        (build_fn, TokenStream2::new())
                    }
                    ParsedFields::Named(named_fields) => {
                        fields.validate_field_count(self.conf.span, "struct")?;
                        let non_skipped: Vec<_> =
                            named_fields.iter().filter(|f| !f.attr.skip).collect();
                        let names = validate_unique_named_fields(
                            &non_skipped,
                            &format!("struct `{type_name}`"),
                        )?;
                        let fidents = non_skipped.iter().map(|f| &f.name);
                        let build_fn = quote! {
                            fn strict_build<W: #trait_crate::TypedWrite>(
                                &self,
                                writer: W,
                            ) -> ::core::result::Result<W, #trait_crate::IoError> {
                                use #trait_crate::WriteStruct as _;
                                writer.write_struct::<Self>(|w| {
                                    ::core::result::Result::Ok(
                                        w #( .write_field(const { #trait_crate::FieldName::from_static(#names) }, &self.#fidents)? )*
                                            .complete()
                                    )
                                })
                            }
                        };
                        let struct_impl =
                            self.impl_trait(quote!(StrictStruct), BoundMode::TypeStruct, quote! {
                                const ALL_FIELDS: &'static [&'static str] = &[
                                    #( #names ),*
                                ];
                            });
                        (build_fn, struct_impl)
                    }
                    ParsedFields::Unnamed(unnamed_fields) => {
                        let field_count =
                            fields.validate_field_count(self.conf.span, "tuple struct")?;
                        let indices = unnamed_fields
                            .iter()
                            .enumerate()
                            .filter(|(_, f)| !f.attr.skip)
                            .map(|(i, _)| Index::from(i));
                        let build_fn = quote! {
                            fn strict_build<W: #trait_crate::TypedWrite>(
                                &self,
                                writer: W,
                            ) -> ::core::result::Result<W, #trait_crate::IoError> {
                                use #trait_crate::WriteTuple as _;
                                writer.write_tuple::<Self>(|w| {
                                    ::core::result::Result::Ok(
                                        w #( .write_field(&self.#indices)? )*
                                            .complete()
                                    )
                                })
                            }
                        };
                        let tuple_impl =
                            self.impl_trait(quote!(StrictTuple), BoundMode::TypeStruct, quote! {
                                const FIELD_COUNT: u8 = #field_count;
                            });
                        (build_fn, tuple_impl)
                    }
                };
                let strict_name = self.emit_strict_name(type_mode)?;
                let impl_type = self.impl_trait(quote!(StrictType), type_mode, quote! {
                    const STRICT_LIB_NAME: &'static str = #lib_name;

                    #strict_name
                    #strict_build
                });
                Ok(quote! {
                    #impl_type
                    #impl_product
                    #impl_inner
                })
            }
            DataInner::Enum {
                kind,
                attr: enum_attr,
                variants,
            } => {
                let Some(tags) = enum_attr.tags else {
                    return Err(Error::new(
                        self.conf.span,
                        "`strict_type` requires the `tags` argument for enum types",
                    ));
                };
                if *kind == EnumKind::Primitive && tags != VariantTags::Repr {
                    return Err(Error::new(
                        self.conf.span,
                        "primitive enum types must always use `tags = repr`",
                    ));
                }
                if *kind == EnumKind::Associated && tags == VariantTags::Repr {
                    return Err(Error::new(
                        self.conf.span,
                        "associated enum types cannot use `tags = repr`; use `tags = order` or \
                         `tags = custom`",
                    ));
                }

                let (impl_generics, ty_generics, where_clause) = self.generics.split_for_impl();

                let impl_try_from_u8 = if enum_attr.try_from_u8 {
                    let variant_name = variants.iter().map(|var| &var.name);
                    quote! {
                        #[automatically_derived]
                        impl #impl_generics ::core::convert::TryFrom<u8> for #type_name #ty_generics #where_clause {
                            type Error = #trait_crate::VariantError<u8>;
                            fn try_from(value: u8) -> ::core::result::Result<Self, Self::Error> {
                                match value {
                                    #( x if x == Self::#variant_name as u8 => ::core::result::Result::Ok(Self::#variant_name), )*
                                    wrong => ::core::result::Result::Err(#trait_crate::VariantError::with::<Self>(wrong)),
                                }
                            }
                        }
                    }
                } else {
                    TokenStream2::new()
                };

                let impl_into_u8 = if enum_attr.into_u8 {
                    quote! {
                        #[automatically_derived]
                        impl #impl_generics ::core::convert::From<#type_name #ty_generics> for u8 #where_clause {
                            #[inline]
                            fn from(value: #type_name #ty_generics) -> u8 {
                                value as u8
                            }
                        }
                    }
                } else {
                    TokenStream2::new()
                };

                let sum_mode = match kind {
                    EnumKind::Primitive => BoundMode::None,
                    EnumKind::Associated => BoundMode::TypeUnion,
                };
                let strict_name = self.emit_strict_name(sum_mode)?;
                let (sum_body, repr_const_item, repr_const_inline) =
                    derive_sum_body(type_name, self.generics.params.is_empty(), variants, tags)?;
                let impl_sum = self.impl_trait(quote!(StrictSum), sum_mode, sum_body);
                let (strict_build, impl_inner) = match kind {
                    EnumKind::Primitive => {
                        let build_fn = quote! {
                            fn strict_build<W: #trait_crate::TypedWrite>(
                                &self,
                                writer: W,
                            ) -> ::core::result::Result<W, #trait_crate::IoError> {
                                #repr_const_inline
                                writer.write_enum(*self)
                            }
                        };
                        (
                            build_fn,
                            self.impl_trait(
                                quote!(StrictEnum),
                                BoundMode::None,
                                TokenStream2::new(),
                            ),
                        )
                    }
                    EnumKind::Associated => {
                        let build_fn = derive_union_build(type_name, variants, trait_crate)?;
                        (
                            build_fn,
                            self.impl_trait(
                                quote!(StrictUnion),
                                BoundMode::TypeUnion,
                                TokenStream2::new(),
                            ),
                        )
                    }
                };
                let impl_type = self.impl_trait(quote!(StrictType), sum_mode, quote! {
                    const STRICT_LIB_NAME: &'static str = #lib_name;

                    #strict_name
                    #strict_build
                });

                Ok(quote! {
                    #repr_const_item
                    #impl_type
                    #impl_into_u8
                    #impl_try_from_u8
                    #impl_sum
                    #impl_inner
                })
            }
            DataInner::Union | DataInner::Uninhabited => unreachable!(),
        }
    }
}

fn derive_union_build(
    enum_name: &Ident,
    variants: &[ParsedVariant],
    trait_crate: &Path,
) -> Result<TokenStream2> {
    let mut define_steps = Vec::with_capacity(variants.len());
    let mut write_arms = Vec::with_capacity(variants.len());

    for variant in variants {
        let var_name = &variant.name;
        let vname_str = variant.attr.variant_name(var_name);

        let empty_pat = match &variant.fields {
            ParsedFields::Unit => Some(quote! { Self::#var_name }),
            ParsedFields::Unnamed(fields) if fields.is_empty() => {
                Some(quote! { Self::#var_name() })
            }
            ParsedFields::Named(fields) if fields.is_empty() => Some(quote! { Self::#var_name {} }),
            _ => None,
        };
        if let Some(pat) = empty_pat {
            define_steps.push(quote! {
                .define_unit(const { #trait_crate::VariantName::from_static(#vname_str) })
            });
            write_arms.push(quote! {
                #pat => u.write_unit(const { #trait_crate::VariantName::from_static(#vname_str) }),
            });
            continue;
        }

        match &variant.fields {
            ParsedFields::Unit => unreachable!(),
            ParsedFields::Unnamed(fields) => {
                let mut field_tys = Vec::new();
                let mut field_pats = Vec::with_capacity(fields.len());
                let mut field_binds = Vec::new();
                for (index, field) in fields.iter().enumerate() {
                    if field.attr.skip {
                        field_pats.push(quote! { _ });
                    } else {
                        let bind = Ident::new(&format!("__field_{index}"), Span::call_site());
                        field_tys.push(&field.ty);
                        field_pats.push(quote! { #bind });
                        field_binds.push(bind);
                    }
                }
                define_steps.push(quote! {
                    .define_tuple(const { #trait_crate::VariantName::from_static(#vname_str) }, |d| {
                        use #trait_crate::DefineTuple as _;
                        d #( .define_field::<#field_tys>() )* .complete()
                    })
                });
                write_arms.push(quote! {
                    Self::#var_name( #( #field_pats ),* ) => u.write_tuple(const { #trait_crate::VariantName::from_static(#vname_str) }, |w| {
                        use #trait_crate::WriteTuple as _;
                        ::core::result::Result::Ok(
                            w #( .write_field(#field_binds)? )* .complete()
                        )
                    }),
                });
            }
            ParsedFields::Named(fields) => {
                let non_skipped: Vec<_> = fields.iter().filter(|f| !f.attr.skip).collect();
                let _ = validate_unique_named_fields(
                    &non_skipped,
                    &format!("variant `{enum_name}::{var_name}`"),
                )?;
                let mut field_tys = Vec::new();
                let mut field_names = Vec::new();
                let mut field_pats = Vec::new();
                let mut field_binds = Vec::new();
                let mut has_skipped = false;
                for (index, named_field) in fields.iter().enumerate() {
                    if named_field.attr.skip {
                        has_skipped = true;
                    } else {
                        let orig_name = &named_field.name;
                        let fname_str = named_field.attr.field_name(orig_name);
                        let bind = Ident::new(&format!("__field_{index}"), Span::call_site());
                        field_tys.push(&named_field.ty);
                        field_names.push(fname_str);
                        field_pats.push(quote! { #orig_name: #bind });
                        field_binds.push(bind);
                    }
                }
                let rest = has_skipped.then(|| quote!(..));
                define_steps.push(quote! {
                    .define_struct(const { #trait_crate::VariantName::from_static(#vname_str) }, |d| {
                        use #trait_crate::DefineStruct as _;
                        d #( .define_field::<#field_tys>(const { #trait_crate::FieldName::from_static(#field_names) }) )*
                            .complete()
                    })
                });
                write_arms.push(quote! {
                    Self::#var_name { #( #field_pats, )* #rest } => u.write_struct(const { #trait_crate::VariantName::from_static(#vname_str) }, |w| {
                        use #trait_crate::WriteStruct as _;
                        ::core::result::Result::Ok(
                            w #( .write_field(const { #trait_crate::FieldName::from_static(#field_names) }, #field_binds)? )*
                                .complete()
                        )
                    }),
                });
            }
        }
    }

    Ok(quote! {
        fn strict_build<W: #trait_crate::TypedWrite>(
            &self,
            writer: W,
        ) -> ::core::result::Result<W, #trait_crate::IoError> {
            use #trait_crate::{DefineUnion as _, WriteUnion as _};
            writer.write_union::<Self>(|u| {
                let u = u #( #define_steps )* .complete();
                ::core::result::Result::Ok((match self {
                    #( #write_arms )*
                })?.complete())
            })
        }
    })
}

fn derive_sum_body(
    enum_name: &Ident,
    no_generics: bool,
    variants: &[ParsedVariant],
    tags: VariantTags,
) -> Result<(TokenStream2, TokenStream2, TokenStream2)> {
    if variants.len() > 256 {
        return Err(Error::new(
            Span::call_site(),
            "enum cannot have more than 256 variants",
        ));
    }

    let mut orders = Vec::with_capacity(variants.len());
    let mut idents = Vec::with_capacity(variants.len());
    let mut renames = Vec::with_capacity(variants.len());
    let mut seen_names: BTreeMap<String, &Ident> = BTreeMap::new();
    let mut seen_tags: [Option<&Ident>; 256] = [None; 256];

    for (index, variant) in variants.iter().enumerate() {
        let name = &variant.name;
        match &variant.fields {
            ParsedFields::Unit => {}
            ParsedFields::Named(_) | ParsedFields::Unnamed(_) => {
                variant
                    .fields
                    .validate_field_count(name.span(), "enum variant")?;
            }
        }
        let rename = variant.attr.variant_name(name);
        let rename_val = rename.value();
        validate_member_name_str(&rename_val, rename.span(), "variant")?;
        if let Some(prev) = seen_names.insert(rename_val.clone(), name) {
            return Err(Error::new(
                rename.span(),
                format!(
                    "duplicate strict variant name `{rename_val}` in enum `{enum_name}` (collides \
                     with variant `{prev}`)"
                ),
            ));
        }

        if tags == VariantTags::Repr && variant.attr.tag.is_some() {
            return Err(Error::new_spanned(
                name,
                "variant `tag` attribute is not allowed on primitive enums with `tags = repr`; \
                 specify enum discriminant `= ...` instead",
            ));
        }

        let tag = match (tags, &variant.attr.tag) {
            (_, Some(lit)) => {
                let val = lit.base10_parse::<u8>().map_err(|_| {
                    Error::new(
                        lit.span(),
                        format!("variant tag `{lit}` must be an integer in `0..=255`"),
                    )
                })?;
                if let Some(prev) = seen_tags[val as usize] {
                    return Err(Error::new(
                        lit.span(),
                        format!(
                            "duplicate variant tag `{val}` for variant `{name}` (already used by \
                             `{prev}`)"
                        ),
                    ));
                }
                seen_tags[val as usize] = Some(name);
                lit.to_token_stream()
            }
            (VariantTags::Repr, None) => quote! { Self::#name },
            (VariantTags::Order, None) => {
                let val = index as u8;
                if let Some(prev) = seen_tags[val as usize] {
                    return Err(Error::new_spanned(
                        name,
                        format!(
                            "duplicate variant tag `{val}` for variant `{name}` (already used by \
                             `{prev}`)"
                        ),
                    ));
                }
                seen_tags[val as usize] = Some(name);
                quote! { #index }
            }
            (VariantTags::Custom, None) => {
                return Err(Error::new_spanned(
                    name,
                    format!("tag is required for variant `{name}`"),
                ));
            }
        };
        orders.push(tag);
        renames.push(rename);
        idents.push(match variant.fields {
            ParsedFields::Unit => quote!(#name),
            ParsedFields::Named(_) => quote!(#name { .. }),
            ParsedFields::Unnamed(_) => quote!(#name(..)),
        });
    }

    let (repr_item, repr_inline) = if tags == VariantTags::Repr {
        let len = variants.len();
        let var_names: Vec<_> = variants.iter().map(|v| &v.name).collect();
        if no_generics {
            (
                quote! {
                    const _: () = {
                        let raw: [u128; #len] = [ #( #enum_name::#var_names as u128 ),* ];
                        let mut i = 0;
                        while i < #len {
                            ::core::assert!(
                                raw[i] <= u8::MAX as u128,
                                "enum variant discriminant exceeds u8 range (0..=255)"
                            );
                            let mut j = i + 1;
                            while j < #len {
                                ::core::assert!(raw[i] != raw[j], "duplicate u8 variant tag in strict enum");
                                j += 1;
                            }
                            i += 1;
                        }
                    };
                },
                TokenStream2::new(),
            )
        } else {
            (TokenStream2::new(), quote! {
                const {
                    let raw: [u128; #len] = [ #( Self::#var_names as u128 ),* ];
                    let mut i = 0;
                    while i < #len {
                        ::core::assert!(
                            raw[i] <= u8::MAX as u128,
                            "enum variant discriminant exceeds u8 range (0..=255)"
                        );
                        let mut j = i + 1;
                        while j < #len {
                            ::core::assert!(raw[i] != raw[j], "duplicate u8 variant tag in strict enum");
                            j += 1;
                        }
                        i += 1;
                    }
                }
            })
        }
    } else {
        (TokenStream2::new(), TokenStream2::new())
    };

    Ok((
        quote! {
            const ALL_VARIANTS: &'static [(u8, &'static str)] = &[
                #( (#orders as u8, #renames) ),*
            ];

            fn variant_name(&self) -> &'static str {
                match self {
                    #( Self::#idents => #renames ),*
                }
            }
        },
        repr_item,
        repr_inline,
    ))
}

#[cfg(test)]
mod tests {
    use syn::{DeriveInput, parse_quote};

    use super::*;

    #[test]
    fn reject_duplicate_camel_case_fields_and_variants_at_macro_time() {
        let dup_struct: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test")]
            struct Bad {
                foo_bar: u8,
                #[allow(non_snake_case)]
                fooBar: u16,
            }
        };
        let err = StrictDerive::try_from(dup_struct)
            .unwrap()
            .derive_type()
            .unwrap_err();
        assert!(
            err.to_string()
                .contains("duplicate strict field name `fooBar`")
        );

        let dup_variants: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", tags = order)]
            enum BadEnum {
                FirstItem(u8),
                #[strict_type(rename = "firstItem")]
                SecondItem(u8),
            }
        };
        let err = StrictDerive::try_from(dup_variants)
            .unwrap()
            .derive_type()
            .unwrap_err();
        assert!(
            err.to_string()
                .contains("duplicate strict variant name `firstItem`")
        );

        let dup_tags: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", tags = order)]
            enum BadTags {
                Alpha(u8),
                #[strict_type(tag = 0)]
                Beta(u8),
            }
        };
        let err = StrictDerive::try_from(dup_tags)
            .unwrap()
            .derive_type()
            .unwrap_err();
        assert!(err.to_string().contains("duplicate variant tag `0`"));
    }

    #[test]
    fn non_generic_strict_name_is_const_without_any_type_name() {
        let input: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test")]
            struct Plain<'a> {
                val: u8,
                #[strict_type(skip)]
                r: Option<&'a u8>,
            }
        };
        let tokens = StrictDerive::try_from(input)
            .unwrap()
            .derive_type()
            .unwrap()
            .to_string();
        assert!(tokens.contains("from_static (\"Plain\")"), "{tokens}");
        assert!(!tokens.contains("TypeNameBuilder"), "{tokens}");
    }

    #[test]
    fn type_and_member_name_validation_errors() {
        // Empty type rename & >100 chars type rename
        let empty_type_rename: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", rename = "")]
            struct ValidIdent(u8);
        };
        assert!(
            StrictDerive::try_from(empty_type_rename)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("length must be between 1 and 100")
        );

        let too_long_type = "A".repeat(101);
        let long_type_rename: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", rename = #too_long_type)]
            struct ValidIdent(u8);
        };
        assert!(
            StrictDerive::try_from(long_type_rename)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("length must be between 1 and 100")
        );

        // Type name not starting with uppercase ASCII letter
        let lower_type_rename: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", rename = "lowerType")]
            struct ValidIdent(u8);
        };
        assert!(
            StrictDerive::try_from(lower_type_rename)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("must start with an uppercase ASCII letter")
        );

        let unrenamed_lower: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test")]
            #[allow(non_camel_case_types)]
            struct lower_ident(u8);
        };
        assert!(
            StrictDerive::try_from(unrenamed_lower)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("must start with an uppercase ASCII letter")
        );

        // Type name with invalid non-alphanumeric character
        let bad_char_type: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", rename = "Bad-Type")]
            struct ValidIdent(u8);
        };
        assert!(
            StrictDerive::try_from(bad_char_type)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("must contain only ASCII alphanumeric or `_` characters")
        );

        // Field / variant member name: empty, >100 chars, uppercase start, invalid chars
        let empty_field: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test")]
            struct S {
                #[strict_type(rename = "")]
                a: u8,
            }
        };
        assert!(
            StrictDerive::try_from(empty_field)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("strict field name `` length must be between 1 and 100")
        );

        let too_long_member = "a".repeat(101);
        let long_field: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test")]
            struct S {
                #[strict_type(rename = #too_long_member)]
                a: u8,
            }
        };
        assert!(
            StrictDerive::try_from(long_field)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("length must be between 1 and 100")
        );

        let upper_field: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test")]
            struct S {
                #[strict_type(rename = "UpperStart")]
                a: u8,
            }
        };
        assert!(
            StrictDerive::try_from(upper_field)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("must start with a lowercase ASCII letter or `_`")
        );

        let bad_char_variant: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", tags = order)]
            enum E {
                #[strict_type(rename = "bad-variant")]
                A(u8),
            }
        };
        assert!(
            StrictDerive::try_from(bad_char_variant)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("must contain only ASCII alphanumeric or `_` characters")
        );

        // Duplicate field name inside an enum struct variant
        let dup_variant_field: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", tags = order)]
            enum E {
                Var {
                    first_val: u8,
                    #[strict_type(rename = "firstVal")]
                    second_val: u16,
                },
            }
        };
        assert!(
            StrictDerive::try_from(dup_variant_field)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("duplicate strict field name `firstVal` in variant `E::Var`")
        );
    }

    #[test]
    fn lifetime_plus_type_and_const_generics_in_strict_name() {
        let renamed: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", rename = "ExplicitName")]
            struct OrigName(u8);
        };
        let ts_ren = StrictDerive::try_from(renamed)
            .unwrap()
            .derive_type()
            .unwrap()
            .to_string();
        assert!(ts_ren.contains("\"ExplicitName\""));

        let named_union: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", tags = order)]
            enum RichUnion {
                #[strict_type(dumb)]
                Unit,
                Tuple(u8, #[strict_type(skip)] u16),
                Struct {
                    alpha: u8,
                    #[strict_type(skip)]
                    skipped: u16,
                },
            }
        };
        let ts_union = StrictDerive::try_from(named_union)
            .unwrap()
            .derive_type()
            .unwrap()
            .to_string();
        assert!(ts_union.contains("define_struct"));
        assert!(ts_union.contains("write_struct"));
        let input: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test")]
            struct Mixed<'a, T, Raw, const N: usize> {
                item: T,
                marker: core::marker::PhantomData<Raw>,
                #[strict_type(skip)]
                borrow: Option<&'a [u8; N]>,
            }
        };
        let ts = StrictDerive::try_from(input)
            .unwrap()
            .derive_type()
            .unwrap()
            .to_string();
        assert!(ts.contains("TypeNameBuilder :: new (\"Mixed\")"));
        assert!(ts.contains(". push_strict :: < T > ()"));
        assert!(ts.contains(". push_raw :: < Raw > ()"));
        assert!(ts.contains(". push_const (N)"));
    }

    #[test]
    fn enum_tags_sum_body_and_union_build_branches() {
        // Unsupported union and uninhabited enum
        let u: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test")]
            union U {
                a: u8,
            }
        };
        assert!(
            StrictDerive::try_from(u)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("not supported in unions")
        );

        // Missing tags
        let missing_tags: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test")]
            enum NoTags {
                A,
            }
        };
        assert!(
            StrictDerive::try_from(missing_tags)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("requires the `tags` argument")
        );

        // Primitive enum with tags != repr
        let prim_order: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", tags = order)]
            enum PrimOrder {
                A,
                B,
            }
        };
        assert!(
            StrictDerive::try_from(prim_order)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("primitive enum types must always use `tags = repr`")
        );

        // Associated enum with tags = repr
        let assoc_repr: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", tags = repr)]
            enum AssocRepr {
                A(u8),
            }
        };
        assert!(
            StrictDerive::try_from(assoc_repr)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("associated enum types cannot use `tags = repr`")
        );

        // > 256 variants
        let many = (0..257).map(|i| Ident::new(&format!("V{i}"), Span::call_site()));
        let too_many: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", tags = order)]
            enum TooMany {
                #( #many(u8), )*
            }
        };
        assert!(
            StrictDerive::try_from(too_many)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("more than 256 variants")
        );

        // Variant `tag = ...` on primitive `tags = repr` enum
        let repr_with_tag: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", tags = repr)]
            #[repr(u8)]
            enum ReprWithTag {
                #[strict_type(tag = 1)]
                A = 1,
            }
        };
        assert!(
            StrictDerive::try_from(repr_with_tag)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("not allowed on primitive enums")
        );

        // Variant tag out of u8 range
        let overflow_tag: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", tags = custom)]
            enum OverflowTag {
                #[strict_type(tag = 256)]
                A(u8),
            }
        };
        assert!(
            StrictDerive::try_from(overflow_tag)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("must be an integer in `0..=255`")
        );

        // Duplicate tag via `tags = order` implicit index colliding with earlier explicit `tag = 1`
        let order_collision: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", tags = order)]
            enum OrderCollision {
                #[strict_type(tag = 1)]
                First(u8),
                Second(u8),
            }
        };
        assert!(
            StrictDerive::try_from(order_collision)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("duplicate variant tag `1` for variant `Second`")
        );

        // Missing tag on `tags = custom`
        let missing_custom: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", tags = custom)]
            enum MissingCustom {
                #[strict_type(tag = 1)]
                First(u8),
                Second(u8),
            }
        };
        assert!(
            StrictDerive::try_from(missing_custom)
                .unwrap()
                .derive_type()
                .unwrap_err()
                .to_string()
                .contains("tag is required for variant `Second`")
        );

        // Primitive `tags = repr` enum with const generic (inline const check, without into_u8 /
        // try_from_u8)
        let generic_prim: DeriveInput = parse_quote! {
            #[strict_type(lib = "Test", tags = repr)]
            #[repr(u8)]
            enum GenericPrim<const N: usize> {
                Zero = 0,
                One = 1,
            }
        };
        let ts = StrictDerive::try_from(generic_prim)
            .unwrap()
            .derive_type()
            .unwrap()
            .to_string();
        assert!(ts.contains("Self :: Zero as u128"));
        assert!(!ts.contains("TryFrom"));

        // Direct test of `derive_union_build` empty unnamed `()` and empty named `{}` unit arms
        let variants = vec![
            ParsedVariant {
                name: Ident::new("EmptyTuple", Span::call_site()),
                attr: Default::default(),
                fields: ParsedFields::Unnamed(Vec::new()),
            },
            ParsedVariant {
                name: Ident::new("EmptyStruct", Span::call_site()),
                attr: Default::default(),
                fields: ParsedFields::Named(Vec::new()),
            },
        ];
        let trait_crate: Path = parse_quote!(strict_types);
        let union_ts = derive_union_build(
            &Ident::new("Demo", Span::call_site()),
            &variants,
            &trait_crate,
        )
        .unwrap()
        .to_string();
        assert!(union_ts.contains("Self :: EmptyTuple () => u . write_unit"));
        assert!(union_ts.contains("Self :: EmptyStruct { } => u . write_unit"));
    }
}
