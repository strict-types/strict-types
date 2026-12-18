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

use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use quote::ToTokens;
use syn::{Error, Index, Path, Result};

use crate::params::{
    BoundMode, DataInner, EnumKind, ParsedFields, ParsedVariant, StrictDerive, VariantTags,
};

impl StrictDerive {
    pub fn derive_type(&self) -> Result<TokenStream2> {
        self.reject_unsupported("StrictType")?;

        let trait_crate = &self.conf.strict_crate;
        let type_name = &self.name;
        let lib_name = self
            .conf
            .lib
            .as_ref()
            .expect("`lib` checked in StrictDerive::try_from");

        let strict_name = match &self.conf.rename {
            Some(rename) => quote! {
                fn strict_name() -> ::core::option::Option<#trait_crate::TypeName> {
                    ::core::option::Option::Some(
                        const { #trait_crate::TypeName::from_static(#rename) }
                    )
                }
            },
            None => TokenStream2::new(),
        };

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
                        let names = non_skipped
                            .iter()
                            .map(|f| f.attr.field_name(&f.name))
                            .collect::<Vec<_>>();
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
                let sum_body = derive_sum_body(variants, tags)?;
                let impl_sum = self.impl_trait(quote!(StrictSum), sum_mode, sum_body);
                let (strict_build, impl_inner) = match kind {
                    EnumKind::Primitive => {
                        let build_fn = quote! {
                            fn strict_build<W: #trait_crate::TypedWrite>(
                                &self,
                                writer: W,
                            ) -> ::core::result::Result<W, #trait_crate::IoError> {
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
                        let build_fn = derive_union_build(variants, trait_crate)?;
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

fn derive_union_build(variants: &[ParsedVariant], trait_crate: &Path) -> Result<TokenStream2> {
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

fn derive_sum_body(variants: &[ParsedVariant], tags: VariantTags) -> Result<TokenStream2> {
    if variants.len() > 256 {
        return Err(Error::new(
            Span::call_site(),
            "enum cannot have more than 256 variants",
        ));
    }

    let mut orders = Vec::with_capacity(variants.len());
    let mut idents = Vec::with_capacity(variants.len());
    let mut renames = Vec::with_capacity(variants.len());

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
        let tag = match (tags, &variant.attr.tag) {
            (_, Some(tag)) => tag.to_token_stream(),
            (VariantTags::Repr, None) => quote! { Self::#name },
            (VariantTags::Order, None) => quote! { #index },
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

    Ok(quote! {
        const ALL_VARIANTS: &'static [(u8, &'static str)] = &[
            #( (#orders as u8, #renames) ),*
        ];

        fn variant_name(&self) -> &'static str {
            match self {
                #( Self::#idents => #renames, )*
            }
        }
    })
}
