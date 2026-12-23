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

//! Reverse translation of compiled [`TypeLib`](crate::TypeLib) references ([`LibRef`],
//! [`InlineRef`], [`InlineRef1`], [`InlineRef2`]) back into symbolic [`TranspileRef`]s.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;

use crate::typelib::{ExternRef, ExternTypes, InlineRef, InlineRef1, InlineRef2};
use crate::{
    LibName, LibRef, SemId, SymbolRef, Translate, TranspileRef, Ty, TypeLibId, TypeName, TypeRef,
};

/// Error returned by [`TypeLib::to_symbolic`](crate::TypeLib::to_symbolic) when resolving semantic
/// IDs back into symbolic names.
#[derive(Clone, Eq, PartialEq, Debug, Display, Error)]
#[display(doc_comments)]
pub enum SymbolError {
    /// type with semantic id `{0}` is not known to the library
    UnknownType(SemId),

    /// unknown library reference `{0}`
    UnknownLib(TypeLibId),

    /// library `{0}` contains too many types.
    LibTooLarge(LibName),

    /// too many dependencies.
    TooManyDependencies,
}

/// Lookup tables mapping local [`SemId`]s to [`TypeName`]s and dependency [`TypeLibId`]s to
/// [`LibName`]s during symbolic reverse translation.
pub struct SymbolContext {
    pub(super) reverse_index: BTreeMap<SemId, TypeName>,
    pub(super) lib_index: BTreeMap<TypeLibId, LibName>,
}

impl SymbolContext {
    fn embedded<Ref>(
        &self,
        builder: &mut ExternTypes,
        ty: Ty<Ref>,
    ) -> Result<TranspileRef, SymbolError>
    where
        Ref: TypeRef
            + Translate<TranspileRef, Builder = ExternTypes, Context = Self, Error = SymbolError>,
    {
        ty.translate(builder, self)
            .map(Box::new)
            .map(TranspileRef::Embedded)
    }

    fn named(&self, id: SemId) -> Result<TranspileRef, SymbolError> {
        self.reverse_index
            .get(&id)
            .ok_or(SymbolError::UnknownType(id))
            .cloned()
            .map(TranspileRef::Named)
    }

    fn external(
        &self,
        builder: &mut ExternTypes,
        ext: ExternRef,
    ) -> Result<TranspileRef, SymbolError> {
        let lib_name = self
            .lib_index
            .get(&ext.lib_id)
            .ok_or(SymbolError::UnknownLib(ext.lib_id))?;
        let ty_name = builder
            .get(lib_name)
            .ok_or(SymbolError::UnknownLib(ext.lib_id))?
            .get(&ext.sem_id)
            .ok_or(SymbolError::UnknownType(ext.sem_id))?
            .clone();
        let r = SymbolRef::with(lib_name.clone(), ty_name.clone(), ext.lib_id, ext.sem_id);
        let mut index = builder.remove(lib_name).ok().flatten().unwrap_or_default();
        index
            .insert(ext.sem_id, ty_name)
            .map_err(|_| SymbolError::LibTooLarge(lib_name.clone()))?;
        builder
            .insert(lib_name.clone(), index)
            .map_err(|_| SymbolError::TooManyDependencies)?;
        Ok(TranspileRef::Extern(r))
    }
}

impl Translate<TranspileRef> for LibRef {
    type Context = SymbolContext;
    type Builder = ExternTypes;
    type Error = SymbolError;

    fn translate(
        self,
        builder: &mut Self::Builder,
        ctx: &Self::Context,
    ) -> Result<TranspileRef, Self::Error> {
        match self {
            LibRef::Inline(ty) => ctx.embedded(builder, ty),
            LibRef::Named(id) => ctx.named(id),
            LibRef::Extern(ext) => ctx.external(builder, ext),
        }
    }
}

impl Translate<TranspileRef> for InlineRef {
    type Context = SymbolContext;
    type Builder = ExternTypes;
    type Error = SymbolError;

    fn translate(
        self,
        builder: &mut Self::Builder,
        ctx: &Self::Context,
    ) -> Result<TranspileRef, Self::Error> {
        match self {
            InlineRef::Inline(ty) => ctx.embedded(builder, ty),
            InlineRef::Named(id) => ctx.named(id),
            InlineRef::Extern(ext) => ctx.external(builder, ext),
        }
    }
}

impl Translate<TranspileRef> for InlineRef1 {
    type Context = SymbolContext;
    type Builder = ExternTypes;
    type Error = SymbolError;

    fn translate(
        self,
        builder: &mut Self::Builder,
        ctx: &Self::Context,
    ) -> Result<TranspileRef, Self::Error> {
        match self {
            InlineRef1::Inline(ty) => ctx.embedded(builder, ty),
            InlineRef1::Named(id) => ctx.named(id),
            InlineRef1::Extern(ext) => ctx.external(builder, ext),
        }
    }
}

impl Translate<TranspileRef> for InlineRef2 {
    type Context = SymbolContext;
    type Builder = ExternTypes;
    type Error = SymbolError;

    fn translate(
        self,
        builder: &mut Self::Builder,
        ctx: &Self::Context,
    ) -> Result<TranspileRef, Self::Error> {
        match self {
            InlineRef2::Named(id) => ctx.named(id),
            InlineRef2::Extern(ext) => ctx.external(builder, ext),
        }
    }
}

#[cfg(test)]
mod test {
    use amplify::confined::{NonEmptyOrdMap, SmallOrdMap, TinyOrdMap, TinyOrdSet};

    use super::*;
    use crate::Dependency;

    #[test]
    fn to_symbolic_error_paths() {
        let missing_sem = SemId::from_byte_array([0x55; 32]);
        let bad_local = crate::TypeLib {
            name: libname!("BadLocal"),
            dependencies: TinyOrdSet::new(),
            extern_types: TinyOrdMap::new(),
            types: NonEmptyOrdMap::with_key_value(
                tn!("Broken"),
                Ty::tuple(fields!(LibRef::Named(missing_sem))),
            ),
        };
        assert_eq!(
            bad_local.to_symbolic().unwrap_err(),
            SymbolError::UnknownType(missing_sem)
        );

        // ExternRef pointing to a TypeLibId absent from `dependencies`
        let unknown_lib_id = TypeLibId::from_byte_array([0x77; 32]);
        let ext = ExternRef::with(unknown_lib_id, missing_sem);
        let bad_ext_lib = crate::TypeLib {
            name: libname!("BadExt"),
            dependencies: TinyOrdSet::new(),
            extern_types: TinyOrdMap::new(),
            types: NonEmptyOrdMap::with_key_value(
                tn!("Broken"),
                Ty::tuple(fields!(LibRef::Extern(ext.clone()))),
            ),
        };
        assert_eq!(
            bad_ext_lib.to_symbolic().unwrap_err(),
            SymbolError::UnknownLib(unknown_lib_id)
        );

        // Dependency present in `dependencies`, but absent from `extern_types`
        let mut deps = TinyOrdSet::new();
        deps.push(Dependency::with(unknown_lib_id, libname!("DepLib")))
            .unwrap();
        let bad_ext_missing_table = crate::TypeLib {
            name: libname!("BadExt2"),
            dependencies: deps.clone(),
            extern_types: TinyOrdMap::new(),
            types: NonEmptyOrdMap::with_key_value(
                tn!("Broken"),
                Ty::tuple(fields!(LibRef::Extern(ext.clone()))),
            ),
        };
        assert_eq!(
            bad_ext_missing_table.to_symbolic().unwrap_err(),
            SymbolError::UnknownLib(unknown_lib_id)
        );

        // `extern_types` has `DepLib`, but misses `missing_sem`
        let mut ext_types = TinyOrdMap::new();
        ext_types
            .insert(libname!("DepLib"), SmallOrdMap::new())
            .unwrap();
        let bad_ext_missing_type = crate::TypeLib {
            name: libname!("BadExt3"),
            dependencies: deps,
            extern_types: ext_types,
            types: NonEmptyOrdMap::with_key_value(
                tn!("Broken"),
                Ty::tuple(fields!(LibRef::Extern(ext))),
            ),
        };
        assert_eq!(
            bad_ext_missing_type.to_symbolic().unwrap_err(),
            SymbolError::UnknownType(missing_sem)
        );
    }
}
