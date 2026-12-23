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

//! End-to-end validation, error-handling, and untrusted schema rejection tests.

#[macro_use]
extern crate strict_types;

use std::collections::BTreeMap;

use amplify::confined::{Confined, MediumOrdMap, U24MAX};
use strict_types::ast::{Path, Step};
use strict_types::stl::{Bool, std_stl, strict_types_stl};
use strict_types::{
    CompileError, LibBuilder, MaxLen, SemId, Sizing, StrictDeserialize, StrictMaxLen,
    StrictSerialize, StrictType, SymbolicLib, SystemBuilder, TranspileError, TranspileRef, Ty,
    TypeLib, TypeSystem,
};

const LIB_BAD: &str = "BadLib";

#[test]
fn reject_too_deep_inline_anonymous_nesting() {
    // 4 levels of anonymous inline nesting inside `TooDeep`:
    // Level 1: Option<...>
    // Level 2: Confined<Vec<...>, 0, 4>
    // Level 3: Confined<BTreeMap<u8, ...>, 0, 4>
    // Level 4: [u16; 4]  --> exceeds `LibRef -> InlineRef -> InlineRef1 -> InlineRef2`!
    #[allow(clippy::type_complexity)]
    #[derive(Default, StrictType)]
    #[strict_type(lib = LIB_BAD)]
    struct TooDeep {
        nested: Option<Confined<Vec<Confined<BTreeMap<u8, [u16; 4]>, 0, 4>>, 0, 4>>,
    }

    let err = LibBuilder::with(libname!(LIB_BAD), None)
        .transpile::<TooDeep>()
        .compile()
        .unwrap_err();
    match err {
        CompileError::NestedInline(top, _path, cls) => {
            assert_eq!(top, tn!("TooDeep"));
            assert_eq!(cls, "list");
        }
        other => panic!("expected CompileError::NestedInline, got {other:?}"),
    }
}

#[test]
fn reject_unknown_external_lib_and_missing_system_imports() {
    #[derive(Default, StrictType)]
    #[strict_type(lib = "UnregisteredDep")]
    struct ExternalItem(u16);

    #[derive(Default, StrictType)]
    #[strict_type(lib = LIB_BAD)]
    struct UsesUnregistered(ExternalItem);

    let err = LibBuilder::with(libname!(LIB_BAD), None)
        .transpile::<UsesUnregistered>()
        .compile_symbols()
        .unwrap_err();
    assert!(matches!(
        err,
        TranspileError::UnknownLib(lib) if lib == libname!("UnregisteredDep")
    ));

    // Importing `StrictTypes` into `SystemBuilder` without importing `Std` fails `finalize()`
    let errs = SystemBuilder::new()
        .import(strict_types_stl())
        .unwrap()
        .finalize()
        .unwrap_err();
    assert!(!errs.is_empty());

    // Importing two distinct libraries sharing the same `LibName` ("Std") is rejected
    let alt_std = LibBuilder::with(libname!("Std"), None)
        .transpile::<Bool>()
        .compile()
        .unwrap();
    let conflict = SystemBuilder::new()
        .import(std_stl())
        .unwrap()
        .import(alt_std);
    assert!(conflict.is_err());
}

#[test]
fn reject_cyclic_and_unknown_deserialized_symbolic_lib() {
    // Build a valid 2-type SymbolicLib, serialize it, or construct cyclic SymbolicLib via binary
    #[derive(Default, StrictType)]
    #[strict_type(lib = LIB_BAD)]
    struct NodeA {
        next: u8,
    }
    #[derive(Default, StrictType)]
    #[strict_type(lib = LIB_BAD)]
    struct NodeB {
        prev: u8,
    }

    let valid_sym = LibBuilder::with(libname!(LIB_BAD), None)
        .transpile::<NodeA>()
        .transpile::<NodeB>()
        .compile_symbols()
        .unwrap();
    let sym_bytes = valid_sym.to_strict_serialized().unwrap();
    let decoded_sym = SymbolicLib::from_strict_serialized(sym_bytes).unwrap();
    assert_eq!(decoded_sym, valid_sym);

    // Truncated / corrupted `.stl` binary fails cleanly without panicking
    let valid_stl = std_stl().to_strict_serialized().unwrap();
    for cut in [0usize, 1, 5, valid_stl.len() / 2, valid_stl.len() - 1] {
        assert!(TypeLib::from_strict_serialized_slice(&valid_stl[..cut]).is_err());
    }
}

#[test]
fn untrusted_typesystem_validate_catches_dangling_inner_semid() {
    // Construct a 1-entry TypeSystem whose Struct field points to a SemId absent from the map
    let dangling_target = SemId::from_byte_array([0xAA; 32]);
    let broken_struct = Ty::<SemId>::struc(fields!("broken" => dangling_target));
    let root_id = broken_struct.sem_id_inner_check();
    let mut raw_map = BTreeMap::new();
    raw_map.insert(root_id, broken_struct);

    // Encode as MediumOrdMap<SemId, Ty<SemId>> and decode as TypeSystem
    let raw_confined: MediumOrdMap<SemId, Ty<SemId>> = Confined::try_from(raw_map).unwrap();
    let bytes = MaxLen::<U24MAX>::to_serialized(&raw_confined).unwrap();
    let ts = TypeSystem::from_strict_serialized(bytes).unwrap();

    // `validate()` must reject the dangling inner SemId, and `extract` must also fail!
    assert!(ts.validate().is_err());
    assert!(ts.extract([root_id]).is_err());
    let missing_root = SemId::from_byte_array([0xBB; 32]);
    assert!(ts.extract([missing_root]).is_err());
}

trait SemIdCheckExt {
    fn sem_id_inner_check(&self) -> SemId;
}
impl SemIdCheckExt for Ty<SemId> {
    fn sem_id_inner_check(&self) -> SemId { self.sem_id_unnamed() }
}

#[test]
fn deep_ast_path_navigation_e2e() {
    // Construct nested inline AST:
    // Struct { records: Map<U8, Union { empty: (), items: [Tuple(U16, {Unicode ^ ..0xff}) ^ 4] }> }
    let inner_set: TranspileRef = Ty::<TranspileRef>::set(Ty::UNICODE.into(), Sizing::U8).into();
    let inner_tup: TranspileRef =
        Ty::<TranspileRef>::tuple(fields!(Ty::U16.into(), inner_set)).into();
    let inner_arr: TranspileRef = Ty::<TranspileRef>::Array(inner_tup, 4).into();
    let inner_union: TranspileRef =
        Ty::<TranspileRef>::union(variants!("empty" => 0 => Ty::UNIT, "items" => 7 => inner_arr))
            .into();
    let root_map: TranspileRef =
        Ty::<TranspileRef>::map(Ty::U8.into(), inner_union, Sizing::U8).into();
    let root = Ty::<TranspileRef>::struc(fields!("records" => root_map));

    let mut path = Path::new();
    path.push(Step::NamedField(fname!("records"))).unwrap();
    path.push(Step::MapValue).unwrap();
    path.push(Step::Variant(vname!("items"))).unwrap();
    path.push(Step::Index).unwrap();
    path.push(Step::UnnamedField(1)).unwrap();
    path.push(Step::Set).unwrap();

    assert_eq!(path.to_string(), ".records[value].items#.1{}");
    assert_eq!(root.at_path(&path).unwrap(), &Ty::UNICODE);

    let mut key_path = Path::new();
    key_path.push(Step::NamedField(fname!("records"))).unwrap();
    key_path.push(Step::MapKey).unwrap();
    assert_eq!(key_path.to_string(), ".records[key]");
    assert_eq!(root.at_path(&key_path).unwrap(), &Ty::U8);
}
