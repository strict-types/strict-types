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

//! Compilation of symbolic [`TranspileRef`] ASTs into bounded [`LibRef`] / [`TypeLib`] definitions.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::typelib::{Dependency, ExternTypes, InlineRef, InlineRef1, InlineRef2, LibRef};
use crate::{LibName, SemId, Translate, TranspileError, TranspileRef, Ty, TypeName};

/// Mapping from exported [`TypeName`]s in a library to their computed [`SemId`] commitments.
pub type TypeIndex = BTreeMap<TypeName, SemId>;

/// Deprecated alias for [`CompileError`].
#[deprecated(since = "1.3.0", note = "use CompileError")]
pub type TranslateError = CompileError;

/// Error returned while compiling a [`SymbolicLib`](crate::SymbolicLib) into a
/// [`TypeLib`](crate::TypeLib) or mutating a [`TypeLib`](crate::TypeLib).
#[derive(Clone, Eq, PartialEq, Debug, Display, Error)]
#[display(doc_comments)]
pub enum CompileError {
    /// a different type with name `{0}` is already present
    DuplicateName(TypeName),

    /// type `{unknown}` referenced inside `{within}` is not known
    UnknownType {
        /// Unresolved [`TypeName`].
        unknown: TypeName,
        /// Enclosing [`Ty`] expression that referenced `unknown`.
        within: Ty<TranspileRef>,
    },

    /// cyclic type reference involving `{0}`
    CyclicType(TypeName),

    /// return type indicating continue operation
    Continue,

    /// dependency {0} is already present in the library
    DuplicatedDependency(Dependency),

    /// too deep type nesting for type {2} inside {0}, path {1}
    NestedInline(TypeName, String, String),

    /// unknown library {0}
    UnknownLib(LibName),

    /// too many dependencies.
    TooManyDependencies,

    /// too many types
    TooManyTypes,

    /// library `{0}` contains too many types.
    LibTooLarge(LibName),

    /// library `{0}` used as a dependency doesn't provide type `{2}` with id {1}.
    DependencyMissesType(LibName, SemId, TypeName),
}

impl From<TranspileError> for CompileError {
    fn from(err: TranspileError) -> Self {
        match err {
            TranspileError::UnknownType { unknown, within } => {
                Self::UnknownType { unknown, within }
            }
            TranspileError::UnknownLib(lib) => Self::UnknownLib(lib),
            TranspileError::TooManyDependencies => Self::TooManyDependencies,
            TranspileError::TooManyTypes => Self::TooManyTypes,
            TranspileError::LibTooLarge(lib) => Self::LibTooLarge(lib),
            TranspileError::DependencyMissesType(lib, sem_id, type_name) => {
                Self::DependencyMissesType(lib, sem_id, type_name)
            }
        }
    }
}

/// Builder context tracking inline nesting depth and resolved [`TypeIndex`] entries during
/// [`SymbolicLib`](crate::SymbolicLib) compilation.
pub struct NestedContext {
    /// Top-level [`TypeName`] currently being compiled.
    pub top_name: TypeName,
    /// Already-compiled [`TypeName`] to [`SemId`] index.
    pub index: TypeIndex,
    /// Imported external types referenced by the library.
    pub extern_types: ExternTypes,
    /// Stack of inline [`Cls`](crate::Cls) names used for error reporting on excessive nesting.
    pub stack: Vec<String>,
}

impl Translate<LibRef> for TranspileRef {
    type Context = ();
    type Builder = NestedContext;
    type Error = CompileError;

    fn translate(
        self,
        builder: &mut Self::Builder,
        ctx: &Self::Context,
    ) -> Result<LibRef, Self::Error> {
        match self {
            TranspileRef::Embedded(ty) => {
                builder.stack.push(ty.cls().to_string());
                let res = ty.translate(builder, ctx).map(LibRef::Inline);
                builder.stack.pop();
                res
            }
            TranspileRef::Named(name) => {
                let id = builder.index.get(&name).ok_or(CompileError::Continue)?;
                Ok(LibRef::Named(*id))
            }
            TranspileRef::Extern(ext) => Ok(LibRef::Extern(ext.into())),
        }
    }
}

impl Translate<InlineRef> for TranspileRef {
    type Context = ();
    type Builder = NestedContext;
    type Error = CompileError;

    fn translate(
        self,
        builder: &mut Self::Builder,
        ctx: &Self::Context,
    ) -> Result<InlineRef, Self::Error> {
        match self {
            TranspileRef::Embedded(ty) => {
                builder.stack.push(ty.cls().to_string());
                let res = ty.translate(builder, ctx).map(InlineRef::Inline);
                builder.stack.pop();
                res
            }
            TranspileRef::Named(name) => {
                let id = builder.index.get(&name).ok_or(CompileError::Continue)?;
                Ok(InlineRef::Named(*id))
            }
            TranspileRef::Extern(ext) => Ok(InlineRef::Extern(ext.into())),
        }
    }
}

impl Translate<InlineRef1> for TranspileRef {
    type Context = ();
    type Builder = NestedContext;
    type Error = CompileError;

    fn translate(
        self,
        builder: &mut Self::Builder,
        ctx: &Self::Context,
    ) -> Result<InlineRef1, Self::Error> {
        match self {
            TranspileRef::Embedded(ty) => {
                builder.stack.push(ty.cls().to_string());
                let res = ty.translate(builder, ctx).map(InlineRef1::Inline);
                builder.stack.pop();
                res
            }
            TranspileRef::Named(name) => {
                let id = builder.index.get(&name).ok_or(CompileError::Continue)?;
                Ok(InlineRef1::Named(*id))
            }
            TranspileRef::Extern(ext) => Ok(InlineRef1::Extern(ext.into())),
        }
    }
}

impl Translate<InlineRef2> for TranspileRef {
    type Context = ();
    type Builder = NestedContext;
    type Error = CompileError;

    fn translate(
        self,
        builder: &mut Self::Builder,
        _ctx: &Self::Context,
    ) -> Result<InlineRef2, Self::Error> {
        match self {
            TranspileRef::Embedded(_ty) => {
                let mut path = builder.stack.clone();
                let name = path.pop().unwrap_or_else(|| s!("<unnamed>"));
                Err(CompileError::NestedInline(
                    builder.top_name.clone(),
                    path.join("."),
                    name,
                ))
            }
            TranspileRef::Named(name) => {
                let id = builder.index.get(&name).ok_or(CompileError::Continue)?;
                Ok(InlineRef2::Named(*id))
            }
            TranspileRef::Extern(ext) => Ok(InlineRef2::Extern(ext.into())),
        }
    }
}
