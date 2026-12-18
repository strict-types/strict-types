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

#![allow(dead_code, unused_braces)]
#![deny(
    non_upper_case_globals,
    non_camel_case_types,
    non_snake_case,
    unused_mut,
    unused_imports,
    unreachable_patterns
)]

mod common;

use std::num::NonZeroU16;

use strict_encoding_test::test_encoding_roundtrip;
use strict_types::{
    DecodeError, DeserializeError, StrictDecode, StrictDeserialize, StrictDumb, StrictEncode,
    StrictReader, StrictSerialize, StrictType,
};

const TEST_LIB: &str = "TestLib";

#[test]
fn all_four_derives_without_crate_or_strict_encoding_dep() -> common::Result {
    // Binary-only struct without `#[strict_type]` (including `#[strict_encoding(skip)]`)
    #[derive(Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
    struct BinaryOnly(u16, #[strict_encoding(skip)] Vec<u8>);

    test_encoding_roundtrip::<_, 8>(&BinaryOnly(0x0102, Vec::new()), [0x02, 0x01])?;

    // Tuple struct with all six derives and omitted `crate`
    #[derive(Clone, PartialEq, Eq, Debug)]
    #[derive(
        StrictDumb,
        StrictType,
        StrictEncode,
        StrictDecode,
        StrictSerialize,
        StrictDeserialize
    )]
    #[strict_type(lib = TEST_LIB, max_len = 16)]
    struct TupleSkip(
        #[strict_type(dumb = NonZeroU16::MIN)] NonZeroU16,
        #[strict_type(skip)] u32,
        #[strict_type(skip)] Vec<u8>,
        u8,
    );

    let orig = TupleSkip(
        NonZeroU16::new(0x0102).unwrap(),
        0xDEAD_BEEF,
        vec![1, 2],
        0x7F,
    );
    assert_eq!(orig.strict_serialized_len().unwrap(), 3);
    let raw = orig.to_strict_serialized().unwrap();
    assert_eq!(raw.as_slice(), &[0x02, 0x01, 0x7F]);
    let expected = TupleSkip(NonZeroU16::new(0x0102).unwrap(), 0, Vec::new(), 0x7F);
    assert_eq!(TupleSkip::from_strict_serialized(raw).unwrap(), expected);
    let mut slice_buf = [0u8; 8];
    let n = orig.strict_serialize_to_slice(&mut slice_buf).unwrap();
    assert_eq!(
        TupleSkip::from_strict_serialized_slice(&slice_buf[..n]).unwrap(),
        expected
    );

    // Primitive enum + Associated custom-tagged enum with all derives and omitted `crate`
    #[derive(Copy, Clone, PartialEq, Eq, Debug)]
    #[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
    #[strict_type(lib = TEST_LIB, tags = repr, into_u8, try_from_u8)]
    #[repr(u8)]
    enum Mode {
        #[strict_type(dumb)]
        Fast = 1,
        Safe = 2,
    }

    test_encoding_roundtrip::<_, 8>(&Mode::Safe, [2])?;
    let mut r = StrictReader::in_memory::<8>([9u8]);
    assert_eq!(
        Mode::strict_decode(&mut r),
        Err(DecodeError::EnumTagNotKnown("Mode", 9))
    );

    // Generic union with inferred bounds across all six derives (no Strict* or Default trait on
    // UnencodedMarker!)
    #[derive(Copy, Clone, PartialEq, Eq, Debug)]
    struct UnencodedMarker;

    #[derive(Clone, PartialEq, Eq, Debug, Default)]
    struct SkippedOnly(u8);

    #[derive(Clone, PartialEq, Eq, Debug)]
    #[derive(
        StrictDumb,
        StrictType,
        StrictEncode,
        StrictDecode,
        StrictSerialize,
        StrictDeserialize
    )]
    #[strict_type(lib = TEST_LIB, rename = "WireEnvelope", tags = custom, max_len = 32)]
    enum Envelope<T, Marker, S> {
        #[strict_type(tag = 0x10, dumb)]
        Ping,
        #[strict_type(tag = 0x20)]
        Data {
            mode: Mode,
            payload: T,
            marker: core::marker::PhantomData<Marker>,
            #[strict_type(skip)]
            scratch: Vec<T>,
            #[strict_type(skip)]
            skipped_default: S,
        },
    }

    assert_eq!(
        Envelope::<u16, UnencodedMarker, SkippedOnly>::strict_dumb(),
        Envelope::Ping
    );
    test_encoding_roundtrip::<_, 16>(&Envelope::<u16, UnencodedMarker, SkippedOnly>::Ping, [0x10])?;
    let env = Envelope::<u16, UnencodedMarker, SkippedOnly>::Data {
        mode: Mode::Fast,
        payload: 0x0304u16,
        marker: core::marker::PhantomData,
        scratch: vec![99],
        skipped_default: SkippedOnly(7),
    };
    let raw = env.to_strict_serialized().unwrap();
    assert_eq!(raw.as_slice(), &[0x20, 1, 0x04, 0x03]);
    assert_eq!(
        Envelope::<u16, UnencodedMarker, SkippedOnly>::from_strict_serialized(raw).unwrap(),
        Envelope::Data {
            mode: Mode::Fast,
            payload: 0x0304,
            marker: core::marker::PhantomData,
            scratch: Vec::new(),
            skipped_default: SkippedOnly(0),
        }
    );
    assert_eq!(
        Envelope::<u16, UnencodedMarker, SkippedOnly>::from_strict_serialized_slice(&[0x99]),
        Err(DeserializeError::Decode(DecodeError::UnionTagNotKnown(
            "WireEnvelope",
            0x99,
        )))
    );

    // Generic struct with inferred bounds across all four derives
    #[derive(Clone, PartialEq, Eq, Debug)]
    #[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
    #[strict_type(lib = TEST_LIB)]
    struct GenericRecord<A, Marker, Skipped> {
        value: A,
        phantom: core::marker::PhantomData<Marker>,
        #[strict_type(skip)]
        transient: Skipped,
    }
    let rec = GenericRecord::<u16, UnencodedMarker, SkippedOnly>::strict_dumb();
    assert_eq!(rec.value, 0);
    assert_eq!(rec.transient, SkippedOnly(0));
    test_encoding_roundtrip::<_, 16>(&rec, [0x00, 0x00])?;

    // Also verify `strict_types::derive::{...}` path exports work identically
    #[derive(Clone, PartialEq, Eq, Debug)]
    #[derive(
        strict_types::derive::StrictDumb,
        strict_types::derive::StrictType,
        strict_types::derive::StrictEncode,
        strict_types::derive::StrictDecode,
        strict_types::derive::StrictSerialize,
        strict_types::derive::StrictDeserialize
    )]
    #[strict_type(lib = TEST_LIB, max_len = 8)]
    struct ViaDeriveMod {
        val: u8,
    }

    test_encoding_roundtrip::<_, 8>(&ViaDeriveMod { val: 42 }, [42])?;
    let via = ViaDeriveMod { val: 42 };
    let via_raw = via.to_strict_serialized().unwrap();
    assert_eq!(ViaDeriveMod::from_strict_serialized(via_raw).unwrap(), via);

    Ok(())
}

mod no_prelude_hygiene {
    #![no_implicit_prelude]

    use ::strict_types;

    #[derive(
        ::core::clone::Clone,
        ::core::cmp::PartialEq,
        ::core::cmp::Eq,
        ::core::fmt::Debug,
        ::strict_types::StrictDumb,
        ::strict_types::StrictType,
        ::strict_types::StrictEncode,
        ::strict_types::StrictDecode,
        ::strict_types::StrictSerialize,
        ::strict_types::StrictDeserialize
    )]
    #[strict_type(lib = "HygienicLib", max_len = 8)]
    pub struct HygienicDefaultCrate {
        pub a: u8,
        #[strict_type(skip)]
        pub skipped: u16,
    }
}

#[test]
fn no_implicit_prelude_default_strict_types_roundtrip() -> common::Result {
    use no_prelude_hygiene::HygienicDefaultCrate;

    let item = HygienicDefaultCrate {
        a: 0x77,
        skipped: 0,
    };
    test_encoding_roundtrip::<_, 8>(&item, [0x77])?;
    let raw = item.to_strict_serialized().unwrap();
    assert_eq!(
        HygienicDefaultCrate::from_strict_serialized(raw).unwrap(),
        item
    );
    Ok(())
}
