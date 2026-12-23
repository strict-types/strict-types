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

//! Self-contained linked strict type systems ([`TypeSystem`], [`SymbolicSys`], [`TypeSysId`]),
//! multi-library linking ([`SystemBuilder`]), and depth-first type-tree traversal ([`TypeTree`]).

mod type_sys;
mod translate;
mod id;
mod symbols;
mod iter;

pub use id::{TYPESYS_ID_TAG, TypeSysId};
pub use iter::{NestedCase, TypeInfo, TypeTree, TypeTreeIter};
pub use symbols::{SymbolicSys, Symbols};
pub use translate::{Error, SystemBuilder, TypeSymbol};
pub use type_sys::{SymTy, TypeFqn, TypeSpec, TypeSystem, UnknownType};
