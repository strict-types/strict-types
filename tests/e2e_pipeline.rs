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

//! End-to-end integration tests covering multi-library transpilation, compilation, roundtrip
//! serialization (`.stl`, `.sta`, `.sty`, JSON, YAML, CBOR), cross-library system linking,
//! minimal `TypeSystem::extract` closures, and Vesper structural memory layout projection.

#[macro_use]
extern crate strict_types;

use core::marker::PhantomData;
use core::num::{NonZeroU8, NonZeroU32, NonZeroU64};
use core::str::FromStr;
use std::collections::{BTreeMap, BTreeSet};

use amplify::confined::{Confined, SmallVec, TinyOrdMap, TinyOrdSet, TinyVec};
use amplify::num::{i256, u24, u256};
use baid64::DisplayBaid64;
use strict_types::stl::{AlphaUpper, AlphaUpperNum, ConfinedAscii, HexLower, std_stl};
use strict_types::{
    LibBuilder, SemId, StrictDecode, StrictDeserialize, StrictDumb, StrictEncode, StrictSerialize,
    StrictSum, StrictType, SymbolicLib, SymbolicSys, SystemBuilder, TypeLib, TypeLibId, TypeSysId,
    TypeSystem, Urn,
};

const LIB_CORE: &str = "E2eCore";
const LIB_LEDGER: &str = "E2eLedger";
const LIB_CONTRACT: &str = "E2eContract";

#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Default)]
#[derive(StrictType)]
#[strict_type(lib = LIB_CORE)]
pub struct Marker;

#[derive(Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(
    lib = LIB_CORE,
    dumb = Self(ConfinedAscii::try_from_str("BTC").unwrap())
)]
pub struct Ticker(pub ConfinedAscii<3, 8, AlphaUpper, AlphaUpperNum>);

#[derive(Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(
    lib = LIB_CORE,
    dumb = Self(ConfinedAscii::try_from_str("deadbeef").unwrap())
)]
pub struct HexDigest(pub ConfinedAscii<2, 64, HexLower, HexLower>);

#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = LIB_CORE)]
pub struct WidePrimitives {
    pub small_u24: u24,
    pub big_u256: u256,
    pub signed_i256: i256,
    #[strict_type(dumb = NonZeroU8::MIN)]
    pub nz8: NonZeroU8,
    #[strict_type(dumb = NonZeroU32::MIN)]
    pub nz32: NonZeroU32,
    #[strict_type(dumb = NonZeroU64::MIN)]
    pub nz64: NonZeroU64,
}

#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = LIB_CORE, tags = repr, into_u8, try_from_u8)]
#[repr(u8)]
pub enum OrderSide {
    #[strict_type(dumb)]
    Bid = 1,
    Ask = 2,
    Mid = 10,
}

#[derive(Clone, Eq, PartialEq, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = LIB_LEDGER)]
pub struct Envelope<T: StrictType + StrictDumb + StrictEncode + StrictDecode, const N: usize> {
    #[strict_type(dumb = [0; N])]
    pub nonce: [u8; N],
    pub payload: T,
    #[strict_type(skip)]
    pub cached_tag: u32,
    #[strict_type(skip)]
    pub marker: PhantomData<T>,
}

#[derive(Clone, Eq, PartialEq, Debug)]
#[derive(
    StrictDumb,
    StrictType,
    StrictEncode,
    StrictDecode,
    StrictSerialize,
    StrictDeserialize
)]
#[strict_type(lib = LIB_LEDGER, tags = custom, max_len = 65535)]
pub enum LedgerCommand {
    #[strict_type(tag = 0x01, dumb)]
    Ping,

    #[strict_type(tag = 0x10, rename = "submitOrder")]
    Submit {
        ticker: Ticker,
        side: OrderSide,
        #[strict_type(rename = "lotCount")]
        lots: u64,
        memo: Confined<String, 0, 64>,
        raw_sig: TinyVec<u8>,
    },

    #[strict_type(tag = 0xFE)]
    Batch(u16, [u32; 3]),
}

#[derive(Clone, Eq, PartialEq, Debug)]
#[derive(
    StrictDumb,
    StrictType,
    StrictEncode,
    StrictDecode,
    StrictSerialize,
    StrictDeserialize
)]
#[strict_type(lib = LIB_CONTRACT, max_len = 65535)]
pub struct ContractState {
    pub digest: HexDigest,
    pub metrics: Option<WidePrimitives>,
    pub head: Envelope<LedgerCommand, 32>,
    pub allowlist: TinyOrdSet<Ticker>,
    pub balances: TinyOrdMap<Ticker, u64>,
    pub history: SmallVec<OrderSide>,
}

fn compile_three_libraries() -> (TypeLib, TypeLib, TypeLib, TypeLib) {
    let std = std_stl();

    let core_sym = LibBuilder::with(libname!(LIB_CORE), [std.to_dependency_types()])
        .transpile::<Marker>()
        .transpile::<Ticker>()
        .transpile::<HexDigest>()
        .transpile::<WidePrimitives>()
        .transpile::<OrderSide>()
        .compile_symbols()
        .expect("Core SymbolicLib");

    // Verify @mnemonic annotations in SymbolicLib match compiled TypeLib SemIds.
    let core_ids = core_sym.type_ids();
    let core_lib = core_sym.clone().compile().expect("Core TypeLib");
    let sym_rendered = core_sym.to_string();
    for (name, ty) in &core_lib.types {
        let sem_id = ty.sem_id_named(name);
        assert_eq!(core_ids.get(name), Some(&sem_id));
        let mnemo = sem_id.to_baid64_mnemonic();
        assert!(sym_rendered.contains(&format!("@mnemonic `{mnemo}`")));
    }

    let ledger_lib = LibBuilder::with(libname!(LIB_LEDGER), [
        std.to_dependency_types(),
        core_lib.to_dependency_types(),
    ])
    .transpile::<LedgerCommand>()
    .transpile::<Envelope<LedgerCommand, 32>>()
    .compile()
    .expect("Ledger TypeLib");

    let contract_lib = LibBuilder::with(libname!(LIB_CONTRACT), [
        std.to_dependency_types(),
        core_lib.to_dependency_types(),
        ledger_lib.to_dependency_types(),
    ])
    .transpile::<ContractState>()
    .compile()
    .expect("Contract TypeLib");

    (std, core_lib, ledger_lib, contract_lib)
}

#[test]
fn multi_library_pipeline_and_value_encoding_roundtrip() {
    let (std, core_lib, ledger_lib, contract_lib) = compile_three_libraries();

    // Test StrictEnum trait methods on OrderSide.
    assert_eq!(OrderSide::ALL_VARIANTS.len(), 3);
    assert_eq!(u8::from(OrderSide::Mid), 10);
    assert_eq!(OrderSide::try_from(10u8).unwrap(), OrderSide::Mid);
    assert!(OrderSide::try_from(99u8).is_err());

    // Roundtrip an actual ContractState value through strict binary serialization.
    let mut allowlist = BTreeSet::new();
    allowlist.insert(Ticker(ConfinedAscii::try_from_str("ETH").unwrap()));
    let mut balances = BTreeMap::new();
    balances.insert(Ticker::strict_dumb(), 500_000u64);

    let state = ContractState {
        digest: HexDigest::strict_dumb(),
        metrics: Some(WidePrimitives::strict_dumb()),
        head: Envelope {
            nonce: [0xAB; 32],
            payload: LedgerCommand::Submit {
                ticker: Ticker::strict_dumb(),
                side: OrderSide::Ask,
                lots: 42,
                memo: Confined::try_from(String::from("hello strict")).unwrap(),
                raw_sig: Confined::try_from(vec![1u8, 2, 3, 4]).unwrap(),
            },
            cached_tag: 999, // skipped during strict encoding
            marker: PhantomData,
        },
        allowlist: Confined::try_from(allowlist).unwrap(),
        balances: Confined::try_from(balances).unwrap(),
        history: Confined::try_from(vec![OrderSide::Bid, OrderSide::Mid]).unwrap(),
    };

    let bytes = state.to_strict_serialized().unwrap();
    let decoded = ContractState::from_strict_serialized(bytes).unwrap();
    assert_eq!(decoded.digest, state.digest);
    assert_eq!(decoded.metrics, state.metrics);
    assert_eq!(decoded.head.nonce, state.head.nonce);
    assert_eq!(decoded.head.payload, state.head.payload);
    assert_eq!(decoded.head.cached_tag, 0); // skipped field resets to Default::default()
    assert_eq!(decoded.allowlist, state.allowlist);
    assert_eq!(decoded.balances, state.balances);
    assert_eq!(decoded.history, state.history);

    // TypeLib <-> SymbolicLib disassembly and recompilation preserves TypeLibId.
    for lib in [&core_lib, &ledger_lib, &contract_lib] {
        let disassembled: SymbolicLib = lib.clone().to_symbolic().unwrap();
        let sym_bytes = disassembled.to_strict_serialized().unwrap();
        let sym_decoded = SymbolicLib::from_strict_serialized(sym_bytes).unwrap();
        let recompiled = sym_decoded.compile().unwrap();
        assert_eq!(&recompiled, lib);
        assert_eq!(recompiled.id(), lib.id());

        // Baid64 & URN formatting on TypeLibId
        let id_str = lib.id().to_string();
        assert_eq!(TypeLibId::from_str(&id_str).unwrap(), lib.id());
        let urn = Urn::from(lib.id());
        assert!(urn.to_string().starts_with("urn:sten:lib:stl:"));
        assert!(format!("{urn:#}").starts_with("urn:sten:lib:"));

        // Binary TypeLib roundtrip
        let stl_bytes = lib.to_strict_serialized().unwrap();
        let stl_decoded = TypeLib::from_strict_serialized(stl_bytes).unwrap();
        assert_eq!(&stl_decoded, lib);
    }

    // Link TypeSystem in two opposite import orders and verify identical TypeSysId.
    let sys_forward: SymbolicSys = SystemBuilder::new()
        .import(std.clone())
        .unwrap()
        .import(core_lib.clone())
        .unwrap()
        .import(ledger_lib.clone())
        .unwrap()
        .import(contract_lib.clone())
        .unwrap()
        .finalize()
        .unwrap();

    let sys_reverse: SymbolicSys = SystemBuilder::new()
        .import(contract_lib)
        .unwrap()
        .import(ledger_lib)
        .unwrap()
        .import(core_lib)
        .unwrap()
        .import(std.clone())
        .unwrap()
        .finalize()
        .unwrap();

    // Idempotent duplicate import of identical TypeLib succeeds.
    let sys_dup_import = SystemBuilder::new()
        .import(std.clone())
        .unwrap()
        .import(std)
        .unwrap()
        .finalize()
        .unwrap();
    assert!(sys_dup_import.validate().is_ok());

    assert_eq!(sys_forward.id(), sys_reverse.id());
    assert!(sys_forward.validate().is_ok());

    let sys_id_str = sys_forward.id().to_string();
    assert_eq!(TypeSysId::from_str(&sys_id_str).unwrap(), sys_forward.id());

    // Symbol resolution and reverse lookup
    let state_id: SemId = *sys_forward.resolve("E2eContract.ContractState").unwrap();
    let sem_id_str = state_id.to_string();
    assert_eq!(SemId::from_str(&sem_id_str).unwrap(), state_id);
    let sem_urn = Urn::from(state_id);
    assert!(sem_urn.to_string().starts_with("urn:sten:id:semid:"));
    assert!(format!("{sem_urn:#}").starts_with("urn:sten:id:"));

    assert_eq!(
        sys_forward.lookup(state_id).unwrap().to_string(),
        "E2eContract.ContractState"
    );
    assert_eq!(
        sys_forward.get("E2eContract.ContractState"),
        sys_forward.get(state_id)
    );

    // Extract minimal transitive closure for `E2eCore.Ticker`
    let ticker_id = *sys_forward.resolve("E2eCore.Ticker").unwrap();
    let full_ts = sys_forward.as_types();
    let extracted: TypeSystem = full_ts.extract([ticker_id]).unwrap();
    assert!(extracted.validate().is_ok());
    assert_eq!(extracted.count_types().to_u32(), 5); // Ticker + 2-tuple + AlphaUpper + AlphaUpperNum + [AlphaUpperNum ^ 2..7]
    assert!(extracted.get(ticker_id).is_some());
    assert!(extracted.get(state_id).is_none());

    // Binary roundtrips on SymbolicSys and TypeSystem
    let sys_bytes = sys_forward.to_strict_serialized().unwrap();
    let sys_decoded = SymbolicSys::from_strict_serialized(sys_bytes).unwrap();
    assert_eq!(sys_decoded, sys_forward);
    assert!(sys_decoded.validate().is_ok());

    let ts_bytes = extracted.to_strict_serialized().unwrap();
    let ts_decoded = TypeSystem::from_strict_serialized(ts_bytes).unwrap();
    assert_eq!(ts_decoded, extracted);
    assert!(ts_decoded.validate().is_ok());

    #[cfg(feature = "armor")]
    {
        use strict_types::armor::AsciiArmor;

        let sta = sys_forward.to_ascii_armored_string();
        assert_eq!(
            SymbolicSys::from_ascii_armored_str(&sta).unwrap(),
            sys_forward
        );

        let ts_sta = extracted.to_ascii_armored_string();
        assert_eq!(
            TypeSystem::from_ascii_armored_str(&ts_sta).unwrap(),
            extracted
        );
    }

    #[cfg(feature = "serde")]
    {
        let json = serde_json::to_string_pretty(&sys_forward).unwrap();
        let from_json: SymbolicSys = serde_json::from_str(&json).unwrap();
        assert_eq!(from_json, sys_forward);

        let yaml = serde_yaml::to_string(&extracted).unwrap();
        let from_yaml: TypeSystem = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(from_yaml, extracted);

        let mut cbor = Vec::new();
        ciborium::into_writer(&sys_forward, &mut cbor).unwrap();
        let from_cbor: SymbolicSys = ciborium::from_reader(cbor.as_slice()).unwrap();
        assert_eq!(from_cbor, sys_forward);
    }

    #[cfg(feature = "vesper")]
    {
        use strict_types::layout::MemoryLayout;
        use strict_types::{MaxLen, StrictMaxLen};

        let tree = sys_forward.type_tree("E2eContract.ContractState").unwrap();
        let layout: MemoryLayout = tree.to_layout();
        let layout_bytes = MaxLen::<{ usize::MAX }>::to_serialized(&layout).unwrap();
        let layout_decoded =
            MaxLen::<{ usize::MAX }>::from_serialized_slice::<MemoryLayout>(&layout_bytes).unwrap();
        assert_eq!(layout_decoded, layout);

        let vesper = layout.to_vesper();
        let rendered = tree.to_string();
        assert_eq!(rendered, vesper.display().to_string());
        // Check sparse union tags, unnamed tuple subjects, restricted ASCII, bytes, and UTF-8 str.
        assert!(rendered.contains("tag 1"));
        assert!(rendered.contains("struct submitOrder: tag 16"));
        assert!(rendered.contains("tuple batch: tag 254"));
        assert!(rendered.contains("field _0: U16"));
        assert!(rendered.contains("ascii digest: len 2..=40.h, alias HexDigest, charset HexLower"));
        assert!(
            rendered.contains("ascii ticker: alias Ticker, first AlphaUpper, rest AlphaUpperNum")
        );
        assert!(rendered.contains("str memo:"));
        assert!(rendered.contains("bytes rawSig:"));
    }
}
