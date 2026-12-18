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

use alloc::collections::BTreeMap;

use amplify::confined::{Confined, TinyOrdMap};

use crate::ast::{TypeRef, UnionVariants};
use crate::{
    DecodeError, IoError, ReadRaw, STRICT_TYPES_LIB, StrictDecode, StrictDumb, StrictEncode,
    StrictProduct, StrictTuple, StrictType, TypedWrite, Variant, VariantName, WriteRaw,
};

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
pub struct VariantInfo<Ref: TypeRef> {
    pub name: VariantName,
    pub ty: Ref,
}

impl<Ref: TypeRef> UnionVariants<Ref> {
    fn to_encoded_map(&self) -> TinyOrdMap<u8, VariantInfo<Ref>> {
        let map = self
            .iter()
            .map(|(variant, ty)| {
                (variant.tag, VariantInfo {
                    name: variant.name.clone(),
                    ty: ty.clone(),
                })
            })
            .collect::<BTreeMap<_, _>>();
        Confined::try_from(map).expect("UnionVariants <= 255 invariant")
    }
}

impl<Ref: TypeRef> StrictType for UnionVariants<Ref> {
    const STRICT_LIB_NAME: &'static str = STRICT_TYPES_LIB;

    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        let fields = self.to_encoded_map();
        writer.write_newtype::<Self>(&fields)
    }
}

impl<Ref: TypeRef> StrictProduct for UnionVariants<Ref> {}

impl<Ref: TypeRef> StrictTuple for UnionVariants<Ref> {
    const FIELD_COUNT: u8 = 1;
}

impl<Ref: TypeRef> StrictEncode for UnionVariants<Ref> {
    fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> {
        self.to_encoded_map().strict_encode(writer)
    }
}

impl<Ref: TypeRef> StrictDecode for UnionVariants<Ref> {
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        let map = TinyOrdMap::<u8, VariantInfo<Ref>>::strict_decode(reader)?;
        let mut set = BTreeMap::new();
        for (tag, info) in map {
            if set
                .insert(Variant::named(tag, info.name), info.ty)
                .is_some()
            {
                return Err(DecodeError::RepeatedMapValue);
            }
        }
        let inner = Confined::try_from(set)?;
        Ok(UnionVariants::from(inner))
    }
}
