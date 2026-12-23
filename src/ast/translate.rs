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

//! Generic AST reference-translation trait ([`Translate`]) converting [`Ty`] trees between
//! [`TypeRef`] representations.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use amplify::confined::Confined;

use crate::ast::{Field, NamedFields, UnionVariants, UnnamedFields};
use crate::{Ty, TypeRef};

/// Context-driven fallible conversion of an AST or type reference into target representation `To`.
pub trait Translate<To: Sized> {
    /// Immutable lookup context supplied during translation.
    type Context;
    /// Mutable builder state updated during translation.
    type Builder;
    /// Error type returned if translation fails.
    type Error;

    /// Translates `self` into `To` using `builder` and `ctx`.
    fn translate(self, builder: &mut Self::Builder, ctx: &Self::Context)
    -> Result<To, Self::Error>;
}

impl<Ref: TypeRef, ToRef: TypeRef> Translate<Ty<ToRef>> for Ty<Ref>
where Ref: Translate<ToRef>
{
    type Builder = <Ref as Translate<ToRef>>::Builder;
    type Context = <Ref as Translate<ToRef>>::Context;
    type Error = <Ref as Translate<ToRef>>::Error;

    fn translate(
        self,
        builder: &mut Self::Builder,
        ctx: &Self::Context,
    ) -> Result<Ty<ToRef>, Self::Error> {
        Ok(match self {
            Ty::Primitive(prim) => Ty::Primitive(prim),
            Ty::Enum(vars) => Ty::Enum(vars),
            Ty::Union(fields) => Ty::Union(fields.translate(builder, ctx)?),
            Ty::Struct(fields) => Ty::Struct(fields.translate(builder, ctx)?),
            Ty::Tuple(fields) => Ty::Tuple(fields.translate(builder, ctx)?),
            Ty::Array(ty, len) => Ty::Array(ty.translate(builder, ctx)?, len),
            Ty::UnicodeChar => Ty::UnicodeChar,
            Ty::List(ty, sizing) => Ty::List(ty.translate(builder, ctx)?, sizing),
            Ty::Set(ty, sizing) => Ty::Set(ty.translate(builder, ctx)?, sizing),
            Ty::Map(key, ty, sizing) => Ty::Map(
                key.translate(builder, ctx)?,
                ty.translate(builder, ctx)?,
                sizing,
            ),
        })
    }
}

impl<Ref: TypeRef, ToRef: TypeRef> Translate<UnionVariants<ToRef>> for UnionVariants<Ref>
where Ref: Translate<ToRef>
{
    type Builder = <Ref as Translate<ToRef>>::Builder;
    type Context = <Ref as Translate<ToRef>>::Context;
    type Error = <Ref as Translate<ToRef>>::Error;

    fn translate(
        self,
        builder: &mut Self::Builder,
        ctx: &Self::Context,
    ) -> Result<UnionVariants<ToRef>, Self::Error> {
        let mut variants = BTreeMap::new();
        for (variant, ty) in self {
            variants.insert(variant, ty.translate(builder, ctx)?);
        }
        Ok(Confined::from_checked(variants).into())
    }
}

impl<Ref: TypeRef, ToRef: TypeRef> Translate<NamedFields<ToRef>> for NamedFields<Ref>
where Ref: Translate<ToRef>
{
    type Builder = <Ref as Translate<ToRef>>::Builder;
    type Context = <Ref as Translate<ToRef>>::Context;
    type Error = <Ref as Translate<ToRef>>::Error;

    fn translate(
        self,
        builder: &mut Self::Builder,
        ctx: &Self::Context,
    ) -> Result<NamedFields<ToRef>, Self::Error> {
        let mut fields = Vec::with_capacity(self.len());
        for field in self {
            fields.push(Field {
                name: field.name,
                ty: field.ty.translate(builder, ctx)?,
            });
        }
        Ok(NamedFields::try_from(fields).expect("re-packing existing fields structure"))
    }
}

impl<Ref: TypeRef, ToRef: TypeRef> Translate<UnnamedFields<ToRef>> for UnnamedFields<Ref>
where Ref: Translate<ToRef>
{
    type Builder = <Ref as Translate<ToRef>>::Builder;
    type Context = <Ref as Translate<ToRef>>::Context;
    type Error = <Ref as Translate<ToRef>>::Error;

    fn translate(
        self,
        builder: &mut Self::Builder,
        ctx: &Self::Context,
    ) -> Result<UnnamedFields<ToRef>, Self::Error> {
        let mut fields = Vec::with_capacity(self.len());
        for ty in self {
            fields.push(ty.translate(builder, ctx)?);
        }
        Ok(UnnamedFields::try_from(fields).expect("re-packing existing fields structure"))
    }
}

#[cfg(test)]
mod test {
    use core::convert::Infallible;

    use super::*;
    use crate::{Sizing, StrictDecode, StrictEncode, StrictType};

    #[derive(
        Copy,
        Clone,
        Eq,
        PartialEq,
        Debug,
        Default,
        StrictType,
        StrictEncode,
        StrictDecode
    )]
    #[strict_type(lib = "TestTranslate", crate)]
    struct DummyRef(u8);
    impl TypeRef for DummyRef {}

    struct IdentityCtx;

    impl Translate<DummyRef> for DummyRef {
        type Context = IdentityCtx;
        type Builder = usize;
        type Error = Infallible;

        fn translate(
            self,
            builder: &mut usize,
            _ctx: &IdentityCtx,
        ) -> Result<DummyRef, Infallible> {
            *builder += 1;
            Ok(self)
        }
    }

    #[test]
    fn translate_all_ty_variants_including_unicode() {
        let mut count = 0usize;
        let ctx = IdentityCtx;

        assert_eq!(
            Ty::<DummyRef>::UNICODE.translate(&mut count, &ctx).unwrap(),
            Ty::UnicodeChar
        );
        assert_eq!(
            Ty::<DummyRef>::U8.translate(&mut count, &ctx).unwrap(),
            Ty::U8
        );
        let map = Ty::<DummyRef>::Map(DummyRef(1), DummyRef(2), Sizing::U8);
        assert_eq!(map.clone().translate(&mut count, &ctx).unwrap(), map);
        assert_eq!(count, 2);
    }
}
