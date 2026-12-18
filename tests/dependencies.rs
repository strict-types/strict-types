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

#[macro_use]
extern crate amplify;
#[macro_use]
extern crate strict_types;

use strict_types::stl::{AlphaUnderscore, Bool, std_stl, strict_types_stl};
use strict_types::{
    CompileError, DecodeError, Ident, IoError, LIB_NAME_STD, LibBuilder, ReadRaw, STRICT_TYPES_LIB,
    StrictDecode, StrictEncode, StrictType, SystemBuilder, TranspileError, TypeLib, TypedWrite,
    WriteRaw,
};

const LIB: &str = "Test";

#[derive(Copy, Clone, Debug, PartialOrd, Ord, PartialEq, Eq, Hash, Default)]
pub struct Void;

impl StrictType for Void {
    const STRICT_LIB_NAME: &'static str = LIB;
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        writer.write_unit::<Self>()
    }
}
impl StrictEncode for Void {
    fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> { Ok(writer) }
}
impl StrictDecode for Void {
    fn strict_decode(_reader: &mut impl ReadRaw) -> Result<Self, DecodeError> { Ok(Void) }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Default)]
#[derive(StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = LIB, tags = repr, into_u8, try_from_u8)]
#[repr(u8)]
pub enum Prim {
    #[default]
    A = 1,
    B = 2,
}

#[derive(Clone, Eq, PartialEq, Debug)]
#[derive(StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = LIB, tags = order)]
pub enum Message {
    Init(u8),
    Ping,
    Pong { len: u8, nonce: Void },
    Connect { host: Option<u8>, port: u16 },
}

impl Default for Message {
    fn default() -> Self {
        Message::Pong {
            len: 0,
            nonce: Void,
        }
    }
}

#[derive(Clone, Eq, PartialEq, Debug, Default)]
#[derive(StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = LIB)]
pub struct TypeA(u8, u16);

#[derive(Clone, Eq, PartialEq, Debug, Default)]
#[derive(StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = LIB)]
pub struct TypeB {
    pub one: TypeA,
    pub two: TypeA,
}

#[derive(Clone, Eq, PartialEq, Debug, Default)]
#[derive(StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = LIB)]
pub struct Complex {
    pub a: TypeA,
    pub b: TypeB,
    pub prim: Prim,
    pub msg: Message,
}

#[test]
fn serialize() {
    let std = std_stl();
    let builder = LibBuilder::with(libname!(STRICT_TYPES_LIB), [std.to_dependency_types()])
        .transpile::<TypeLib>();
    let lib = builder.compile().unwrap();

    let builder =
        LibBuilder::with(libname!(LIB), [lib.to_dependency_types()]).transpile::<Complex>();
    let lib = builder.compile_symbols().unwrap();

    println!("{lib}");
}

#[test]
fn dependency_misses_type() {
    #[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Default)]
    #[derive(StrictType, StrictEncode, StrictDecode)]
    #[strict_type(lib = LIB_NAME_STD)]
    struct Fake(());

    #[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Default)]
    #[derive(StrictType, StrictEncode, StrictDecode)]
    #[strict_type(lib = LIB)]
    struct FakeUser(Fake);

    let std = std_stl();
    let builder =
        LibBuilder::with(libname!(LIB), [std.to_dependency_types()]).transpile::<FakeUser>();
    let err = builder.compile().unwrap_err();
    eprintln!("{err}");
    assert!(
        matches!(err, CompileError::DependencyMissesType(lib, _, name) if lib == libname!(LIB_NAME_STD) && name == tn!("Fake"))
    );

    let builder =
        LibBuilder::with(libname!(LIB), [std.to_dependency_types()]).transpile::<FakeUser>();
    let err = builder.compile_symbols().unwrap_err();
    assert!(
        matches!(err, TranspileError::DependencyMissesType(lib, _, name) if lib == libname!(LIB_NAME_STD) && name == tn!("Fake"))
    );
}

#[test]
#[should_panic(
    expected = r#"DependencyMissesType(LibName("Std"), SemId(Array<32>(2f6f3c6afd08302dac10fd7f2944a291af199006da6f39c88182851ca2c01fb8)), TypeName("AlphaUnderscore"))"#
)]
fn type_lib_missing_type() {
    // construct the original SymbolicSys
    let libs_orig = [strict_types_stl(), std_stl()];
    let mut builder_orig = SystemBuilder::new();
    for lib in libs_orig.into_iter() {
        builder_orig = builder_orig.import(lib).unwrap();
    }
    let sys_orig = builder_orig.finalize().unwrap();

    // construct a copy of std_stl that uses only Bool
    let std_stl_mod = LibBuilder::with(libname!(LIB_NAME_STD), None)
        .transpile::<Bool>()
        .compile_symbols()
        .unwrap()
        .compile()
        .unwrap();

    // construct a library that uses the original Ident but depends on the modified std_stl
    let strict_types_stl_mod = LibBuilder::with(libname!(STRICT_TYPES_LIB), [
        std_stl_mod.to_dependency_types()
    ])
    .transpile::<Ident>()
    .compile_symbols()
    .unwrap()
    .compile()
    .unwrap();

    // construct a modified SymbolicSys
    let libs_mod = [strict_types_stl_mod, std_stl_mod];
    let mut builder_mod = SystemBuilder::new();
    for lib in libs_mod.into_iter() {
        builder_mod = builder_mod.import(lib).unwrap();
    }
    let sys_mod = builder_mod.finalize().unwrap();

    // get the sem ID for AlphaUnderscore from the modified SymbolicSys
    let alphaunderscore_semid_orig = sys_orig.resolve("Std.AlphaUnderscore").unwrap();

    // getting the AlphaUnderscore type from the original TypeSystem succeeds, as expected
    sys_orig
        .clone()
        .into_type_system()
        .find(*alphaunderscore_semid_orig)
        .unwrap();
    // getting the AlphaUnderscore type from the modified TypeSystem fails
    sys_mod
        .clone()
        .into_type_system()
        .find(*alphaunderscore_semid_orig)
        .unwrap();
}

#[test]
#[should_panic(
    expected = r#"DependencyMissesType(LibName("Std"), SemId(Array<32>(c89d77def1fe4ffe366c3db514ea6430e18947404c27f3a5688920f4dfc25a2a)), TypeName("AlphaNumUnderscore"))"#
)]
fn type_lib_semid_inconsistency() {
    // construct the original SymbolicSys
    let libs_orig = [strict_types_stl(), std_stl()];
    let mut builder_orig = SystemBuilder::new();
    for lib in libs_orig.into_iter() {
        builder_orig = builder_orig.import(lib).unwrap();
    }
    let sys_orig = builder_orig.finalize().unwrap();

    // define a modified AlphaNumUnderscore
    #[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Display)]
    #[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
    #[strict_type(lib = LIB_NAME_STD, tags = repr, into_u8, try_from_u8)]
    #[display(inner)]
    #[repr(u8)]
    pub enum AlphaNumUnderscore {
        #[strict_type(dumb)]
        #[display("0")]
        Zero = b'0',
    }

    // construct a copy of std_stl that uses the modified AlphaNumUnderscore
    let std_stl_mod = LibBuilder::with(libname!(LIB_NAME_STD), None)
        .transpile::<AlphaUnderscore>()
        .transpile::<AlphaNumUnderscore>()
        .compile_symbols()
        .unwrap()
        .compile()
        .unwrap();

    // construct a library that uses the original Ident but depends on the modified std_stl
    let strict_types_stl_mod = LibBuilder::with(libname!(STRICT_TYPES_LIB), [
        std_stl_mod.to_dependency_types()
    ])
    .transpile::<Ident>()
    .compile_symbols()
    .unwrap()
    .compile()
    .unwrap();

    // construct a modified SymbolicSys
    let libs_mod = [strict_types_stl_mod, std_stl_mod];
    let mut builder_mod = SystemBuilder::new();
    for lib in libs_mod.into_iter() {
        builder_mod = builder_mod.import(lib).unwrap();
    }
    let sys_mod = builder_mod.finalize().unwrap();

    // get the sem IDs for Ident and related types from the original SymbolicSys
    let ident_semid_orig = sys_orig.resolve("StrictTypes.Ident").unwrap();
    let alphaunderscore_semid_orig = sys_orig.resolve("Std.AlphaUnderscore").unwrap();
    let alphanumunderscore_semid_orig = sys_orig.resolve("Std.AlphaNumUnderscore").unwrap();

    // get the sem IDs for Ident and related types from the modified SymbolicSys
    let ident_semid_mod = sys_mod.resolve("StrictTypes.Ident").unwrap();
    let alphaunderscore_semid_mod = sys_mod.resolve("Std.AlphaUnderscore").unwrap();
    let alphanumunderscore_semid_mod = sys_mod.resolve("Std.AlphaNumUnderscore").unwrap();

    // check that Ident and related types are available in the modified TypeSystem
    sys_mod
        .clone()
        .into_type_system()
        .find(*ident_semid_mod)
        .unwrap();
    sys_mod
        .clone()
        .into_type_system()
        .find(*alphaunderscore_semid_mod)
        .unwrap();
    sys_mod
        .clone()
        .into_type_system()
        .find(*alphanumunderscore_semid_mod)
        .unwrap();

    // AlphaUnderscore sem IDs from the 2 SymbolicSys match, as expected
    assert_eq!(alphaunderscore_semid_orig, alphaunderscore_semid_mod);
    // AlphaNumUnderscore sem IDs from the 2 SymbolicSys differ, as expected
    assert_ne!(alphanumunderscore_semid_orig, alphanumunderscore_semid_mod);
    // Ident sem IDs from the 2 SymbolicSys unexpectedly match
    assert_ne!(ident_semid_orig, ident_semid_mod); // fails
}
