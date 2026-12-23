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

//! Attribute parsing, generic trait-bound inference, and AST representation for strict derive
//! macros.

use std::cell::OnceCell;
use std::collections::BTreeSet;

use amplify_syn::{ArgValueReq, AttrReq, ParametrizedAttr, Value, ValueClass, collect_all};
use heck::ToLowerCamelCase;
use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{
    Attribute, Data, DeriveInput, Error, Field, Fields, GenericArgument, Generics, Lit, LitInt,
    LitStr, Path, PathArguments, Result, Type, parse_quote,
};

const ATTR: &str = "strict_type";
const ATTR_ENCODING: &str = "strict_encoding";
const ATTR_CRATE: &str = "crate";
const ATTR_LIB: &str = "lib";
const ATTR_RENAME: &str = "rename";
const ATTR_DUMB: &str = "dumb";
const ATTR_TAGS: &str = "tags";
const ATTR_TAGS_ORDER: &str = "order";
const ATTR_TAGS_REPR: &str = "repr";
const ATTR_TAGS_CUSTOM: &str = "custom";
const ATTR_TAG: &str = "tag";
const ATTR_SKIP: &str = "skip";
const ATTR_INTO_U8: &str = "into_u8";
const ATTR_TRY_FROM_U8: &str = "try_from_u8";
const ATTR_MAX_LEN: &str = "max_len";

fn base_container_rules() -> AttrReq {
    AttrReq::new(ATTR)
        .arg(ATTR_CRATE, ArgValueReq::Optional(ValueClass::Path))
        .mandatory(ATTR_LIB, ArgValueReq::required(ValueClass::Any))
        .arg(ATTR_RENAME, ArgValueReq::required(ValueClass::Str))
        .arg(ATTR_DUMB, ArgValueReq::required(ValueClass::Any))
        .arg(ATTR_TAGS, ArgValueReq::required(ValueClass::Ident))
        .arg(ATTR_MAX_LEN, ArgValueReq::required(ValueClass::Any))
}

fn enc_struct_container_rules(attr_name: &'static str) -> AttrReq {
    AttrReq::new(attr_name)
        .arg(ATTR_CRATE, ArgValueReq::Optional(ValueClass::Path))
        .arg(ATTR_LIB, ArgValueReq::required(ValueClass::Any))
        .arg(ATTR_RENAME, ArgValueReq::required(ValueClass::Str))
        .arg(ATTR_DUMB, ArgValueReq::required(ValueClass::Any))
        .arg(ATTR_MAX_LEN, ArgValueReq::required(ValueClass::Any))
}

fn enc_enum_container_rules(attr_name: &'static str) -> AttrReq {
    enc_struct_container_rules(attr_name)
        .arg(ATTR_TAGS, ArgValueReq::required(ValueClass::Ident))
        .arg(ATTR_TRY_FROM_U8, ArgValueReq::Prohibited)
        .arg(ATTR_INTO_U8, ArgValueReq::Prohibited)
}

fn named_field_rules(attr_name: &'static str) -> AttrReq {
    AttrReq::new(attr_name)
        .arg(ATTR_DUMB, ArgValueReq::required(ValueClass::Any))
        .arg(ATTR_RENAME, ArgValueReq::required(ValueClass::Str))
        .arg(ATTR_SKIP, ArgValueReq::Prohibited)
}

fn unnamed_field_rules(attr_name: &'static str) -> AttrReq {
    AttrReq::new(attr_name)
        .arg(ATTR_DUMB, ArgValueReq::required(ValueClass::Any))
        .arg(ATTR_SKIP, ArgValueReq::Prohibited)
}

fn variant_rules(attr_name: &'static str) -> AttrReq {
    AttrReq::new(attr_name)
        .arg(ATTR_RENAME, ArgValueReq::required(ValueClass::Str))
        .arg(ATTR_TAG, ArgValueReq::required(ValueClass::Int))
        .arg(ATTR_DUMB, ArgValueReq::Prohibited)
}

struct RulePair {
    strict_type: OnceCell<AttrReq>,
    strict_encoding: OnceCell<AttrReq>,
}

impl RulePair {
    const fn new() -> Self {
        Self {
            strict_type: OnceCell::new(),
            strict_encoding: OnceCell::new(),
        }
    }

    fn merge(
        &self,
        attrs: &[Attribute],
        init: fn(&'static str) -> AttrReq,
    ) -> Result<(Option<ParametrizedAttr>, Option<ParametrizedAttr>)> {
        let st = if attrs.iter().any(|attr| attr.path().is_ident(ATTR)) {
            Some(self.strict_type.get_or_init(|| init(ATTR)).merged(attrs)?)
        } else {
            None
        };
        let se = if attrs.iter().any(|attr| attr.path().is_ident(ATTR_ENCODING)) {
            Some(
                self.strict_encoding
                    .get_or_init(|| init(ATTR_ENCODING))
                    .merged(attrs)?,
            )
        } else {
            None
        };
        Ok((st, se))
    }
}

thread_local! {
    static STRUCT_RULES: OnceCell<AttrReq> = const { OnceCell::new() };
    static PRIM_ENUM_RULES: OnceCell<AttrReq> = const { OnceCell::new() };
    static ASSOC_ENUM_RULES: OnceCell<AttrReq> = const { OnceCell::new() };
    static NAMED_FIELD_RULES: OnceCell<AttrReq> = const { OnceCell::new() };
    static UNNAMED_FIELD_RULES: OnceCell<AttrReq> = const { OnceCell::new() };
    static VARIANT_RULES: OnceCell<AttrReq> = const { OnceCell::new() };

    static ENC_STRUCT_RULES: RulePair = const { RulePair::new() };
    static ENC_ENUM_RULES: RulePair = const { RulePair::new() };
    static ENC_NAMED_FIELD_RULES: RulePair = const { RulePair::new() };
    static ENC_UNNAMED_FIELD_RULES: RulePair = const { RulePair::new() };
    static ENC_VARIANT_RULES: RulePair = const { RulePair::new() };
}

fn merge_struct_attrs(attrs: &[Attribute]) -> Result<ParametrizedAttr> {
    STRUCT_RULES.with(|cell| cell.get_or_init(base_container_rules).merged(attrs))
}

fn merge_enum_attrs(primitive: bool, attrs: &[Attribute]) -> Result<ParametrizedAttr> {
    if primitive {
        PRIM_ENUM_RULES.with(|cell| {
            cell.get_or_init(|| {
                base_container_rules()
                    .arg(ATTR_TRY_FROM_U8, ArgValueReq::Prohibited)
                    .arg(ATTR_INTO_U8, ArgValueReq::Prohibited)
            })
            .merged(attrs)
        })
    } else {
        ASSOC_ENUM_RULES.with(|cell| cell.get_or_init(base_container_rules).merged(attrs))
    }
}

fn merge_field_attrs(named: bool, attrs: &[Attribute]) -> Result<ParametrizedAttr> {
    if named {
        NAMED_FIELD_RULES.with(|cell| cell.get_or_init(|| named_field_rules(ATTR)).merged(attrs))
    } else {
        UNNAMED_FIELD_RULES
            .with(|cell| cell.get_or_init(|| unnamed_field_rules(ATTR)).merged(attrs))
    }
}

fn merge_variant_attrs(attrs: &[Attribute]) -> Result<ParametrizedAttr> {
    VARIANT_RULES.with(|cell| cell.get_or_init(|| variant_rules(ATTR)).merged(attrs))
}

fn merge_enc_struct_attrs(
    attrs: &[Attribute],
) -> Result<(Option<ParametrizedAttr>, Option<ParametrizedAttr>)> {
    ENC_STRUCT_RULES.with(|pair| pair.merge(attrs, enc_struct_container_rules))
}

fn merge_enc_enum_attrs(
    attrs: &[Attribute],
) -> Result<(Option<ParametrizedAttr>, Option<ParametrizedAttr>)> {
    ENC_ENUM_RULES.with(|pair| pair.merge(attrs, enc_enum_container_rules))
}

fn merge_enc_field_attrs(
    named: bool,
    attrs: &[Attribute],
) -> Result<(Option<ParametrizedAttr>, Option<ParametrizedAttr>)> {
    if named {
        ENC_NAMED_FIELD_RULES.with(|pair| pair.merge(attrs, named_field_rules))
    } else {
        ENC_UNNAMED_FIELD_RULES.with(|pair| pair.merge(attrs, unnamed_field_rules))
    }
}

fn merge_enc_variant_attrs(
    attrs: &[Attribute],
) -> Result<(Option<ParametrizedAttr>, Option<ParametrizedAttr>)> {
    ENC_VARIANT_RULES.with(|pair| pair.merge(attrs, variant_rules))
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum EnumKind {
    Primitive,
    Associated,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum VariantTags {
    Repr,
    Order,
    Custom,
}

pub struct ContainerAttr {
    pub span: Span,
    pub strict_crate: Path,
    pub type_name: String,
    pub lib: Option<Value>,
    pub rename: Option<LitStr>,
    pub dumb: Option<Value>,
    pub max_len: Option<TokenStream2>,
}

pub struct EnumAttr {
    pub tags: Option<VariantTags>,
    pub try_from_u8: bool,
    pub into_u8: bool,
}

#[derive(Default)]
pub struct FieldAttr {
    pub dumb: Option<Value>,
    pub rename: Option<LitStr>,
    pub skip: bool,
}

#[derive(Default)]
pub struct VariantAttr {
    pub dumb: bool,
    pub rename: Option<LitStr>,
    pub tag: Option<LitInt>,
    pub tag_u8: Option<(Span, u8)>,
}

pub struct NamedFieldInfo {
    pub name: Ident,
    pub ty: Type,
    pub attr: FieldAttr,
}

pub struct UnnamedFieldInfo {
    pub ty: Type,
    pub attr: FieldAttr,
}

pub enum ParsedFields {
    Unit,
    Named(Vec<NamedFieldInfo>),
    Unnamed(Vec<UnnamedFieldInfo>),
}

impl ParsedFields {
    pub fn validate_field_count(&self, span: Span, kind: &str) -> Result<u8> {
        let count = match self {
            ParsedFields::Unit => 0,
            ParsedFields::Named(fields) => fields.iter().filter(|f| !f.attr.skip).count(),
            ParsedFields::Unnamed(fields) => fields.iter().filter(|f| !f.attr.skip).count(),
        };
        if count == 0 {
            return Err(Error::new(
                span,
                format!("{kind} must contain at least one non-skipped field"),
            ));
        }
        u8::try_from(count).map_err(|_| {
            Error::new(
                span,
                format!("{kind} cannot contain more than 255 non-skipped fields"),
            )
        })
    }
}

pub struct ParsedVariant {
    pub name: Ident,
    pub attr: VariantAttr,
    pub fields: ParsedFields,
}

pub enum DataInner {
    Struct(ParsedFields),
    Enum {
        kind: EnumKind,
        attr: EnumAttr,
        variants: Vec<ParsedVariant>,
    },
    Union,
    Uninhabited,
}

pub enum ResolvedEnum<'a> {
    Primitive {
        variants: &'a [ParsedVariant],
        const_check: TokenStream2,
    },
    Associated {
        variants: Vec<(&'a ParsedVariant, u8)>,
    },
}

fn parse_u8_tag_from_attr(attr: &ParametrizedAttr) -> Result<Option<(Span, u8)>> {
    match attr.value(ATTR_TAG) {
        Some(Value::Lit(Lit::Int(lit))) => {
            let val = lit.base10_parse::<u8>().map_err(|_| {
                Error::new(
                    lit.span(),
                    format!("variant `tag` value `{lit}` must fit in `u8` (0..=255)"),
                )
            })?;
            Ok(Some((lit.span(), val)))
        }
        _ => Ok(None),
    }
}

fn parse_tags_from_attr(attr: &ParametrizedAttr) -> Result<Option<VariantTags>> {
    let Some(val) = attr.value(ATTR_TAGS) else {
        return Ok(None);
    };
    match val.as_ident() {
        Some(id) if id == ATTR_TAGS_REPR => Ok(Some(VariantTags::Repr)),
        Some(id) if id == ATTR_TAGS_ORDER => Ok(Some(VariantTags::Order)),
        Some(id) if id == ATTR_TAGS_CUSTOM => Ok(Some(VariantTags::Custom)),
        _ => Err(val.error(format!(
            "invalid enum strict encoding value for `tags` attribute `{}`; only `repr`, `order` \
             or `custom` are allowed",
            quote!(#val)
        ))),
    }
}

impl FieldAttr {
    pub fn read(attrs: &[Attribute], named: bool) -> Result<Self> {
        if !attrs.iter().any(|attr| attr.path().is_ident(ATTR)) {
            return Ok(Self::default());
        }
        let attr = merge_field_attrs(named, attrs)?;
        Ok(FieldAttr {
            dumb: attr.value(ATTR_DUMB).cloned(),
            rename: named.then(|| attr.str(ATTR_RENAME).cloned()).flatten(),
            skip: attr.has(ATTR_SKIP),
        })
    }

    pub fn read_encoding(attrs: &[Attribute], named: bool) -> Result<Self> {
        let (st, se) = merge_enc_field_attrs(named, attrs)?;
        let skip = st.as_ref().is_some_and(|a| a.has(ATTR_SKIP))
            || se.as_ref().is_some_and(|a| a.has(ATTR_SKIP));
        Ok(FieldAttr {
            dumb: None,
            rename: None,
            skip,
        })
    }

    pub fn field_name(&self, name: &Ident) -> LitStr {
        match &self.rename {
            None => LitStr::new(&name.unraw().to_string().to_lower_camel_case(), name.span()),
            Some(name) => name.clone(),
        }
    }
}

impl VariantAttr {
    pub fn read(attrs: &[Attribute]) -> Result<Self> {
        if !attrs.iter().any(|attr| attr.path().is_ident(ATTR)) {
            return Ok(Self::default());
        }
        let attr = merge_variant_attrs(attrs)?;
        let tag = match attr.value(ATTR_TAG) {
            Some(Value::Lit(Lit::Int(lit))) => Some(lit.clone()),
            _ => None,
        };
        Ok(VariantAttr {
            dumb: attr.has(ATTR_DUMB),
            rename: attr.str(ATTR_RENAME).cloned(),
            tag,
            tag_u8: None,
        })
    }

    pub fn read_encoding(attrs: &[Attribute]) -> Result<Self> {
        let (st, se) = merge_enc_variant_attrs(attrs)?;
        let st_tag = st
            .as_ref()
            .map(parse_u8_tag_from_attr)
            .transpose()?
            .flatten();
        let se_tag = se
            .as_ref()
            .map(parse_u8_tag_from_attr)
            .transpose()?
            .flatten();
        let tag_u8 = match (st_tag, se_tag) {
            (Some(_), Some((span, _))) => {
                return Err(Error::new(
                    span,
                    "duplicate `tag` argument across `#[strict_type]` and `#[strict_encoding]`",
                ));
            }
            (None, Some(tag)) | (Some(tag), None) => Some(tag),
            (None, None) => None,
        };
        Ok(VariantAttr {
            dumb: false,
            rename: None,
            tag: None,
            tag_u8,
        })
    }

    pub fn variant_name(&self, name: &Ident) -> LitStr {
        match &self.rename {
            None => {
                let mut camel_case = name.unraw().to_string().to_lower_camel_case();
                if camel_case
                    .chars()
                    .next()
                    .is_some_and(|first| !first.is_alphabetic())
                {
                    camel_case.insert(0, '_');
                }
                LitStr::new(&camel_case, name.span())
            }
            Some(name) => name.clone(),
        }
    }
}

fn parse_fields_with(
    fields: Fields,
    read_field: fn(&[Attribute], bool) -> Result<FieldAttr>,
) -> Result<ParsedFields> {
    match fields {
        Fields::Unit => Ok(ParsedFields::Unit),
        Fields::Named(named) => {
            let items = collect_all(named.named.into_iter().map(
                |Field {
                     attrs, ident, ty, ..
                 }| {
                    let attr = read_field(&attrs, true)?;
                    Ok(NamedFieldInfo {
                        name: ident.expect("named field always has an ident"),
                        ty,
                        attr,
                    })
                },
            ))?;
            Ok(ParsedFields::Named(items))
        }
        Fields::Unnamed(unnamed) => {
            let items =
                collect_all(unnamed.unnamed.into_iter().map(|Field { attrs, ty, .. }| {
                    let attr = read_field(&attrs, false)?;
                    Ok(UnnamedFieldInfo { ty, attr })
                }))?;
            Ok(ParsedFields::Unnamed(items))
        }
    }
}

fn parse_fields(fields: Fields) -> Result<ParsedFields> {
    parse_fields_with(fields, FieldAttr::read)
}

fn parse_enc_fields(fields: Fields) -> Result<ParsedFields> {
    parse_fields_with(fields, FieldAttr::read_encoding)
}

fn crate_from_attr(attr: &ParametrizedAttr) -> Option<Path> {
    attr.has(ATTR_CRATE).then(|| {
        attr.value(ATTR_CRATE)
            .and_then(Value::as_path)
            .cloned()
            .unwrap_or_else(|| parse_quote!(crate))
    })
}

fn rename_from_attr(attr: &ParametrizedAttr) -> Option<String> {
    match attr.value(ATTR_RENAME) {
        Some(Value::Lit(Lit::Str(s))) => Some(s.value()),
        _ => None,
    }
}

fn parse_max_len_from_attr(attr: &ParametrizedAttr) -> Result<Option<(Span, TokenStream2)>> {
    let Some(val) = attr.value(ATTR_MAX_LEN) else {
        return Ok(None);
    };
    let span = val.span();
    let tokens = match val {
        Value::Lit(Lit::Int(lit)) => {
            if lit.base10_digits().starts_with('-') {
                return Err(Error::new(lit.span(), "`max_len` cannot be negative"));
            }
            let suffix = lit.suffix();
            if !suffix.is_empty() && suffix != "usize" {
                return Err(Error::new(
                    lit.span(),
                    format!("`max_len` integer literal `{lit}` must have type `usize`"),
                ));
            }
            let parsed = lit.base10_parse::<u128>().map_err(|_| {
                Error::new(
                    lit.span(),
                    format!("`max_len` value `{lit}` is not a valid non-negative integer"),
                )
            })?;
            if parsed > u64::MAX as u128 {
                return Err(Error::new(
                    lit.span(),
                    format!("`max_len` value `{lit}` must not exceed `u64::MAX`"),
                ));
            }
            quote!(#lit)
        }
        Value::Lit(lit) => {
            return Err(Error::new(
                lit.span(),
                "invalid `max_len` literal; expected a `usize` integer literal, constant path, or \
                 const expression",
            ));
        }
        Value::Type(ty) => {
            if let Some(ident) = val.as_ident() {
                quote!(#ident)
            } else if matches!(ty, Type::Path(_)) {
                quote!({ #ty })
            } else {
                return Err(val.error(
                    "invalid `max_len` argument; expected a `usize` integer literal, constant \
                     path, or const expression",
                ));
            }
        }
        Value::Expr(expr) => match expr {
            syn::Expr::Unary(u) if matches!(u.op, syn::UnOp::Neg(_)) => {
                return Err(Error::new(span, "`max_len` cannot be negative"));
            }
            syn::Expr::Block(_) => quote!(#expr),
            _ => quote!({ #expr }),
        },
    };
    Ok(Some((span, tokens)))
}

fn extract_container_attr(
    params: ParametrizedAttr,
    item_ident: &Ident,
) -> Result<(ContainerAttr, ParametrizedAttr)> {
    let Some(lib) = params.value(ATTR_LIB).cloned() else {
        return Err(Error::new_spanned(
            item_ident,
            format!("`#[{ATTR}({ATTR_LIB} = ...)]` attribute is required"),
        ));
    };
    let strict_crate = crate_from_attr(&params).unwrap_or_else(|| parse_quote!(strict_types));
    let rename = params.str(ATTR_RENAME).cloned();
    let type_name = rename
        .as_ref()
        .map(LitStr::value)
        .unwrap_or_else(|| item_ident.unraw().to_string());
    let max_len = parse_max_len_from_attr(&params)?.map(|(_, tokens)| tokens);
    let conf = ContainerAttr {
        span: params.span(),
        strict_crate,
        type_name,
        lib: Some(lib),
        rename,
        dumb: params.value(ATTR_DUMB).cloned(),
        max_len,
    };
    Ok((conf, params))
}

fn extract_enc_container_attr(
    st: Option<&ParametrizedAttr>,
    se: Option<&ParametrizedAttr>,
    item_ident: &Ident,
) -> Result<ContainerAttr> {
    let span = se
        .or(st)
        .map(ParametrizedAttr::span)
        .unwrap_or_else(|| item_ident.span());
    let strict_crate = se
        .and_then(crate_from_attr)
        .or_else(|| st.and_then(crate_from_attr))
        .unwrap_or_else(|| parse_quote!(strict_types));
    let type_name = se
        .and_then(rename_from_attr)
        .or_else(|| st.and_then(rename_from_attr))
        .unwrap_or_else(|| item_ident.unraw().to_string());
    let st_max_len = st.map(parse_max_len_from_attr).transpose()?.flatten();
    let se_max_len = se.map(parse_max_len_from_attr).transpose()?.flatten();
    let max_len = match (st_max_len, se_max_len) {
        (Some(_), Some((dup_span, _))) => {
            return Err(Error::new(
                dup_span,
                "duplicate `max_len` argument across `#[strict_type]` and `#[strict_encoding]`",
            ));
        }
        (None, Some((_, tokens))) | (Some((_, tokens)), None) => Some(tokens),
        (None, None) => None,
    };
    Ok(ContainerAttr {
        span,
        strict_crate,
        type_name,
        lib: None,
        rename: None,
        dumb: None,
        max_len,
    })
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum BoundMode {
    None,
    Encode,
    Decode,
    Serialize,
    Deserialize,
    Dumb,
    TypeStruct,
    TypeUnion,
}

fn type_mentions_param(ty: &Type, type_params: &BTreeSet<Ident>) -> bool {
    match ty {
        Type::Path(tp) => {
            if let Some(qself) = &tp.qself {
                if type_mentions_param(&qself.ty, type_params) {
                    return true;
                }
            } else if tp.path.leading_colon.is_none()
                && tp
                    .path
                    .segments
                    .first()
                    .is_some_and(|seg| type_params.contains(&seg.ident))
            {
                return true;
            }
            tp.path.segments.iter().any(|seg| match &seg.arguments {
                PathArguments::AngleBracketed(args) => args.args.iter().any(|arg| match arg {
                    GenericArgument::Type(inner) => type_mentions_param(inner, type_params),
                    GenericArgument::AssocType(assoc) => {
                        type_mentions_param(&assoc.ty, type_params)
                    }
                    _ => false,
                }),
                _ => false,
            })
        }
        Type::Tuple(tup) => tup
            .elems
            .iter()
            .any(|elem| type_mentions_param(elem, type_params)),
        Type::Array(arr) => type_mentions_param(&arr.elem, type_params),
        Type::Slice(sl) => type_mentions_param(&sl.elem, type_params),
        Type::Reference(r) => type_mentions_param(&r.elem, type_params),
        Type::Paren(p) => type_mentions_param(&p.elem, type_params),
        Type::Group(g) => type_mentions_param(&g.elem, type_params),
        _ => false,
    }
}

fn collect_bounds(
    ty: &Type,
    type_params: &BTreeSet<Ident>,
    skip_default_containers: bool,
    out_params: &mut BTreeSet<Ident>,
    out_assoc: &mut Vec<Type>,
) {
    match ty {
        Type::Path(tp) => {
            if tp.qself.is_none() {
                if tp.path.leading_colon.is_none() && tp.path.segments.len() == 1 {
                    let seg = &tp.path.segments[0];
                    if seg.arguments.is_empty() && type_params.contains(&seg.ident) {
                        out_params.insert(seg.ident.clone());
                        return;
                    }
                }
                if tp.path.leading_colon.is_none() && tp.path.segments.len() > 1 {
                    let first = &tp.path.segments[0];
                    if first.arguments.is_empty() && type_params.contains(&first.ident) {
                        out_assoc.push(ty.clone());
                        return;
                    }
                }
                let Some(last) = tp.path.segments.last() else {
                    return;
                };
                if last.ident == "PhantomData" {
                    return;
                }
                if skip_default_containers
                    && (last.ident == "Option"
                        || last.ident == "Vec"
                        || last.ident == "VecDeque"
                        || last.ident == "BTreeSet"
                        || last.ident == "BTreeMap")
                {
                    return;
                }
                for seg in &tp.path.segments {
                    if let PathArguments::AngleBracketed(args) = &seg.arguments {
                        for arg in &args.args {
                            match arg {
                                GenericArgument::Type(arg_ty) => collect_bounds(
                                    arg_ty,
                                    type_params,
                                    skip_default_containers,
                                    out_params,
                                    out_assoc,
                                ),
                                GenericArgument::AssocType(assoc) => collect_bounds(
                                    &assoc.ty,
                                    type_params,
                                    skip_default_containers,
                                    out_params,
                                    out_assoc,
                                ),
                                _ => {}
                            }
                        }
                    }
                }
            } else if type_mentions_param(ty, type_params) {
                out_assoc.push(ty.clone());
            }
        }
        Type::Tuple(tup) => {
            for elem in &tup.elems {
                collect_bounds(
                    elem,
                    type_params,
                    skip_default_containers,
                    out_params,
                    out_assoc,
                );
            }
        }
        Type::Array(arr) => collect_bounds(
            &arr.elem,
            type_params,
            skip_default_containers,
            out_params,
            out_assoc,
        ),
        Type::Slice(sl) => collect_bounds(
            &sl.elem,
            type_params,
            skip_default_containers,
            out_params,
            out_assoc,
        ),
        Type::Reference(r) => {
            if skip_default_containers {
                if type_mentions_param(ty, type_params) {
                    out_assoc.push(ty.clone());
                }
            } else {
                collect_bounds(&r.elem, type_params, false, out_params, out_assoc);
            }
        }
        Type::Paren(p) => collect_bounds(
            &p.elem,
            type_params,
            skip_default_containers,
            out_params,
            out_assoc,
        ),
        Type::Group(g) => collect_bounds(
            &g.elem,
            type_params,
            skip_default_containers,
            out_params,
            out_assoc,
        ),
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_parsed_fields_bounds(
    fields: &ParsedFields,
    mode: BoundMode,
    has_container_dumb: bool,
    type_params: &BTreeSet<Ident>,
    type_only_params: &mut BTreeSet<Ident>,
    type_only_assoc: &mut Vec<Type>,
    primary_params: &mut BTreeSet<Ident>,
    primary_assoc: &mut Vec<Type>,
    default_params: &mut BTreeSet<Ident>,
    default_assoc: &mut Vec<Type>,
) {
    let mut visit_field = |ty: &Type, attr: &FieldAttr| match mode {
        BoundMode::None => {}
        BoundMode::Encode | BoundMode::Serialize | BoundMode::TypeUnion => {
            if !attr.skip {
                collect_bounds(ty, type_params, false, primary_params, primary_assoc);
            }
        }
        BoundMode::TypeStruct => {
            if !attr.skip {
                if has_container_dumb || attr.dumb.is_some() {
                    collect_bounds(ty, type_params, false, type_only_params, type_only_assoc);
                } else {
                    collect_bounds(ty, type_params, false, primary_params, primary_assoc);
                }
            } else if !has_container_dumb && attr.dumb.is_none() {
                collect_bounds(ty, type_params, true, default_params, default_assoc);
            }
        }
        BoundMode::Decode | BoundMode::Deserialize => {
            if !attr.skip {
                collect_bounds(ty, type_params, false, primary_params, primary_assoc);
            } else {
                collect_bounds(ty, type_params, true, default_params, default_assoc);
            }
        }
        BoundMode::Dumb => {
            if attr.dumb.is_none() {
                if !attr.skip {
                    collect_bounds(ty, type_params, false, primary_params, primary_assoc);
                } else {
                    collect_bounds(ty, type_params, true, default_params, default_assoc);
                }
            }
        }
    };
    match fields {
        ParsedFields::Unit => {}
        ParsedFields::Named(items) => {
            for f in items {
                visit_field(&f.ty, &f.attr);
            }
        }
        ParsedFields::Unnamed(items) => {
            for f in items {
                visit_field(&f.ty, &f.attr);
            }
        }
    }
}

pub struct StrictDerive {
    pub name: Ident,
    pub generics: Generics,
    pub inner: DataInner,
    pub conf: ContainerAttr,
}

impl StrictDerive {
    pub fn prepare_generics(&self, mode: BoundMode) -> Generics {
        let trait_crate = &self.conf.strict_crate;
        let mut generics = self.generics.clone();
        let type_params: BTreeSet<Ident> =
            generics.type_params().map(|tp| tp.ident.clone()).collect();
        if mode != BoundMode::None && !type_params.is_empty() {
            let has_container_dumb = self.conf.dumb.is_some();
            let mut type_only_params = BTreeSet::new();
            let mut type_only_assoc = Vec::new();
            let mut primary_params = BTreeSet::new();
            let mut primary_assoc = Vec::new();
            let mut default_params = BTreeSet::new();
            let mut default_assoc = Vec::new();
            match &self.inner {
                DataInner::Struct(fields) => collect_parsed_fields_bounds(
                    fields,
                    mode,
                    has_container_dumb,
                    &type_params,
                    &mut type_only_params,
                    &mut type_only_assoc,
                    &mut primary_params,
                    &mut primary_assoc,
                    &mut default_params,
                    &mut default_assoc,
                ),
                DataInner::Enum { variants, .. } => {
                    for var in variants {
                        if mode == BoundMode::Dumb && !var.attr.dumb {
                            continue;
                        }
                        collect_parsed_fields_bounds(
                            &var.fields,
                            mode,
                            has_container_dumb,
                            &type_params,
                            &mut type_only_params,
                            &mut type_only_assoc,
                            &mut primary_params,
                            &mut primary_assoc,
                            &mut default_params,
                            &mut default_assoc,
                        );
                        if mode == BoundMode::TypeUnion && !has_container_dumb && var.attr.dumb {
                            collect_parsed_fields_bounds(
                                &var.fields,
                                BoundMode::Dumb,
                                false,
                                &type_params,
                                &mut BTreeSet::new(),
                                &mut Vec::new(),
                                &mut BTreeSet::new(),
                                &mut Vec::new(),
                                &mut default_params,
                                &mut default_assoc,
                            );
                        }
                    }
                }
                DataInner::Union | DataInner::Uninhabited => {}
            }
            if !type_only_params.is_empty()
                || !type_only_assoc.is_empty()
                || !primary_params.is_empty()
                || !primary_assoc.is_empty()
                || !default_params.is_empty()
                || !default_assoc.is_empty()
            {
                let where_clause = generics.make_where_clause();
                let bound_tokens = match mode {
                    BoundMode::Encode | BoundMode::Serialize => quote!(#trait_crate::StrictEncode),
                    BoundMode::Decode => quote!(#trait_crate::StrictDecode),
                    BoundMode::Deserialize => {
                        quote!(#trait_crate::StrictEncode + #trait_crate::StrictDecode)
                    }
                    BoundMode::Dumb => quote!(#trait_crate::StrictDumb),
                    BoundMode::TypeStruct | BoundMode::TypeUnion => {
                        quote!(#trait_crate::StrictType + #trait_crate::StrictDumb)
                    }
                    BoundMode::None => unreachable!(),
                };
                for param in type_only_params {
                    if !primary_params.contains(&param) {
                        where_clause
                            .predicates
                            .push(parse_quote!(#param: #trait_crate::StrictType));
                    }
                }
                for assoc_ty in type_only_assoc {
                    where_clause
                        .predicates
                        .push(parse_quote!(#assoc_ty: #trait_crate::StrictType));
                }
                for param in primary_params {
                    where_clause
                        .predicates
                        .push(parse_quote!(#param: #bound_tokens));
                }
                for assoc_ty in primary_assoc {
                    where_clause
                        .predicates
                        .push(parse_quote!(#assoc_ty: #bound_tokens));
                }
                for param in default_params {
                    where_clause
                        .predicates
                        .push(parse_quote!(#param: ::core::default::Default));
                }
                for assoc_ty in default_assoc {
                    where_clause
                        .predicates
                        .push(parse_quote!(#assoc_ty: ::core::default::Default));
                }
            }
        }
        generics
    }

    pub fn strict_type_params(&self, mode: BoundMode) -> BTreeSet<Ident> {
        let generics = self.prepare_generics(mode);
        let mut bounded = BTreeSet::new();
        let is_strict_bound = |bounds: &syn::punctuated::Punctuated<syn::TypeParamBound, _>| {
            bounds.iter().any(|b| match b {
                syn::TypeParamBound::Trait(tb) => tb.path.segments.last().is_some_and(|seg| {
                    matches!(
                        seg.ident.to_string().as_str(),
                        "StrictType"
                            | "StrictProduct"
                            | "StrictTuple"
                            | "StrictStruct"
                            | "StrictSum"
                            | "StrictEnum"
                            | "StrictUnion"
                            | "TypeRef"
                            | "LibSubref"
                    )
                }),
                _ => false,
            })
        };
        for tp in generics.type_params() {
            if is_strict_bound(&tp.bounds) {
                bounded.insert(tp.ident.clone());
            }
        }
        if let Some(wc) = &generics.where_clause {
            for pred in &wc.predicates {
                if let syn::WherePredicate::Type(pt) = pred
                    && let Type::Path(tp_path) = &pt.bounded_ty
                    && tp_path.qself.is_none()
                    && tp_path.path.segments.len() == 1
                    && is_strict_bound(&pt.bounds)
                {
                    bounded.insert(tp_path.path.segments[0].ident.clone());
                }
            }
        }
        bounded
    }

    pub fn impl_trait(
        &self,
        trait_name: TokenStream2,
        mode: BoundMode,
        body: TokenStream2,
    ) -> TokenStream2 {
        let trait_crate = &self.conf.strict_crate;
        let ident_name = &self.name;
        let generics = self.prepare_generics(mode);
        let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
        quote! {
            #[automatically_derived]
            impl #impl_generics #trait_crate::#trait_name for #ident_name #ty_generics #where_clause {
                #body
            }
        }
    }

    pub fn reject_unsupported(&self, trait_name: &str) -> Result<()> {
        match self.inner {
            DataInner::Union => Err(Error::new(
                Span::call_site(),
                format!("deriving `{trait_name}` is not supported in unions"),
            )),
            DataInner::Uninhabited => Err(Error::new(
                Span::call_site(),
                format!("deriving `{trait_name}` is not supported for uninhabited enums"),
            )),
            _ => Ok(()),
        }
    }

    pub fn resolve_enum<'a>(
        &'a self,
        kind: EnumKind,
        attr: &EnumAttr,
        variants: &'a [ParsedVariant],
    ) -> Result<ResolvedEnum<'a>> {
        if variants.len() > 256 {
            return Err(Error::new(
                self.conf.span,
                "enum cannot have more than 256 variants",
            ));
        }
        let Some(tags) = attr.tags else {
            return Err(Error::new(
                self.conf.span,
                "`strict_type` requires the `tags` argument for enum types",
            ));
        };

        let len = variants.len();
        match kind {
            EnumKind::Primitive => {
                if tags != VariantTags::Repr {
                    return Err(Error::new(
                        self.conf.span,
                        "primitive enum types must always use `tags = repr`",
                    ));
                }
                for var in variants {
                    if let Some((span, _)) = var.attr.tag_u8 {
                        return Err(Error::new(
                            span,
                            "variant `tag` attribute is not allowed on primitive enums with `tags \
                             = repr`; specify enum discriminant `= ...` instead",
                        ));
                    }
                }
                let var_names = variants.iter().map(|v| &v.name);
                let const_check = if self.generics.params.is_empty() {
                    let ident_name = &self.name;
                    quote! {
                        const _: () = {
                            let raw: [u128; #len] = [ #( #ident_name::#var_names as u128 ),* ];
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
                    }
                } else {
                    quote! {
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
                    }
                };
                Ok(ResolvedEnum::Primitive {
                    variants,
                    const_check,
                })
            }
            EnumKind::Associated => {
                if tags == VariantTags::Repr {
                    return Err(Error::new(
                        self.conf.span,
                        "associated enum types cannot use `tags = repr`; use `tags = order` or \
                         `tags = custom`",
                    ));
                }

                let mut resolved = Vec::with_capacity(len);
                let mut seen: [Option<&Ident>; 256] = [None; 256];

                for (index, var) in variants.iter().enumerate() {
                    match &var.fields {
                        ParsedFields::Unit => {}
                        ParsedFields::Named(_) | ParsedFields::Unnamed(_) => {
                            var.fields
                                .validate_field_count(var.name.span(), "enum variant")?;
                        }
                    }

                    let (tag_span, tag_val) = match (tags, var.attr.tag_u8) {
                        (_, Some((span, val))) => (span, val),
                        (VariantTags::Order, None) => (var.name.span(), index as u8),
                        (VariantTags::Custom, None) => {
                            return Err(Error::new_spanned(
                                &var.name,
                                format!("tag is required for variant `{}`", var.name),
                            ));
                        }
                        (VariantTags::Repr, None) => unreachable!(),
                    };

                    if let Some(prev) = seen[tag_val as usize] {
                        return Err(Error::new(
                            tag_span,
                            format!(
                                "duplicate variant tag `{tag_val}` for variant `{}` (already used \
                                 by `{prev}`)",
                                var.name
                            ),
                        ));
                    }
                    seen[tag_val as usize] = Some(&var.name);
                    resolved.push((var, tag_val));
                }

                Ok(ResolvedEnum::Associated { variants: resolved })
            }
        }
    }

    pub fn from_encoding(input: DeriveInput) -> Result<Self> {
        let DeriveInput {
            attrs,
            ident,
            generics,
            data,
            ..
        } = input;

        match data {
            Data::Struct(data) => {
                let (st, se) = merge_enc_struct_attrs(&attrs)?;
                let conf = extract_enc_container_attr(st.as_ref(), se.as_ref(), &ident)?;
                let fields = parse_enc_fields(data.fields)?;
                Ok(Self {
                    name: ident,
                    generics,
                    inner: DataInner::Struct(fields),
                    conf,
                })
            }
            Data::Enum(data) if data.variants.is_empty() => {
                let (st, se) = merge_enc_enum_attrs(&attrs)?;
                let conf = extract_enc_container_attr(st.as_ref(), se.as_ref(), &ident)?;
                Ok(Self {
                    name: ident,
                    generics,
                    inner: DataInner::Uninhabited,
                    conf,
                })
            }
            Data::Enum(data) => {
                let kind = if data
                    .variants
                    .iter()
                    .all(|v| matches!(v.fields, Fields::Unit))
                {
                    EnumKind::Primitive
                } else {
                    EnumKind::Associated
                };
                let (st, se) = merge_enc_enum_attrs(&attrs)?;
                let conf = extract_enc_container_attr(st.as_ref(), se.as_ref(), &ident)?;
                let st_tags = st.as_ref().map(parse_tags_from_attr).transpose()?.flatten();
                let se_tags = se.as_ref().map(parse_tags_from_attr).transpose()?.flatten();
                let tags = match (st_tags, se_tags) {
                    (Some(_), Some(_)) => {
                        return Err(Error::new(
                            conf.span,
                            "duplicate `tags` argument across `#[strict_type]` and \
                             `#[strict_encoding]`",
                        ));
                    }
                    (None, Some(tags)) | (Some(tags), None) => Some(tags),
                    (None, None) => None,
                };
                let enum_attr = EnumAttr {
                    tags,
                    try_from_u8: false,
                    into_u8: false,
                };
                let variants = collect_all(data.variants.into_iter().map(|var| {
                    let attr = VariantAttr::read_encoding(&var.attrs)?;
                    let fields = parse_enc_fields(var.fields)?;
                    Ok(ParsedVariant {
                        name: var.ident,
                        attr,
                        fields,
                    })
                }))?;
                Ok(Self {
                    name: ident,
                    generics,
                    inner: DataInner::Enum {
                        kind,
                        attr: enum_attr,
                        variants,
                    },
                    conf,
                })
            }
            Data::Union(_) => {
                let (st, se) = merge_enc_struct_attrs(&attrs)?;
                let conf = extract_enc_container_attr(st.as_ref(), se.as_ref(), &ident)?;
                Ok(Self {
                    name: ident,
                    generics,
                    inner: DataInner::Union,
                    conf,
                })
            }
        }
    }
}

impl TryFrom<DeriveInput> for StrictDerive {
    type Error = Error;

    fn try_from(input: DeriveInput) -> Result<Self> {
        let DeriveInput {
            attrs,
            ident,
            generics,
            data,
            ..
        } = input;

        match data {
            Data::Struct(data) => {
                let (conf, _) = extract_container_attr(merge_struct_attrs(&attrs)?, &ident)?;
                let fields = parse_fields(data.fields)?;
                Ok(Self {
                    name: ident,
                    generics,
                    inner: DataInner::Struct(fields),
                    conf,
                })
            }
            Data::Enum(data) if data.variants.is_empty() => {
                let (conf, _) = extract_container_attr(merge_enum_attrs(true, &attrs)?, &ident)?;
                Ok(Self {
                    name: ident,
                    generics,
                    inner: DataInner::Uninhabited,
                    conf,
                })
            }
            Data::Enum(data) => {
                let kind = if data
                    .variants
                    .iter()
                    .all(|v| matches!(v.fields, Fields::Unit))
                {
                    EnumKind::Primitive
                } else {
                    EnumKind::Associated
                };
                let primitive = kind == EnumKind::Primitive;
                let (conf, params) =
                    extract_container_attr(merge_enum_attrs(primitive, &attrs)?, &ident)?;
                let tags = match params.value(ATTR_TAGS) {
                    None => None,
                    Some(val) => match val.as_ident() {
                        Some(id) if id == ATTR_TAGS_REPR => Some(VariantTags::Repr),
                        Some(id) if id == ATTR_TAGS_ORDER => Some(VariantTags::Order),
                        Some(id) if id == ATTR_TAGS_CUSTOM => Some(VariantTags::Custom),
                        _ => {
                            return Err(val.error(format!(
                                "invalid enum strict encoding value for `tags` attribute `{}`; \
                                 only `repr`, `order` or `custom` are allowed",
                                quote!(#val)
                            )));
                        }
                    },
                };
                let enum_attr = EnumAttr {
                    tags,
                    try_from_u8: primitive && params.has(ATTR_TRY_FROM_U8),
                    into_u8: primitive && params.has(ATTR_INTO_U8),
                };
                let variants = collect_all(data.variants.into_iter().map(|var| {
                    let attr = VariantAttr::read(&var.attrs)?;
                    let fields = parse_fields(var.fields)?;
                    Ok(ParsedVariant {
                        name: var.ident,
                        attr,
                        fields,
                    })
                }))?;
                Ok(Self {
                    name: ident,
                    generics,
                    inner: DataInner::Enum {
                        kind,
                        attr: enum_attr,
                        variants,
                    },
                    conf,
                })
            }
            Data::Union(_) => {
                let (conf, _) = extract_container_attr(merge_struct_attrs(&attrs)?, &ident)?;
                Ok(Self {
                    name: ident,
                    generics,
                    inner: DataInner::Union,
                    conf,
                })
            }
        }
    }
}

#[cfg(test)]
mod test {
    use syn::punctuated::Punctuated;
    use syn::{PathSegment, Token, TypeGroup, TypePath};

    use super::*;

    #[test]
    fn rule_pair_runtime_init_and_merge_combinations() {
        let pair = RulePair::new();

        let plain: DeriveInput = parse_quote! {
            struct Plain(u8);
        };
        let (st, se) = pair
            .merge(&plain.attrs, enc_struct_container_rules)
            .unwrap();
        assert!(st.is_none());
        assert!(se.is_none());

        let only_st: DeriveInput = parse_quote! {
            #[strict_type(lib = "L")]
            struct OnlySt(u8);
        };
        let (st, se) = pair
            .merge(&only_st.attrs, enc_struct_container_rules)
            .unwrap();
        assert!(st.is_some());
        assert!(se.is_none());

        let only_se: DeriveInput = parse_quote! {
            #[strict_encoding(max_len = 8)]
            struct OnlySe(u8);
        };
        let (st, se) = pair
            .merge(&only_se.attrs, enc_struct_container_rules)
            .unwrap();
        assert!(st.is_none());
        assert!(se.is_some());

        let both: DeriveInput = parse_quote! {
            #[strict_type(lib = "L")]
            #[strict_encoding(max_len = 8)]
            struct Both(u8);
        };
        let (st, se) = pair.merge(&both.attrs, enc_struct_container_rules).unwrap();
        assert!(st.is_some());
        assert!(se.is_some());
    }

    #[test]
    fn validate_field_count_unit_empty_max_and_overflow() {
        let err = ParsedFields::Unit
            .validate_field_count(Span::call_site(), "unit")
            .unwrap_err();
        assert!(
            err.to_string()
                .contains("unit must contain at least one non-skipped field")
        );

        let make_unnamed = |n: usize| {
            ParsedFields::Unnamed(
                (0..n)
                    .map(|_| UnnamedFieldInfo {
                        ty: parse_quote!(u8),
                        attr: FieldAttr::default(),
                    })
                    .collect(),
            )
        };
        assert_eq!(
            make_unnamed(255)
                .validate_field_count(Span::call_site(), "tuple struct")
                .unwrap(),
            255
        );
        let overflow = make_unnamed(256)
            .validate_field_count(Span::call_site(), "tuple struct")
            .unwrap_err();
        assert!(
            overflow
                .to_string()
                .contains("tuple struct cannot contain more than 255 non-skipped fields")
        );
    }

    #[test]
    fn field_and_variant_attr_errors_and_naming() {
        let bad_named_st: DeriveInput = parse_quote! {
            #[strict_type(lib = "L")]
            struct BadNamed {
                #[strict_type(unknown_arg)]
                a: u8,
            }
        };
        assert!(StrictDerive::try_from(bad_named_st).is_err());

        let bad_named_se: DeriveInput = parse_quote! {
            struct BadNamedEnc {
                #[strict_encoding(unknown_arg)]
                a: u8,
            }
        };
        assert!(StrictDerive::from_encoding(bad_named_se).is_err());

        let bad_unnamed_st: DeriveInput = parse_quote! {
            #[strict_type(lib = "L")]
            struct BadUnnamed(#[strict_type(rename = "nope")] u8);
        };
        assert!(StrictDerive::try_from(bad_unnamed_st).is_err());

        let bad_unnamed_se: DeriveInput = parse_quote! {
            struct BadUnnamedEnc(#[strict_encoding(rename = "nope")] u8);
        };
        assert!(StrictDerive::from_encoding(bad_unnamed_se).is_err());

        let bad_var_st: DeriveInput = parse_quote! {
            #[strict_type(lib = "L", tags = order)]
            enum BadVar {
                #[strict_type(skip)]
                A(u8),
            }
        };
        assert!(StrictDerive::try_from(bad_var_st).is_err());

        let bad_var_se: DeriveInput = parse_quote! {
            #[strict_encoding(tags = order)]
            enum BadVarEnc {
                #[strict_encoding(skip)]
                A(u8),
            }
        };
        assert!(StrictDerive::from_encoding(bad_var_se).is_err());

        let vattr = VariantAttr::default();
        let digit_ident = Ident::new("_1Foo", Span::call_site());
        assert_eq!(vattr.variant_name(&digit_ident).value(), "_1foo");

        let renamed_vattr = VariantAttr {
            rename: Some(LitStr::new("explicitVar", Span::call_site())),
            ..VariantAttr::default()
        };
        assert_eq!(
            renamed_vattr.variant_name(&digit_ident).value(),
            "explicitVar"
        );
    }

    #[test]
    fn tags_and_tag_validation_in_try_from_and_from_encoding() {
        let bad_tags_try: DeriveInput = parse_quote! {
            #[strict_type(lib = "L", tags = invalid)]
            enum BadTry {
                A,
            }
        };
        assert!(
            StrictDerive::try_from(bad_tags_try)
                .err()
                .unwrap()
                .to_string()
                .contains("only `repr`, `order` or `custom` are allowed")
        );

        let bad_tags_enc: DeriveInput = parse_quote! {
            #[strict_encoding(tags = invalid)]
            enum BadEnc {
                A,
            }
        };
        assert!(
            StrictDerive::from_encoding(bad_tags_enc)
                .err()
                .unwrap()
                .to_string()
                .contains("only `repr`, `order` or `custom` are allowed")
        );

        let dup_tags_enc: DeriveInput = parse_quote! {
            #[strict_type(tags = order)]
            #[strict_encoding(tags = custom)]
            enum DupTags {
                A(u8),
            }
        };
        assert!(
            StrictDerive::from_encoding(dup_tags_enc)
                .err()
                .unwrap()
                .to_string()
                .contains("duplicate `tags` argument")
        );

        let overflow_tag_enc: DeriveInput = parse_quote! {
            #[strict_type(tags = custom)]
            enum OverflowTag {
                #[strict_type(tag = 256)]
                A(u8),
            }
        };
        assert!(
            StrictDerive::from_encoding(overflow_tag_enc)
                .err()
                .unwrap()
                .to_string()
                .contains("must fit in `u8`")
        );

        let dup_var_tag_enc: DeriveInput = parse_quote! {
            #[strict_type(tags = custom)]
            enum DupVarTag {
                #[strict_type(tag = 1)]
                #[strict_encoding(tag = 2)]
                A(u8),
            }
        };
        assert!(
            StrictDerive::from_encoding(dup_var_tag_enc)
                .err()
                .unwrap()
                .to_string()
                .contains("duplicate `tag` argument")
        );

        let valid_repr_order: DeriveInput = parse_quote! {
            #[strict_encoding(tags = repr, rename = "RenamedPrim")]
            enum EncPrim {
                A = 0,
            }
        };
        let parsed = StrictDerive::from_encoding(valid_repr_order).unwrap();
        assert_eq!(parsed.conf.type_name, "RenamedPrim");

        let valid_order_enc: DeriveInput = parse_quote! {
            #[strict_encoding(tags = order)]
            enum EncOrder {
                A(u8),
            }
        };
        assert!(StrictDerive::from_encoding(valid_order_enc).is_ok());
    }

    #[test]
    fn max_len_all_forms_and_diagnostics() {
        let ok_usize: DeriveInput = parse_quote! {
            #[strict_type(max_len = 32usize)]
            struct OkUsize(u8);
        };
        let e = StrictDerive::from_encoding(ok_usize).unwrap();
        assert_eq!(e.conf.max_len.unwrap().to_string(), "32usize");

        let bad_suffix: DeriveInput = parse_quote! {
            #[strict_type(max_len = 32u32)]
            struct BadSuffix(u8);
        };
        assert!(
            StrictDerive::from_encoding(bad_suffix)
                .err()
                .unwrap()
                .to_string()
                .contains("must have type `usize`")
        );

        let overflow_u128: DeriveInput = parse_quote! {
            #[strict_type(max_len = 0x1_0000_0000_0000_0000_0000_0000_0000_0000)]
            struct OverflowU128(u8);
        };
        assert!(
            StrictDerive::from_encoding(overflow_u128)
                .err()
                .unwrap()
                .to_string()
                .contains("not a valid non-negative integer")
        );

        let bad_lit_str: DeriveInput = parse_quote! {
            #[strict_type(max_len = "sixteen")]
            struct BadLitStr(u8);
        };
        assert!(
            StrictDerive::from_encoding(bad_lit_str)
                .err()
                .unwrap()
                .to_string()
                .contains("invalid `max_len` literal")
        );

        let single_ident: DeriveInput = parse_quote! {
            #[strict_type(max_len = MAX_FRAME_LEN)]
            struct SingleIdent(u8);
        };
        let e = StrictDerive::from_encoding(single_ident).unwrap();
        assert_eq!(e.conf.max_len.unwrap().to_string(), "MAX_FRAME_LEN");

        let bad_type: DeriveInput = parse_quote! {
            #[strict_type(max_len = [u8; 4])]
            struct BadType(u8);
        };
        assert!(
            StrictDerive::from_encoding(bad_type)
                .err()
                .unwrap()
                .to_string()
                .contains("invalid `max_len` argument")
        );

        let neg_expr: DeriveInput = parse_quote! {
            #[strict_type(max_len = -MAX_FRAME_LEN)]
            struct NegExpr(u8);
        };
        assert!(
            StrictDerive::from_encoding(neg_expr)
                .err()
                .unwrap()
                .to_string()
                .contains("`max_len` cannot be negative")
        );

        let block_expr: DeriveInput = parse_quote! {
            #[strict_type(max_len = { 16 + 32 })]
            struct BlockExpr(u8);
        };
        let e = StrictDerive::from_encoding(block_expr).unwrap();
        assert_eq!(e.conf.max_len.unwrap().to_string(), "{ 16 + 32 }");

        let bin_expr: DeriveInput = parse_quote! {
            #[strict_encoding(max_len = 16 + 32)]
            struct BinExpr(u8);
        };
        let e = StrictDerive::from_encoding(bin_expr).unwrap();
        assert_eq!(e.conf.max_len.unwrap().to_string(), "{ 16 + 32 }");
    }

    #[test]
    fn type_mentions_param_and_collect_bounds_all_shapes() {
        let mut params = BTreeSet::new();
        params.insert(Ident::new("T", Span::call_site()));
        params.insert(Ident::new("U", Span::call_site()));

        // Qualified self mentioning T vs path args mentioning T vs assoc type vs parenthesized
        let qself_t: Type = parse_quote!(<T as SomeTrait>::Assoc);
        assert!(type_mentions_param(&qself_t, &params));

        let qself_arg_t: Type = parse_quote!(<u8 as SomeTrait<T>>::Assoc);
        assert!(type_mentions_param(&qself_arg_t, &params));

        let qself_assoc_t: Type = parse_quote!(<u8 as SomeTrait<'static, Item = T>>::Out);
        assert!(type_mentions_param(&qself_assoc_t, &params));

        let qself_none: Type = parse_quote!(<u8 as SomeTrait<u16>>::Out);
        assert!(!type_mentions_param(&qself_none, &params));

        let fn_tb: syn::TraitBound = parse_quote!(Fn(u16));
        let fn_path_ty = Type::Path(TypePath {
            attrs: Vec::new(),
            qself: None,
            path: fn_tb.path,
        });
        assert!(!type_mentions_param(&fn_path_ty, &params));

        let bare_t: Type = parse_quote!(T);
        assert!(type_mentions_param(&bare_t, &params));

        let leading_colon: Type = parse_quote!(::core::option::Option<u8>);
        assert!(!type_mentions_param(&leading_colon, &params));

        // Tuple, Array, Slice, Reference, Paren, Group, BareFn/Ptr
        let tup_ty: Type = parse_quote!((u8, T));
        assert!(type_mentions_param(&tup_ty, &params));
        let arr_ty: Type = parse_quote!([T; 4]);
        assert!(type_mentions_param(&arr_ty, &params));
        let sl_ty: Type = parse_quote!([T]);
        assert!(type_mentions_param(&sl_ty, &params));
        let ref_ty: Type = parse_quote!(&'a T);
        assert!(type_mentions_param(&ref_ty, &params));
        let paren_ty: Type = parse_quote!((T));
        assert!(type_mentions_param(&paren_ty, &params));
        let group_ty = Type::Group(TypeGroup {
            attrs: Vec::new(),
            group_token: Default::default(),
            elem: Box::new(parse_quote!(T)),
        });
        assert!(type_mentions_param(&group_ty, &params));
        let ptr_ty: Type = parse_quote!(*const T);
        assert!(!type_mentions_param(&ptr_ty, &params));

        // Empty TypePath segment list
        let empty_path_ty = Type::Path(TypePath {
            attrs: Vec::new(),
            qself: None,
            path: Path {
                leading_colon: None,
                segments: Punctuated::<PathSegment, Token![::]>::new(),
            },
        });
        let mut out_params = BTreeSet::new();
        let mut out_assoc = Vec::new();
        collect_bounds(
            &empty_path_ty,
            &params,
            false,
            &mut out_params,
            &mut out_assoc,
        );
        assert!(out_params.is_empty() && out_assoc.is_empty());

        // Group, Paren, Tuple, Array, Slice, Reference (both skip_default_containers modes), Ptr,
        // T::Assoc, <T as Trait>::Assoc, <u8 as Trait>::Assoc, Wrapper<'a, 4, Item = U>
        for ty in [
            &tup_ty,
            &arr_ty,
            &sl_ty,
            &ref_ty,
            &paren_ty,
            &group_ty,
            &ptr_ty,
            &qself_t,
            &qself_none,
            &fn_path_ty,
        ] {
            collect_bounds(ty, &params, false, &mut out_params, &mut out_assoc);
        }
        let assoc_short: Type = parse_quote!(T::Assoc);
        let angle_assoc: Type = parse_quote!(Holder<'static, 4, Item = U>);
        collect_bounds(
            &assoc_short,
            &params,
            false,
            &mut out_params,
            &mut out_assoc,
        );
        collect_bounds(
            &angle_assoc,
            &params,
            false,
            &mut out_params,
            &mut out_assoc,
        );
        assert!(out_params.contains(&Ident::new("T", Span::call_site())));
        assert!(out_params.contains(&Ident::new("U", Span::call_site())));
        assert_eq!(out_assoc.len(), 2);

        // Reference with skip_default_containers = true (mentions param vs doesn't)
        let mut ref_params = BTreeSet::new();
        let mut ref_assoc = Vec::new();
        let plain_ref: Type = parse_quote!(&'a u8);
        collect_bounds(&ref_ty, &params, true, &mut ref_params, &mut ref_assoc);
        collect_bounds(&plain_ref, &params, true, &mut ref_params, &mut ref_assoc);
        assert!(ref_params.is_empty());
        assert_eq!(ref_assoc.len(), 1);

        // Default containers skipped when skip_default_containers = true
        let mut def_params = BTreeSet::new();
        let mut def_assoc = Vec::new();
        for container_ty in [
            parse_quote!(Option<T>),
            parse_quote!(Vec<T>),
            parse_quote!(VecDeque<T>),
            parse_quote!(BTreeSet<T>),
            parse_quote!(BTreeMap<T, U>),
            parse_quote!(PhantomData<T>),
        ] {
            collect_bounds(
                &container_ty,
                &params,
                true,
                &mut def_params,
                &mut def_assoc,
            );
        }
        assert!(def_params.is_empty() && def_assoc.is_empty());

        // collect_parsed_fields_bounds with BoundMode::None
        let parsed_named = ParsedFields::Named(vec![NamedFieldInfo {
            name: Ident::new("x", Span::call_site()),
            ty: parse_quote!(T),
            attr: FieldAttr::default(),
        }]);
        collect_parsed_fields_bounds(
            &parsed_named,
            BoundMode::None,
            false,
            &params,
            &mut BTreeSet::new(),
            &mut Vec::new(),
            &mut def_params,
            &mut def_assoc,
            &mut BTreeSet::new(),
            &mut Vec::new(),
        );
        assert!(def_params.is_empty());
    }

    #[test]
    fn prepare_generics_and_strict_type_params_edge_cases() {
        // Struct where T is in both primary_params and type_only_params, U only in
        // type_only_params, V::Assoc in type_only_assoc, W::Assoc in primary_assoc,
        // X::Assoc in default_assoc, and Z in field with `dumb = ...`
        let complex: DeriveInput = parse_quote! {
            #[strict_type(lib = "L")]
            struct Complex<T, U, V: Trait1, W: Trait2, X: Trait3, Z> {
                primary_t: T,
                #[strict_type(dumb = make_t())]
                dumb_t: T,
                #[strict_type(dumb = make_u())]
                dumb_u: U,
                #[strict_type(dumb = make_v())]
                dumb_v_assoc: V::Assoc,
                primary_w_assoc: W::Assoc,
                #[strict_type(skip)]
                skipped_x_assoc: X::Assoc,
                #[strict_type(dumb = make_z())]
                only_dumb_z: Z,
            }
        };
        let engine = StrictDerive::try_from(complex).unwrap();
        let ts_type = engine.derive_type().unwrap().to_string();
        assert!(ts_type.contains("U : strict_types :: StrictType"));
        assert!(ts_type.contains("V :: Assoc : strict_types :: StrictType"));
        assert!(ts_type.contains("T : strict_types :: StrictType + strict_types :: StrictDumb"));
        assert!(
            ts_type
                .contains("W :: Assoc : strict_types :: StrictType + strict_types :: StrictDumb")
        );
        assert!(ts_type.contains("X :: Assoc : :: core :: default :: Default"));

        let ts_dumb = engine.derive_dumb().unwrap().to_string();
        assert!(ts_dumb.contains("T : strict_types :: StrictDumb"));
        assert!(!ts_dumb.contains("Z :"));

        // Container-level `dumb` with skipped field in TypeStruct mode
        let container_dumb_skip: DeriveInput = parse_quote! {
            #[strict_type(lib = "L", dumb = Self(make_a(), make_b()))]
            struct ContDumb<A, B>(A, #[strict_type(skip)] B);
        };
        let engine = StrictDerive::try_from(container_dumb_skip).unwrap();
        let ts = engine.derive_type().unwrap().to_string();
        assert!(ts.contains("A : strict_types :: StrictType"));
        assert!(!ts.contains("B :"));

        // strict_type_params with lifetime bound (`T: 'static`), inline trait bounds, and where
        // clause bounds
        let bounds_check: DeriveInput = parse_quote! {
            #[strict_type(lib = "L")]
            struct Bounds<'a, A: 'static + Clone, B: StrictProduct, C>
            where C: TypeRef + 'a
            {
                p1: core::marker::PhantomData<(&'a A, B, C)>,
            }
        };
        let engine = StrictDerive::try_from(bounds_check).unwrap();
        let bounded = engine.strict_type_params(BoundMode::TypeStruct);
        assert!(!bounded.contains(&Ident::new("A", Span::call_site())));
        assert!(bounded.contains(&Ident::new("B", Span::call_site())));
        assert!(bounded.contains(&Ident::new("C", Span::call_site())));
    }

    #[test]
    fn union_and_uninhabited_enum_rejected_across_parsers() {
        let union_st: DeriveInput = parse_quote! {
            #[strict_type(lib = "L")]
            union RawU<T: Copy> {
                a: T,
                b: u8,
            }
        };
        let eng_u_st = StrictDerive::try_from(union_st).unwrap();
        let _ = eng_u_st.prepare_generics(BoundMode::Encode);
        assert!(
            eng_u_st
                .reject_unsupported("StrictType")
                .unwrap_err()
                .to_string()
                .contains("not supported in unions")
        );

        let union_se: DeriveInput = parse_quote! {
            union RawUEnc {
                a: u8,
                b: u16,
            }
        };
        let eng_u_se = StrictDerive::from_encoding(union_se).unwrap();
        assert!(
            eng_u_se
                .reject_unsupported("StrictEncode")
                .unwrap_err()
                .to_string()
                .contains("not supported in unions")
        );

        let empty_st: DeriveInput = parse_quote! {
            #[strict_type(lib = "L")]
            enum EmptySt<T> {}
        };
        let eng_e_st = StrictDerive::try_from(empty_st).unwrap();
        let _ = eng_e_st.prepare_generics(BoundMode::Encode);
        assert!(
            eng_e_st
                .reject_unsupported("StrictType")
                .unwrap_err()
                .to_string()
                .contains("uninhabited enums")
        );

        let empty_se: DeriveInput = parse_quote! {
            enum EmptySe {}
        };
        let eng_e_se = StrictDerive::from_encoding(empty_se).unwrap();
        assert!(
            eng_e_se
                .reject_unsupported("StrictDecode")
                .unwrap_err()
                .to_string()
                .contains("uninhabited enums")
        );
    }

    #[test]
    fn resolve_enum_diagnostics_and_const_generic_primitive() {
        // > 256 variants
        let many_vars = (0..257).map(|i| Ident::new(&format!("V{i}"), Span::call_site()));
        let too_many: DeriveInput = parse_quote! {
            #[strict_type(tags = order)]
            enum TooMany {
                #( #many_vars(u8), )*
            }
        };
        let eng = StrictDerive::from_encoding(too_many).unwrap();
        assert!(
            eng.derive_encode()
                .unwrap_err()
                .to_string()
                .contains("more than 256 variants")
        );

        // Primitive enum with tags != repr
        let prim_order: DeriveInput = parse_quote! {
            #[strict_type(tags = order)]
            enum PrimOrder {
                A,
                B,
            }
        };
        assert!(
            StrictDerive::from_encoding(prim_order)
                .unwrap()
                .derive_encode()
                .unwrap_err()
                .to_string()
                .contains("must always use `tags = repr`")
        );

        // Primitive enum with `tag = ...` on variant
        let prim_var_tag: DeriveInput = parse_quote! {
            #[strict_type(tags = repr)]
            enum PrimVarTag {
                #[strict_type(tag = 1)]
                A = 1,
            }
        };
        assert!(
            StrictDerive::from_encoding(prim_var_tag)
                .unwrap()
                .derive_encode()
                .unwrap_err()
                .to_string()
                .contains("not allowed on primitive enums")
        );

        // Primitive enum with const generic parameter (inline const check)
        let prim_const_gen: DeriveInput = parse_quote! {
            #[strict_type(tags = repr)]
            #[repr(u8)]
            enum PrimConst<const N: usize> {
                A = 0,
                B = 1,
            }
        };
        let enc_ts = StrictDerive::from_encoding(prim_const_gen)
            .unwrap()
            .derive_encode()
            .unwrap()
            .to_string();
        assert!(enc_ts.contains("Self :: A as u128"));

        // Associated enum with tags = repr
        let assoc_repr: DeriveInput = parse_quote! {
            #[strict_type(tags = repr)]
            enum AssocRepr {
                A(u8),
            }
        };
        assert!(
            StrictDerive::from_encoding(assoc_repr)
                .unwrap()
                .derive_encode()
                .unwrap_err()
                .to_string()
                .contains("associated enum types cannot use `tags = repr`")
        );

        // Associated enum with tags = custom missing variant tag
        let assoc_missing_tag: DeriveInput = parse_quote! {
            #[strict_type(tags = custom)]
            enum AssocMissingTag {
                #[strict_type(tag = 1)]
                A(u8),
                B(u8),
            }
        };
        assert!(
            StrictDerive::from_encoding(assoc_missing_tag)
                .unwrap()
                .derive_encode()
                .unwrap_err()
                .to_string()
                .contains("tag is required for variant `B`")
        );

        // Associated enum with duplicate tag
        let assoc_dup_tag: DeriveInput = parse_quote! {
            #[strict_type(tags = order)]
            enum AssocDupTag {
                #[strict_type(tag = 1)]
                First(u8),
                Second(u8),
            }
        };
        assert!(
            StrictDerive::from_encoding(assoc_dup_tag)
                .unwrap()
                .derive_encode()
                .unwrap_err()
                .to_string()
                .contains("duplicate variant tag `1`")
        );
    }
}
