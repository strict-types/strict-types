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

//! Strict binary encoding, decoding, and `serde` deserialization with uniqueness validation for AST
//! field and variant collections.

use alloc::collections::{BTreeMap, BTreeSet};

use amplify::confined::{Confined, NonEmptyOrdSet, NonEmptyVec, TinyOrdMap};

use crate::ast::{EnumVariants, Field, NamedFields, TypeRef, UnionVariants};
use crate::{
    DecodeError, IoError, ReadRaw, STRICT_TYPES_LIB, StrictDecode, StrictDumb, StrictEncode,
    StrictProduct, StrictTuple, StrictType, TypedWrite, Variant, VariantName, WriteRaw,
};

/// Encoded representation of a union variant's name and payload type keyed by its `u8` tag.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
pub struct VariantInfo<Ref: TypeRef> {
    /// Strict name of the union variant.
    pub name: VariantName,
    /// Payload type reference of the union variant.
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
        let mut names = BTreeSet::new();
        let mut set = BTreeMap::new();
        for (tag, info) in map {
            if !names.insert(info.name.clone()) {
                return Err(DecodeError::DataIntegrityError(
                    "duplicate variant name in union",
                ));
            }
            set.insert(Variant::named(tag, info.name), info.ty);
        }
        let inner = Confined::try_from(set)?;
        Ok(UnionVariants::from(inner))
    }
}

impl<Ref: TypeRef> StrictDecode for NamedFields<Ref> {
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        let inner = NonEmptyVec::<Field<Ref>, { u8::MAX as usize }>::strict_decode(reader)?;
        let mut names = BTreeSet::new();
        for field in &inner {
            if !names.insert(&field.name) {
                return Err(DecodeError::DataIntegrityError(
                    "duplicate field name in struct",
                ));
            }
        }
        Ok(NamedFields(inner))
    }
}

impl StrictDecode for EnumVariants {
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        let inner = NonEmptyOrdSet::<Variant, { u8::MAX as usize }>::strict_decode(reader)?;
        let mut tags = BTreeSet::new();
        let mut names = BTreeSet::new();
        for variant in &inner {
            if !tags.insert(variant.tag) {
                return Err(DecodeError::DataIntegrityError(
                    "duplicate variant tag in enum",
                ));
            }
            if !names.insert(&variant.name) {
                return Err(DecodeError::DataIntegrityError(
                    "duplicate variant name in enum",
                ));
            }
        }
        Ok(EnumVariants(inner))
    }
}

#[cfg(feature = "serde")]
mod _serde {
    use amplify::confined::NonEmptyOrdMap;
    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer};

    use super::*;

    impl<'de, Ref: TypeRef + Deserialize<'de>> Deserialize<'de> for NamedFields<Ref> {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let inner = NonEmptyVec::<Field<Ref>, { u8::MAX as usize }>::deserialize(deserializer)?;
            let mut names = BTreeSet::new();
            for field in &inner {
                if !names.insert(&field.name) {
                    return Err(D::Error::custom("duplicate field name in struct"));
                }
            }
            Ok(NamedFields(inner))
        }
    }

    impl<'de> Deserialize<'de> for EnumVariants {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let inner = NonEmptyOrdSet::<Variant, { u8::MAX as usize }>::deserialize(deserializer)?;
            let mut tags = BTreeSet::new();
            let mut names = BTreeSet::new();
            for variant in &inner {
                if !tags.insert(variant.tag) {
                    return Err(D::Error::custom("duplicate variant tag in enum"));
                }
                if !names.insert(&variant.name) {
                    return Err(D::Error::custom("duplicate variant name in enum"));
                }
            }
            Ok(EnumVariants(inner))
        }
    }

    impl<'de, Ref: TypeRef + Deserialize<'de>> Deserialize<'de> for UnionVariants<Ref> {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let inner =
                NonEmptyOrdMap::<Variant, Ref, { u8::MAX as usize }>::deserialize(deserializer)?;
            let mut tags = BTreeSet::new();
            let mut names = BTreeSet::new();
            for variant in inner.keys() {
                if !tags.insert(variant.tag) {
                    return Err(D::Error::custom("duplicate variant tag in union"));
                }
                if !names.insert(&variant.name) {
                    return Err(D::Error::custom("duplicate variant name in union"));
                }
            }
            Ok(UnionVariants(inner))
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::{MaxLen, SemId, StrictMaxLen};

    #[test]
    fn reject_duplicate_names_and_tags_on_decode() {
        // Duplicate struct field names
        let f1 = Field {
            name: fname!("alpha"),
            ty: SemId::unit(),
        };
        let raw_fields = NonEmptyVec::<Field<SemId>, 255>::try_from(vec![f1.clone(), f1]).unwrap();
        let bytes = MaxLen::<1024>::to_serialized(&raw_fields).unwrap();
        assert!(MaxLen::<1024>::from_serialized_slice::<NamedFields<SemId>>(&bytes).is_err());

        // Duplicate enum variant tags with distinct names
        let mut raw_enum = BTreeSet::new();
        raw_enum.insert(Variant::named(0, vname!("first")));
        raw_enum.insert(Variant::named(0, vname!("second")));
        let raw_enum = NonEmptyOrdSet::<Variant, 255>::try_from(raw_enum).unwrap();
        let bytes = MaxLen::<1024>::to_serialized(&raw_enum).unwrap();
        assert!(MaxLen::<1024>::from_serialized_slice::<EnumVariants>(&bytes).is_err());

        // Duplicate enum variant names with distinct tags
        let mut raw_enum2 = BTreeSet::new();
        raw_enum2.insert(Variant::named(0, vname!("same")));
        raw_enum2.insert(Variant::named(1, vname!("same")));
        let raw_enum2 = NonEmptyOrdSet::<Variant, 255>::try_from(raw_enum2).unwrap();
        let bytes = MaxLen::<1024>::to_serialized(&raw_enum2).unwrap();
        assert!(MaxLen::<1024>::from_serialized_slice::<EnumVariants>(&bytes).is_err());

        // Duplicate union variant names across distinct tags
        let mut raw_union = BTreeMap::new();
        raw_union.insert(0u8, VariantInfo {
            name: vname!("dup"),
            ty: SemId::unit(),
        });
        raw_union.insert(1u8, VariantInfo {
            name: vname!("dup"),
            ty: SemId::unit(),
        });
        let raw_union = TinyOrdMap::try_from(raw_union).unwrap();
        let bytes = MaxLen::<1024>::to_serialized(&raw_union).unwrap();
        assert!(MaxLen::<1024>::from_serialized_slice::<UnionVariants<SemId>>(&bytes).is_err());
    }

    #[cfg(feature = "serde")]
    #[test]
    fn reject_duplicate_names_and_tags_on_serde_deserialize() {
        let u = serde_json::to_string(&SemId::unit()).unwrap();

        // Duplicate struct field names in JSON
        let dup_fields_json =
            alloc::format!(r#"[{{"name":"x","ty":{u}}},{{"name":"x","ty":{u}}}]"#);
        assert!(serde_json::from_str::<NamedFields<SemId>>(&dup_fields_json).is_err());

        // Duplicate enum variant tags and duplicate enum variant names in JSON
        assert!(serde_json::from_str::<EnumVariants>(r#"["first:0","second:0"]"#).is_err());
        assert!(serde_json::from_str::<EnumVariants>(r#"["same:0","same:1"]"#).is_err());

        // Duplicate union variant tags and duplicate union variant names in JSON
        let dup_union_tag = alloc::format!(r#"{{"first:0":{u},"second:0":{u}}}"#);
        assert!(serde_json::from_str::<UnionVariants<SemId>>(&dup_union_tag).is_err());
        let dup_union_name = alloc::format!(r#"{{"same:0":{u},"same:1":{u}}}"#);
        assert!(serde_json::from_str::<UnionVariants<SemId>>(&dup_union_name).is_err());
    }
}
