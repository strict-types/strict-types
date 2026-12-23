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
extern crate strict_types;

use std::{env, fs};

use strict_types::armor::{ArmorParseError, AsciiArmor};
use strict_types::stl::{std_stl, std_sym, strict_types_stl, strict_types_sym};
use strict_types::typesys::SystemBuilder;
use strict_types::{
    LibBuilder, STRICT_TYPES_LIB, StlFormat, StrictArmorError, StrictDeserialize, StrictSerialize,
    SymbolicSys, TypeLib, TypeSystem,
};

fn lib() -> TypeLib {
    let std = std_stl();
    let builder = LibBuilder::with(libname!(STRICT_TYPES_LIB), [std.to_dependency_types()])
        .transpile::<TypeLib>();
    builder.compile().unwrap()
}

fn sys() -> SymbolicSys {
    let std = std_stl();
    let lib = lib();
    let builder = SystemBuilder::new()
        .import(lib)
        .unwrap()
        .import(std)
        .unwrap();
    builder.finalize().unwrap_or_else(|errors| {
        for err in errors {
            eprintln!("Error: {err}");
        }
        panic!()
    })
}

#[test]
fn library() {
    let lib = lib();
    println!("{lib}");

    let s = lib.to_ascii_armored_string();
    println!("{s}");
    let lib2 = TypeLib::from_ascii_armored_str(&s).unwrap();
    assert_eq!(lib, lib2);
}

#[test]
fn symbols() {
    let sys = sys();
    println!("{sys}");

    let s = sys.to_ascii_armored_string();
    println!("{s}");
    let sys2 = SymbolicSys::from_ascii_armored_str(&s).unwrap();
    assert_eq!(sys, sys2);

    let ts = sys.into_type_system();
    let ts_armored = ts.to_ascii_armored_string();
    let ts2 = TypeSystem::from_ascii_armored_str(&ts_armored).unwrap();
    assert_eq!(ts, ts2);
}

#[test]
fn armor_error_cases() {
    let std = std_stl();
    let valid = std.to_ascii_armored_string();

    let no_id: String = valid
        .lines()
        .filter(|line| !line.starts_with("Id:"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(matches!(
        TypeLib::from_ascii_armored_str(&no_id),
        Err(StrictArmorError::MissedId)
    ));

    let dup_id_values = valid.replacen(
        &format!("Id: {}", std.id()),
        &format!("Id: {}, {}", std.id(), std.id()),
        1,
    );
    assert!(matches!(
        TypeLib::from_ascii_armored_str(&dup_id_values),
        Err(StrictArmorError::MultipleIds)
    ));

    let wrong_id = valid.replacen(
        &format!("Id: {}", std.id()),
        &format!("Id: {}", strict_types_stl().id()),
        1,
    );
    assert!(matches!(
        TypeLib::from_ascii_armored_str(&wrong_id),
        Err(StrictArmorError::MismatchedId { .. })
    ));

    let checksum_line = valid
        .lines()
        .find(|line| line.starts_with("Check-SHA256: "))
        .unwrap();
    let checksum = checksum_line.trim_start_matches("Check-SHA256: ");
    let corrupted = if checksum.starts_with('0') { "1" } else { "0" };
    let bad_checksum_line = format!("Check-SHA256: {corrupted}{}", &checksum[1..]);
    let bad_checksum = valid.replacen(checksum_line, &bad_checksum_line, 1);
    assert!(matches!(
        TypeLib::from_ascii_armored_str(&bad_checksum),
        Err(StrictArmorError::Armor(ArmorParseError::MismatchedChecksum))
    ));
}

#[test]
fn golden_stl_and_sta_parity() {
    const STD_HEADER: &str = "
  Description: Strict types standard library
  Author: Dr Maxim Orlovsky <orlovsky@ubideco.org>
  Copyright (C) 2023-2026 UBIDECO Labs, InDCS. All rights reserved.
  License: Apache-2.0";
    const ST_HEADER: &str = "
  Description: Confined generalized algebraic data types (GADT)
  Author: Dr Maxim Orlovsky <orlovsky@ubideco.org>
  Copyright (C) 2023-2026 UBIDECO Labs, InDCS. All rights reserved.
  License: Apache-2.0";

    let std = std_stl();
    let std_bytes = std.to_strict_serialized().unwrap();
    let expected_std_stl = fs::read("stl/Std@0.1.0.stl").unwrap();
    assert_eq!(std_bytes.as_slice(), expected_std_stl.as_slice());
    assert_eq!(std.strict_serialized_len().unwrap(), expected_std_stl.len());
    assert_eq!(
        TypeLib::from_strict_serialized_slice(&expected_std_stl).unwrap(),
        std
    );

    let expected_std_sta = fs::read_to_string("stl/Std@0.1.0.sta").unwrap();
    assert_eq!(
        format!("{}\n", std.to_ascii_armored_string()),
        expected_std_sta
    );
    assert_eq!(
        TypeLib::from_ascii_armored_str(&expected_std_sta).unwrap(),
        std
    );

    let st = strict_types_stl();
    let st_bytes = st.to_strict_serialized().unwrap();
    let expected_st_stl = fs::read("stl/StrictTypes@0.1.0.stl").unwrap();
    assert_eq!(st_bytes.as_slice(), expected_st_stl.as_slice());
    assert_eq!(st.strict_serialized_len().unwrap(), expected_st_stl.len());
    assert_eq!(
        TypeLib::from_strict_serialized_slice(&expected_st_stl).unwrap(),
        st
    );

    let expected_st_sta = fs::read_to_string("stl/StrictTypes@0.1.0.sta").unwrap();
    assert_eq!(
        format!("{}\n", st.to_ascii_armored_string()),
        expected_st_sta
    );
    assert_eq!(
        TypeLib::from_ascii_armored_str(&expected_st_sta).unwrap(),
        st
    );

    let out_dir = env::temp_dir().join(format!("strict-types-golden-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out_dir);
    fs::create_dir_all(&out_dir).unwrap();

    for fmt in [StlFormat::Binary, StlFormat::Armored, StlFormat::Source] {
        std.serialize(fmt, Some(&out_dir), "0.1.0", Some(STD_HEADER))
            .unwrap();
        st.serialize(fmt, Some(&out_dir), "0.1.0", Some(ST_HEADER))
            .unwrap();
    }

    assert_eq!(
        fs::read(out_dir.join("Std@0.1.0.stl")).unwrap(),
        expected_std_stl
    );
    assert_eq!(
        fs::read_to_string(out_dir.join("Std@0.1.0.sta")).unwrap(),
        expected_std_sta
    );
    let expected_std_sty = fs::read_to_string("stl/Std@0.1.0.sty").unwrap();
    assert_eq!(
        fs::read_to_string(out_dir.join("Std@0.1.0.sty")).unwrap(),
        expected_std_sty
    );

    assert_eq!(
        fs::read(out_dir.join("StrictTypes@0.1.0.stl")).unwrap(),
        expected_st_stl
    );
    assert_eq!(
        fs::read_to_string(out_dir.join("StrictTypes@0.1.0.sta")).unwrap(),
        expected_st_sta
    );
    let expected_st_sty = fs::read_to_string("stl/StrictTypes@0.1.0.sty").unwrap();
    assert_eq!(
        fs::read_to_string(out_dir.join("StrictTypes@0.1.0.sty")).unwrap(),
        expected_st_sty
    );

    fs::remove_dir_all(&out_dir).unwrap();
}

#[test]
fn symbolic_serialize_and_display_formatting() {
    use baid64::DisplayBaid64;

    let sym = strict_types_sym();
    let stl = strict_types_stl();
    let dep_mnemo = stl
        .types
        .get(&tn!("Dependency"))
        .unwrap()
        .sem_id_named(&tn!("Dependency"))
        .to_baid64_mnemonic();
    let default_str = format!("{sym}");
    assert!(default_str.contains(&format!(
        "@mnemonic `{dep_mnemo}`\ntype Dependency        : "
    )));
    for (name, ty) in &stl.types {
        let mnemo = ty.sem_id_named(name).to_baid64_mnemonic();
        assert!(
            default_str.contains(&format!("@mnemonic `{mnemo}`\ntype {name:17} : ")),
            "SymbolicLib mnemonic mismatch for {name}"
        );
    }

    let alt_str = format!("{sym:#}");
    assert!(!alt_str.contains("@mnemonic"));
    assert!(alt_str.contains("type Dependency        : id TypeLibId, name LibName"));

    let wide_str = format!("{sym:24}");
    assert!(wide_str.contains("type Dependency               : "));

    let std_lib = std_stl();
    let std_disp = format!("{std_lib}");
    assert!(std_disp.starts_with(&format!(
        "@@typelib Std -- {}\n\n-- no dependencies\n\n",
        std_lib.id()
    )));
    assert!(!std_disp.contains("@mnemonic"));
    assert!(format!("{std_lib:24}").contains("type Bool                     : false | true"));

    let st_lib = strict_types_stl();
    let st_disp = format!("{st_lib}");
    assert!(st_disp.starts_with(&format!(
        "@@typelib StrictTypes -- {}\n\nimport Std#general-alibi-sample\n\n",
        st_lib.id()
    )));
    assert!(!st_disp.contains("@mnemonic"));

    let out_dir = env::temp_dir().join(format!("strict-types-sym-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out_dir);
    fs::create_dir_all(&out_dir).unwrap();

    std_sym().serialize(Some(&out_dir), "0.1.0", None).unwrap();
    let sym_sty = fs::read_to_string(out_dir.join("Std@0.1.0.sty")).unwrap();
    assert!(
        sym_sty.starts_with("{\x2d\n  Name: Std\n  Version: 0.1.0\n-}\n\n@@typelib Std\n")
    );

    fs::remove_dir_all(&out_dir).unwrap();
}

#[test]
fn type_tree() {
    let sys = sys();
    let tt = sys.type_tree("StrictTypes.TypeLib").unwrap();
    let rendered = format!(
        "{{-
  Description: Data type layout in Vesper language
  Author: Dr Maxim Orlovsky <orlovsky@ubideco.org>
  Copyright (C) 2024 UBIDECO Labs, InDCS. All rights reserved.
  License: Apache-2.0
-}}

{STRICT_TYPES_LIB} vesper lexicon=types

{tt}"
    );
    let expected = fs::read_to_string("stl/TypeLib.vesper").unwrap();
    assert_eq!(rendered, expected);
}
