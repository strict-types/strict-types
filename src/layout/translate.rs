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

//! Translation of [`TypeInfo`] nodes into Vesper [`TypeVesper`] expressions.

use alloc::string::ToString;

use amplify::confined::Confined;

use super::vesper::{Attr, Pred, TypeVesper};
use crate::ast::ItemCase;
use crate::typesys::{NestedCase, TypeInfo};
use crate::{Primitive, Ty};

impl TypeInfo {
    pub(super) fn to_vesper(&self) -> TypeVesper {
        let TypeInfo {
            ty,
            fqn,
            item,
            nested,
            ..
        } = self;

        let mut attributes = vec![];
        let mut comment = None;
        let name = fqn
            .as_ref()
            .map(|f| f.name.clone())
            .unwrap_or_else(|| tn!("_"));
        let fqn = fqn.as_ref().map(|f| f.name.to_string());
        let subject = match item {
            Some(ItemCase::UnnamedField(pos)) => {
                if name.as_str() == "_" {
                    comment = fqn;
                    ident!("_{}", pos)
                } else {
                    name.into_ident()
                }
            }
            Some(ItemCase::NamedField(_, fname)) => {
                if name.as_str() != "_" {
                    attributes.push(Attr::TypeName(name.into_ident()));
                }
                fname.to_ident()
            }
            Some(ItemCase::UnionVariant(_, vname)) => {
                if name.as_str() != "_" {
                    attributes.push(Attr::TypeName(name.into_ident()));
                }
                vname.to_ident()
            }
            Some(ItemCase::ListItem) | Some(ItemCase::SetItem) if fqn.is_none() => {
                ident!("element")
            }
            Some(ItemCase::MapKey) if fqn.is_some() => {
                if name.as_str() != "_" {
                    attributes.push(Attr::TypeName(name.into_ident()));
                }
                ident!("key")
            }
            Some(ItemCase::MapKey) => ident!("key"),
            Some(ItemCase::MapValue) if fqn.is_some() => {
                if name.as_str() != "_" {
                    attributes.push(Attr::TypeName(name.into_ident()));
                }
                ident!("value")
            }
            Some(ItemCase::MapValue) => ident!("value"),
            _ => name.into_ident(),
        };
        let mut predicate = ty.cls().into();
        match ty {
            Ty::Primitive(prim) if *prim == Primitive::UNIT => {
                attributes.push(Attr::TypeName(ident!("Unit")));
            }
            Ty::Primitive(prim) => {
                attributes.push(Attr::TypeName(ident!("{}", prim)));
            }
            Ty::Array(_, len) => attributes.push(Attr::Len(*len)),
            Ty::List(_, sizing) | Ty::Set(_, sizing) | Ty::Map(_, _, sizing) => {
                attributes.push(Attr::LenRange((*sizing).into()));
            }
            _ => {}
        }
        if ty.is_char_enum() {
            predicate = Pred::Char;
        } else if ty.is_byte_array() {
            predicate = Pred::Bytes;
        }
        for case in nested {
            match case {
                NestedCase::AsciiStr(fqn) => {
                    predicate = Pred::Ascii;
                    if let Some(fqn) = fqn {
                        attributes.push(Attr::AsciiEnum(fqn.name.to_ident()));
                    }
                }
                NestedCase::RStr(first, rest, sizing) => {
                    predicate = Pred::Ascii;
                    if let Some(fqn) = first {
                        attributes.push(Attr::AsciiFirst(fqn.name.to_ident()));
                    }
                    if let Some(fqn) = rest {
                        attributes.push(Attr::AsciiRest(fqn.name.to_ident()));
                    }
                    attributes.push(Attr::LenRange((*sizing).into()));
                }
                NestedCase::ByteStr => {
                    predicate = Pred::Bytes;
                }
                NestedCase::UniStr => {
                    predicate = Pred::Str;
                }
                NestedCase::NewType(fqn) => {
                    attributes.push(Attr::Wrapped(fqn.as_ref().map(|f| f.name.to_ident())));
                }
                NestedCase::Option => {
                    attributes.push(Attr::Option);
                }
            }
        }

        if let Ty::Enum(variants) = ty {
            for var in variants {
                attributes.push(Attr::EnumVariant(var.tag, var.name.to_ident()))
            }
        }
        if let Some(ItemCase::UnionVariant(tag, _)) = item {
            attributes.push(Attr::Tag(*tag));
        }

        TypeVesper {
            subject,
            predicate,
            attributes: Confined::from_checked(attributes),
            content: Default::default(),
            comment,
        }
    }
}

#[cfg(test)]
mod test {
    use alloc::collections::{BTreeMap, BTreeSet};
    use alloc::string::String;
    use alloc::vec::Vec;

    use amplify::confined::Confined;

    use crate::stl::{AlphaNum, AlphaUpper, ConfinedAscii, HexLower, TinyAscii, std_stl};
    use crate::{LibBuilder, SystemBuilder};

    #[test]
    fn translate_all_nested_cases_and_item_roles() {
        #[derive(
            Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Debug, Default, StrictType
        )]
        #[strict_type(lib = "TestVesperTrans", crate)]
        struct KeyId(u16, u16);

        #[derive(
            Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Debug, Default, StrictType
        )]
        #[strict_type(lib = "TestVesperTrans", crate)]
        struct ValData(u32, u32);

        #[derive(
            Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Debug, Default, StrictType
        )]
        #[strict_type(lib = "TestVesperTrans", crate)]
        struct WrappedU16(u16);

        #[derive(StrictDumb, StrictType)]
        #[strict_type(
            lib = "TestVesperTrans",
            dumb = Self {
                ch: HexLower::Zero,
                wrapped: WrappedU16(0),
                homog_ascii: TinyAscii::new(),
                heterog_ascii: ConfinedAscii::try_from_str("A1").unwrap(),
                raw_bytes: Confined::default(),
                utf8_text: Confined::default(),
                nested_sets: Confined::default(),
                named_map: Confined::default(),
            },
            crate
        )]
        struct RichLayout {
            ch: HexLower,
            wrapped: WrappedU16,
            homog_ascii: TinyAscii<HexLower>,
            heterog_ascii: ConfinedAscii<1, 8, AlphaUpper, AlphaNum>,
            raw_bytes: Confined<Vec<u8>, 0, 16>,
            utf8_text: Confined<String, 0, 16>,
            nested_sets: Confined<Vec<Confined<BTreeSet<u16>, 0, 4>>, 0, 4>,
            named_map: Confined<BTreeMap<KeyId, ValData>, 0, 4>,
        }

        let lib = LibBuilder::with("TestVesperTrans", [std_stl().to_dependency_types()])
            .transpile::<RichLayout>()
            .compile()
            .unwrap();
        let sys = SystemBuilder::new()
            .import(lib)
            .unwrap()
            .import(std_stl())
            .unwrap()
            .finalize()
            .unwrap();
        let rendered = sys
            .type_tree("TestVesperTrans.RichLayout")
            .unwrap()
            .to_string();
        assert!(rendered.contains("char ch: HexLower"), "{rendered}");
        assert!(
            rendered.contains("field wrapped: U16, alias WrappedU16"),
            "{rendered}"
        );
        assert!(
            rendered.contains("ascii homogAscii: len 0..=FF.h, charset HexLower"),
            "{rendered}"
        );
        assert!(
            rendered.contains("ascii heterogAscii: first AlphaUpper, rest AlphaNum"),
            "{rendered}"
        );
        assert!(rendered.contains("bytes rawBytes:"), "{rendered}");
        assert!(rendered.contains("str utf8Text:"), "{rendered}");
        assert!(rendered.contains("set element:"), "{rendered}");
        assert!(rendered.contains("tuple key: KeyId"), "{rendered}");
        assert!(rendered.contains("tuple value: ValData"), "{rendered}");
    }
}
