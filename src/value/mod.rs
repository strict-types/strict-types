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

//! Strict values: schema-less representation of strict types. The module includes:
//! - [`Path`] / [`Step`]: path accessors/introspects into strict values;
//! - [STON][ston]: strict type object notation, a JSON-like representation of strict types;
//! - [`decode`]: conversion between strict encoding and strict values;
//! - [`typify`]: checks of strict values against strict type schema;
//! - `convert`: conversion between strict values and other text representations (JSON, YAML, TOML,
//!   etc).

#[macro_use]
mod val;
mod path;
pub mod ston;
pub mod typify;
pub mod decode;
#[cfg(any(feature = "json", feature = "yaml", feature = "toml"))]
pub mod convert;
mod encode;

pub use path::{KeyStep, Path, PathError, Step};
pub use ston::StonError;
pub use val::{Blob, EnumTag, FiniteF64, NonFiniteFloatError, StrictNum, StrictVal};

#[cfg(test)]
mod test_helpers {
    use alloc::borrow::ToOwned as _;

    use amplify::confined::{Confined, NonEmptyString};

    use crate::stl::{std_stl, strict_types_stl};
    use crate::typesys::{SymbolicSys, SystemBuilder};
    use crate::{Ident, LibBuilder};

    #[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
    #[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
    #[strict_type(lib = "TestLib", tags = repr, into_u8, try_from_u8, crate)]
    #[repr(u8)]
    pub enum Precision {
        #[strict_type(dumb)]
        NoDecimals = 0,
        OneDecimal = 1,
        TwoDecimals = 2,
    }

    #[derive(Clone, Eq, PartialEq, Hash, Debug)]
    #[derive(
        StrictDumb,
        StrictType,
        StrictEncode,
        StrictDecode,
        StrictSerialize,
        StrictDeserialize
    )]
    #[strict_type(
        lib = "TestLib",
        dumb = { Nominal::with("DUMB", "Dumb", strict_dumb!()) },
        max_len = 1024,
        crate
    )]
    pub struct Nominal {
        pub ticker: Ident,
        pub name: NonEmptyString<32>,
        pub precision: Precision,
    }

    impl Nominal {
        pub fn with(ticker: &'static str, name: &'static str, precision: u8) -> Self {
            Nominal {
                ticker: Ident::try_from(ticker.to_owned()).unwrap(),
                name: Confined::try_from(name.to_owned()).unwrap(),
                precision: Precision::try_from(precision).unwrap(),
            }
        }
    }

    pub fn test_system() -> SymbolicSys {
        let std = std_stl();
        let st = strict_types_stl();
        let lib = LibBuilder::with("TestLib", [
            std.to_dependency_types(),
            st.to_dependency_types(),
        ])
        .transpile::<Nominal>()
        .compile()
        .unwrap();
        SystemBuilder::new()
            .import(lib)
            .unwrap()
            .import(std)
            .unwrap()
            .import(st)
            .unwrap()
            .finalize()
            .unwrap()
    }
}
