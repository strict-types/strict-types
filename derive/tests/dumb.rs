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

// Caused by an imperfection of rust compiler in parsing proc macro args
#![allow(unused_braces, dead_code)]

#[macro_use]
extern crate amplify;

mod common;

use amplify::confined::Confined;
use strict_types::{StrictDecode, StrictDumb, StrictEncode, StrictType};

const TEST_LIB: &str = "TestLib";

#[test]
fn struct_default() -> common::Result {
    #[derive(Clone, PartialEq, Eq, Debug, Default)]
    #[derive(StrictType)]
    #[strict_type(lib = TEST_LIB)]
    struct Field<V: StrictType + StrictEncode + StrictDecode>
    where V: Default
    {
        name: u8,
        value: V,
    }

    assert_eq!(Field::<u8>::strict_dumb(), Field::<u8>::default());

    Ok(())
}

#[test]
fn enum_default() -> common::Result {
    #[allow(dead_code)]
    #[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
    #[derive(StrictType)]
    #[strict_type(lib = TEST_LIB, tags = repr, into_u8, try_from_u8)]
    #[repr(u8)]
    enum Variants {
        One,
        Two,
        #[default]
        Three,
    }

    assert_eq!(Variants::strict_dumb(), Variants::Three);

    Ok(())
}

#[test]
fn enum_explicit() -> common::Result {
    #[allow(dead_code)]
    #[derive(Copy, Clone, PartialEq, Eq, Debug)]
    #[derive(StrictDumb)]
    #[strict_type(lib = TEST_LIB)]
    #[repr(u8)]
    enum Variants {
        One,
        Two,
        #[strict_type(dumb)]
        Three,
    }

    assert_eq!(Variants::strict_dumb(), Variants::Three);

    Ok(())
}

#[test]
fn dumb_wrapper_container() -> common::Result {
    #[derive(Clone, PartialEq, Eq, Debug)]
    #[derive(StrictDumb)]
    #[strict_type(lib = TEST_LIB, dumb = ShortLen(u16::MAX))]
    struct ShortLen(u16);

    assert_eq!(ShortLen::strict_dumb(), ShortLen(u16::MAX));
    Ok(())
}

#[test]
fn dumb_wrapper_field() -> common::Result {
    #[derive(Clone, PartialEq, Eq, Debug)]
    #[derive(StrictDumb)]
    #[strict_type(lib = TEST_LIB)]
    struct ShortLen(#[strict_type(dumb = 1)] u16);

    assert_eq!(ShortLen::strict_dumb(), ShortLen(1));
    Ok(())
}

#[test]
fn dumb_wrapper_precedence() -> common::Result {
    #[derive(Clone, PartialEq, Eq, Debug)]
    #[derive(StrictDumb)]
    #[strict_type(lib = TEST_LIB, dumb = ShortLen(u16::MAX))]
    struct ShortLen(#[strict_type(dumb = 1)] u16);

    assert_eq!(ShortLen::strict_dumb(), ShortLen(u16::MAX));
    Ok(())
}

#[test]
fn dumb_struct() -> common::Result {
    #[allow(unused_braces)]
    #[derive(Copy, Clone, PartialEq, Eq, Debug)]
    #[derive(StrictDumb, StrictType)]
    #[strict_type(lib = TEST_LIB, tags = order, dumb = Dumb::new())]
    struct Dumb {
        field1: u8,
        field2: u16,
    }

    impl Dumb {
        pub fn new() -> Self {
            Dumb {
                field1: 1,
                field2: 2,
            }
        }
    }

    assert_eq!(Dumb::strict_dumb(), Dumb {
        field1: 1,
        field2: 2
    });

    Ok(())
}

#[test]
fn dumb_enum_associated() -> common::Result {
    #[allow(unused_braces)]
    #[derive(Copy, Clone, PartialEq, Eq, Debug)]
    #[derive(StrictDumb, StrictType)]
    #[strict_type(lib = TEST_LIB, tags = order, dumb = { Assoc::Variant { field: 0 } })]
    enum Assoc {
        Variant { field: u8 },
    }

    assert_eq!(Assoc::strict_dumb(), Assoc::Variant { field: 0 });

    Ok(())
}

#[test]
fn dumb_ultra_complex() -> common::Result {
    #[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, From)]
    #[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
    #[strict_type(lib = TEST_LIB, dumb = NamedFields(Confined::with(T::strict_dumb())))]
    pub struct NamedFields<T: StrictType + StrictDumb + StrictEncode + StrictDecode>(
        #[from] Confined<Vec<T>, 1, { u8::MAX as usize }>,
    );

    Ok(())
}

#[test]
fn dumb_unit_named_and_enum_variant_shapes() -> common::Result {
    use std::collections::{BTreeMap, BTreeSet, VecDeque};
    use std::marker::PhantomData;

    #[derive(Copy, Clone, PartialEq, Eq, Debug, StrictDumb, StrictType)]
    #[strict_type(lib = TEST_LIB)]
    struct UnitMarker;

    assert_eq!(UnitMarker::strict_dumb(), UnitMarker);

    #[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
    struct NonDefaultToken;

    #[derive(Clone, PartialEq, Eq, Debug, StrictDumb)]
    #[strict_type(lib = TEST_LIB)]
    struct NamedAuto<'a, T, Raw, const N: usize> {
        normal: T,
        #[strict_type(dumb = [7u8; N])]
        fixed: [u8; N],
        #[strict_type(skip)]
        deque: VecDeque<Raw>,
        #[strict_type(skip)]
        set: BTreeSet<Raw>,
        #[strict_type(skip)]
        map: BTreeMap<Raw, Raw>,
        #[strict_type(skip)]
        borrow: Option<&'a [u8]>,
        phantom: PhantomData<Raw>,
    }

    let auto = NamedAuto::<'static, u16, NonDefaultToken, 4>::strict_dumb();
    assert_eq!(auto.normal, 0);
    assert_eq!(auto.fixed, [7u8; 4]);
    assert!(auto.deque.is_empty());
    assert!(auto.set.is_empty());
    assert!(auto.map.is_empty());
    assert_eq!(auto.borrow, None);

    #[derive(Clone, PartialEq, Eq, Debug, StrictDumb, StrictType)]
    #[strict_type(lib = TEST_LIB, tags = order)]
    enum TupleDumbEnum<T> {
        First,
        #[strict_type(dumb)]
        Second(
            T,
            #[strict_type(dumb = 42)] u16,
            #[strict_type(skip)] String,
        ),
    }

    assert_eq!(
        TupleDumbEnum::<u8>::strict_dumb(),
        TupleDumbEnum::Second(0, 42, String::new())
    );

    #[derive(Clone, PartialEq, Eq, Debug, StrictDumb, StrictType)]
    #[strict_type(lib = TEST_LIB, tags = custom)]
    enum StructDumbEnum<T> {
        #[strict_type(tag = 0x01)]
        Idle,
        #[strict_type(tag = 0x02, dumb)]
        Active {
            val: T,
            #[strict_type(dumb = 99)]
            code: u16,
            #[strict_type(skip)]
            note: String,
        },
    }

    assert_eq!(
        StructDumbEnum::<u8>::strict_dumb(),
        StructDumbEnum::Active {
            val: 0,
            code: 99,
            note: String::new(),
        }
    );

    Ok(())
}
