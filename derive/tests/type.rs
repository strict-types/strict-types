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
#![allow(unused_braces)]

mod common;

use strict_types::{
    IoError, LIB_EMBEDDED, LibBuilder, StrictDecode, StrictDeserialize, StrictDumb, StrictEncode,
    StrictSerialize, StrictStruct, StrictSum, StrictTuple, StrictType, TranspileRef, Ty,
    TypedWrite, Variant, fname, tn, vname,
};

const TEST_LIB: &str = "TestLib";

#[test]
fn lib_name() -> common::Result {
    #[derive(Clone, PartialEq, Eq, Debug, Default)]
    #[derive(StrictType)]
    #[strict_type(lib = TEST_LIB)]
    struct OtherName(u16);

    assert_eq!(OtherName::STRICT_LIB_NAME, TEST_LIB);

    Ok(())
}

#[test]
fn rename_type() -> common::Result {
    #[derive(Clone, PartialEq, Eq, Debug, Default)]
    #[derive(StrictType)]
    #[strict_type(lib = TEST_LIB, rename = "ShortLen")]
    struct OtherName(u16);

    assert_eq!(OtherName::STRICT_LIB_NAME, TEST_LIB);
    assert_eq!(OtherName::strict_name().unwrap(), tn!("ShortLen"));

    Ok(())
}

#[test]
fn fields() -> common::Result {
    #[derive(Clone, PartialEq, Eq, Debug, Default)]
    #[derive(StrictType)]
    #[strict_type(lib = TEST_LIB)]
    struct Struct {
        must_camelize: u8,
    }

    assert_eq!(Struct::ALL_FIELDS, &["mustCamelize"]);

    Ok(())
}

#[test]
fn variants() -> common::Result {
    #[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
    #[derive(StrictType)]
    #[strict_type(lib = TEST_LIB, tags = repr, into_u8, try_from_u8)]
    #[repr(u8)]
    enum Enum {
        #[default]
        MustCamelize,
    }

    #[allow(unused_braces)]
    #[derive(Copy, Clone, PartialEq, Eq, Debug)]
    #[derive(StrictDumb, StrictType)]
    #[strict_type(lib = TEST_LIB, tags = order, dumb = { Assoc::MustCamelize { field: 0 } })]
    enum Assoc {
        MustCamelize { field: u8 },
    }

    assert_eq!(Enum::ALL_VARIANTS, &[(0, "mustCamelize")]);
    assert_eq!(Assoc::ALL_VARIANTS, &[(0, "mustCamelize")]);

    Ok(())
}

#[test]
fn rename_field() -> common::Result {
    #[derive(Clone, PartialEq, Eq, Debug, Default)]
    #[derive(StrictType)]
    #[strict_type(lib = TEST_LIB)]
    struct Struct {
        must_camelize: u8,

        #[strict_type(rename = "correctName")]
        wrong_name: u8,
    }

    assert_eq!(Struct::ALL_FIELDS, &["mustCamelize", "correctName"]);

    Ok(())
}

#[test]
fn skip_field() -> common::Result {
    #[derive(Clone, PartialEq, Eq, Debug, Default)]
    #[derive(
        StrictType,
        StrictEncode,
        StrictDecode,
        StrictSerialize,
        StrictDeserialize
    )]
    #[strict_type(lib = TEST_LIB, max_len = 16)]
    struct Struct {
        must_camelize: u8,

        #[strict_type(skip)]
        wrong_name: u8,
    }

    assert_eq!(Struct::ALL_FIELDS, &["mustCamelize"]);

    let val = Struct {
        must_camelize: 2,
        wrong_name: 3,
    };
    assert_eq!(val.to_strict_serialized().unwrap().as_slice(), &[2]);
    let val = Struct {
        must_camelize: 2,
        wrong_name: 0,
    };
    assert_eq!(Struct::from_strict_serialized_slice(&[2]).unwrap(), val);

    Ok(())
}

#[test]
fn rename_variant() -> common::Result {
    #[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
    #[derive(StrictType)]
    #[strict_type(lib = TEST_LIB, tags = repr, into_u8, try_from_u8)]
    #[repr(u8)]
    enum Enum {
        #[default]
        MustCamelize,

        #[strict_type(rename = "correctName")]
        WrongName,
    }

    assert_eq!(Enum::ALL_VARIANTS, &[
        (0, "mustCamelize"),
        (1, "correctName")
    ]);

    Ok(())
}

#[test]
fn skip_tuple_field() -> common::Result {
    #[derive(Clone, PartialEq, Eq, Debug, Default)]
    #[derive(
        StrictType,
        StrictEncode,
        StrictDecode,
        StrictSerialize,
        StrictDeserialize
    )]
    #[strict_type(lib = TEST_LIB, max_len = 16)]
    struct TupleSkip(u8, #[strict_type(skip)] u32, u16);

    assert_eq!(TupleSkip::FIELD_COUNT, 2);

    let val = TupleSkip(7, 0xDEAD_BEEF, 0x0102);
    let bytes = val.to_strict_serialized().unwrap();
    assert_eq!(bytes.as_slice(), &[7, 0x02, 0x01]);
    let decoded = TupleSkip::from_strict_serialized(bytes).unwrap();
    assert_eq!(decoded, TupleSkip(7, 0, 0x0102));

    Ok(())
}

#[test]
fn strict_build_transpiles_all_shapes() -> common::Result {
    #[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
    #[derive(StrictType)]
    #[strict_type(lib = TEST_LIB, tags = repr, into_u8, try_from_u8)]
    #[repr(u8)]
    enum Mode {
        #[default]
        Fast = 1,
        Safe = 2,
        #[strict_type(rename = "ultraSafe")]
        Ultra = 5,
    }

    #[derive(Clone, PartialEq, Eq, Debug, Default)]
    #[derive(StrictType)]
    #[strict_type(lib = TEST_LIB)]
    struct Wrapper(u16, #[strict_type(skip)] Vec<u8>);

    #[derive(Clone, PartialEq, Eq, Debug, Default)]
    #[derive(StrictType)]
    #[strict_type(lib = TEST_LIB)]
    struct TupleMulti(
        #[strict_type(skip)] String,
        u8,
        #[strict_type(skip)] usize,
        u32,
    );

    #[derive(Clone, PartialEq, Eq, Debug, Default)]
    #[derive(StrictType)]
    #[strict_type(lib = TEST_LIB, rename = "PacketHeader")]
    struct Header {
        first_byte: u8,
        #[strict_type(skip)]
        scratch: Vec<u8>,
        #[strict_type(rename = "payloadLen")]
        len: u16,
    }

    #[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
    #[derive(StrictType)]
    #[strict_type(lib = TEST_LIB)]
    struct Marker;

    #[allow(dead_code)]
    #[derive(Clone, PartialEq, Eq, Debug)]
    #[derive(StrictDumb, StrictType)]
    #[strict_type(lib = TEST_LIB, tags = custom)]
    enum Action {
        #[strict_type(tag = 0x10, dumb)]
        Ping,
        #[strict_type(tag = 0x20, rename = "rawPayload")]
        Data(Wrapper, #[strict_type(skip)] Vec<u8>, TupleMulti),
        #[strict_type(tag = 0x30)]
        Config {
            mode: Mode,
            #[strict_type(rename = "maxRetries")]
            retries: u8,
            #[strict_type(skip)]
            transient: String,
            header: Header,
            marker: Marker,
        },
    }

    #[allow(dead_code)]
    #[derive(Clone, PartialEq, Eq, Debug)]
    #[derive(StrictDumb, StrictType)]
    #[strict_type(lib = TEST_LIB, tags = order)]
    enum Ordered {
        First(u8),
        #[strict_type(rename = "secondStep", dumb)]
        Second {
            #[strict_type(skip)]
            cache: u64,
            flag: u16,
        },
        Third,
    }

    let sym = LibBuilder::with(TEST_LIB, None)
        .transpile::<Action>()
        .transpile::<Ordered>()
        .compile_symbols()
        .unwrap();
    let types = sym.types();

    // 1. Repr enum preserves explicit discriminants and variant rename.
    let mode_ty = types.get(&tn!("Mode")).expect("Mode type");
    let Ty::Enum(mode_variants) = mode_ty else {
        panic!("expected Ty::Enum for Mode, got {mode_ty:?}");
    };
    let mode_list: Vec<(u8, &str)> = mode_variants
        .iter()
        .map(|v| (v.tag, v.name.as_str()))
        .collect();
    assert_eq!(mode_list, vec![(1, "fast"), (2, "safe"), (5, "ultraSafe")]);
    assert_eq!(mode_ty.to_string(), "fast#1 | safe | ultraSafe#5\n");

    // 2. Newtype with skipped field collapses to a 1-field tuple (`Wrapper = U16`).
    let wrapper_ty = types.get(&tn!("Wrapper")).expect("Wrapper type");
    assert!(wrapper_ty.is_newtype());
    assert_eq!(wrapper_ty.to_string(), "U16");

    // 3. Multi-field tuple struct excludes skipped fields and preserves field order.
    let tuple_ty = types.get(&tn!("TupleMulti")).expect("TupleMulti type");
    let Ty::Tuple(tuple_fields) = tuple_ty else {
        panic!("expected Ty::Tuple for TupleMulti, got {tuple_ty:?}");
    };
    assert_eq!(tuple_fields.as_slice(), &[Ty::U8.into(), Ty::U32.into()]);
    assert_eq!(tuple_ty.to_string(), "U8, U32");

    // 4. Named struct honors container rename, field rename, skipped field exclusion, and order.
    assert!(!types.contains_key(&tn!("Header")));
    let header_ty = types.get(&tn!("PacketHeader")).expect("PacketHeader type");
    let Ty::Struct(header_fields) = header_ty else {
        panic!("expected Ty::Struct for PacketHeader, got {header_ty:?}");
    };
    let header_list: Vec<(&str, &TranspileRef)> = header_fields
        .iter()
        .map(|f| (f.name.as_str(), &f.ty))
        .collect();
    assert_eq!(header_list, vec![
        ("firstByte", &Ty::U8.into()),
        ("payloadLen", &Ty::U16.into())
    ]);
    assert_eq!(header_ty.to_string(), "firstByte U8, payloadLen U16");

    // 5. Unit struct explicitly registers as unit `()`.
    let marker_ty = types.get(&tn!("Marker")).expect("Marker type");
    assert_eq!(marker_ty, &Ty::UNIT);
    assert_eq!(marker_ty.to_string(), "()");

    // 6. Custom-tagged union honors custom tags, variant rename, skipped tuple/struct fields, field
    //    renames, and exact variant/field order.
    let action_ty = types.get(&tn!("Action")).expect("Action type");
    let Ty::Union(action_variants) = action_ty else {
        panic!("expected Ty::Union for Action, got {action_ty:?}");
    };
    let action_tags: Vec<(u8, &str)> = action_variants
        .keys()
        .map(|v| (v.tag, v.name.as_str()))
        .collect();
    assert_eq!(action_tags, vec![
        (0x10, "ping"),
        (0x20, "rawPayload"),
        (0x30, "config")
    ]);
    assert_eq!(
        action_variants.get(&Variant::named(0x10, vname!("ping"))),
        Some(&Ty::UNIT.into())
    );

    let raw_payload_ref = action_variants
        .get(&Variant::named(0x20, vname!("rawPayload")))
        .expect("rawPayload");
    let TranspileRef::Embedded(raw_payload_ty) = raw_payload_ref else {
        panic!("expected inline tuple for rawPayload, got {raw_payload_ref:?}");
    };
    let Ty::Tuple(raw_payload_fields) = raw_payload_ty.as_ref() else {
        panic!("expected Ty::Tuple for rawPayload, got {raw_payload_ty:?}");
    };
    assert_eq!(raw_payload_fields.as_slice(), &[
        TranspileRef::Named(tn!("Wrapper")),
        TranspileRef::Named(tn!("TupleMulti")),
    ]);

    let config_ref = action_variants
        .get(&Variant::named(0x30, vname!("config")))
        .expect("config");
    let TranspileRef::Embedded(config_ty) = config_ref else {
        panic!("expected inline struct for config, got {config_ref:?}");
    };
    let Ty::Struct(config_fields) = config_ty.as_ref() else {
        panic!("expected Ty::Struct for config, got {config_ty:?}");
    };
    let config_list: Vec<(&str, &TranspileRef)> = config_fields
        .iter()
        .map(|f| (f.name.as_str(), &f.ty))
        .collect();
    assert_eq!(config_list, vec![
        ("mode", &TranspileRef::Named(tn!("Mode"))),
        ("maxRetries", &Ty::U8.into()),
        ("header", &TranspileRef::Named(tn!("PacketHeader"))),
        ("marker", &TranspileRef::Named(tn!("Marker"))),
    ]);
    assert!(config_fields.ty_by_name(&fname!("transient")).is_none());

    // 7. Order-tagged union assigns 0..N tags, honors variant rename, and excludes skipped fields.
    let ordered_ty = types.get(&tn!("Ordered")).expect("Ordered type");
    let Ty::Union(ordered_variants) = ordered_ty else {
        panic!("expected Ty::Union for Ordered, got {ordered_ty:?}");
    };
    let ordered_tags: Vec<(u8, &str)> = ordered_variants
        .keys()
        .map(|v| (v.tag, v.name.as_str()))
        .collect();
    assert_eq!(ordered_tags, vec![
        (0, "first"),
        (1, "secondStep"),
        (2, "third")
    ]);
    let second_ref = ordered_variants
        .get(&Variant::named(1, vname!("secondStep")))
        .expect("secondStep");
    assert_eq!(second_ref.to_string(), "flag U16");

    // 8. Full library compilation resolves all named references cleanly.
    let lib = sym.compile().unwrap();
    for expected in [
        "Action",
        "Ordered",
        "Wrapper",
        "TupleMulti",
        "PacketHeader",
        "Mode",
        "Marker",
    ] {
        assert!(
            lib.types.contains_key(&tn!(expected)),
            "missing compiled type {expected}"
        );
    }

    // 9. Explicit `PhantomData` unit registration and `Box<T>` transparent name delegation.
    #[derive(Clone, PartialEq, Eq, Debug, Default)]
    #[derive(StrictType)]
    #[strict_type(lib = TEST_LIB)]
    struct WithPhantomAndBox {
        ghost: core::marker::PhantomData<u64>,
        boxed_mode: Box<Mode>,
    }

    let sym2 = LibBuilder::with(TEST_LIB, None)
        .transpile::<WithPhantomAndBox>()
        .compile_symbols()
        .unwrap();
    let pbox_ty = sym2.types().get(&tn!("WithPhantomAndBox")).unwrap();
    assert_eq!(pbox_ty.to_string(), "ghost (), boxedMode Mode");
    assert!(!sym2.types().contains_key(&tn!("BoxMode")));
    assert!(sym2.types().contains_key(&tn!("Mode")));
    let _ = sym2.compile().unwrap();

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
    struct DefaultCrateAllSix {
        a: u8,
        #[strict_type(dumb = 99)]
        b: u16,
    }

    let def_dumb = DefaultCrateAllSix::strict_dumb();
    assert_eq!(def_dumb, DefaultCrateAllSix { a: 0, b: 99 });
    let def_raw = def_dumb.to_strict_serialized().unwrap();
    assert_eq!(
        DefaultCrateAllSix::from_strict_serialized(def_raw).unwrap(),
        def_dumb
    );

    #[derive(Clone, PartialEq, Eq, Debug)]
    #[derive(
        StrictDumb,
        StrictType,
        StrictEncode,
        StrictDecode,
        StrictSerialize,
        StrictDeserialize
    )]
    #[strict_type(lib = TEST_LIB, crate = strict_types, max_len = 16)]
    #[strict_encoding(crate = strict_types::strict_encoding)]
    struct Coexist {
        a: u8,
        #[strict_type(dumb = 42)]
        b: u16,
    }

    let dumb = Coexist::strict_dumb();
    assert_eq!(dumb, Coexist { a: 0, b: 42 });
    let encoded = dumb.to_strict_serialized().unwrap();
    assert_eq!(Coexist::from_strict_serialized(encoded).unwrap(), dumb);

    Ok(())
}

#[test]
#[should_panic(
    expected = "no type found after strict encoding procedure for `TestLib.MissingNamed`"
)]
fn reject_missing_named_strict_build_registration() {
    #[derive(Default)]
    struct MissingNamed(#[allow(dead_code)] u16);

    impl StrictType for MissingNamed {
        const STRICT_LIB_NAME: &'static str = TEST_LIB;
        fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> { Ok(writer) }
    }

    let _ = LibBuilder::with(TEST_LIB, None).transpile::<MissingNamed>();
}

#[test]
#[should_panic(expected = "no type found after strict encoding procedure")]
fn reject_missing_embedded_strict_build_registration() {
    #[derive(Default)]
    struct MissingEmbedded;

    impl StrictType for MissingEmbedded {
        const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
        fn strict_name() -> Option<strict_types::TypeName> { None }
        fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> { Ok(writer) }
    }

    #[derive(Default, StrictType)]
    #[strict_type(lib = TEST_LIB)]
    struct Holder(MissingEmbedded);

    let _ = LibBuilder::with(TEST_LIB, None).transpile::<Holder>();
}

#[test]
#[should_panic(expected = "no type found after strict encoding procedure for `ExtLib.MissingExt`")]
fn reject_missing_external_strict_build_registration() {
    #[derive(Default)]
    struct MissingExt(#[allow(dead_code)] u32);

    impl StrictType for MissingExt {
        const STRICT_LIB_NAME: &'static str = "ExtLib";
        fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> { Ok(writer) }
    }

    #[derive(Default, StrictType)]
    #[strict_type(lib = TEST_LIB)]
    struct Holder(MissingExt);

    let _ = LibBuilder::with(TEST_LIB, None).transpile::<Holder>();
}

#[test]
fn nonzero_dumb_non_default_tuples_and_deterministic_strict_names() {
    use core::num::{NonZeroU8, NonZeroU16, NonZeroU32};

    #[derive(Copy, Clone, PartialEq, Eq, Debug, StrictDumb, StrictType)]
    #[strict_type(lib = TEST_LIB, dumb = Self(1))]
    struct NonDefaultId(u16);

    #[derive(Clone, PartialEq, Eq, Debug, StrictDumb, StrictType)]
    #[strict_type(lib = TEST_LIB)]
    struct BorrowedView<'a> {
        #[strict_type(dumb = NonZeroU32::MIN)]
        id: NonZeroU32,
        opt: Option<NonDefaultId>,
        #[strict_type(dumb = [NonZeroU16::MIN; 2])]
        arr: [NonZeroU16; 2],
        #[strict_type(dumb = (NonZeroU8::MIN, NonDefaultId(1)))]
        pair: (NonZeroU8, NonDefaultId),
        #[strict_type(skip)]
        borrow: Option<&'a [u8]>,
    }

    #[derive(Clone, PartialEq, Eq, Debug, StrictDumb, StrictType)]
    #[strict_type(lib = TEST_LIB, dumb = Self([0; N]))]
    struct FixedChunk<const N: usize>([u8; N]);

    assert_eq!(BorrowedView::strict_name(), Some(tn!("BorrowedView")));
    assert_eq!(FixedChunk::<16>::strict_name(), Some(tn!("FixedChunk16")));

    let sym = LibBuilder::with(TEST_LIB, None)
        .transpile::<BorrowedView<'static>>()
        .transpile::<FixedChunk<16>>()
        .compile_symbols()
        .unwrap();
    let bv = sym.types().get(&tn!("BorrowedView")).unwrap();
    assert_eq!(
        bv.to_string(),
        "id N32\n                       , opt NonDefaultId?\n                       , arr [N16 ^ \
         2]\n                       , pair N8, NonDefaultId"
    );
    let fc = sym.types().get(&tn!("FixedChunk16")).unwrap();
    assert_eq!(fc.to_string(), "[Byte ^ 16]");
    let _ = sym.compile().unwrap();
}
