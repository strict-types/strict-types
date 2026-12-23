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

//! Linking of [`TypeLib`]s into a self-contained [`SymbolicSys`] via [`SystemBuilder`].

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use core::fmt::{self, Display, Formatter};

use amplify::confined;

use crate::ast::SemCommit;
use crate::typelib::{ExternRef, InlineRef, InlineRef1, InlineRef2, LibSubref};
use crate::typesys::symbols::SymbolicSys;
use crate::typesys::{SymTy, TypeFqn};
use crate::{
    CommitConsume, Dependency, LibName, LibRef, STRICT_TYPES_LIB, SemId, Translate, Ty, TypeLib,
    TypeName, TypeRef,
};

/// Information about type semantic id and fully qualified name, if any.
#[derive(Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct TypeSymbol {
    /// Cryptographic [`SemId`] of the type.
    pub id: SemId,
    /// Optional symbolic [`TypeFqn`] (`LibName.TypeName`) if the type is named.
    pub fqn: Option<TypeFqn>,
}

impl TypeSymbol {
    /// Constructs a named [`TypeSymbol`] from `id` and `fqn`.
    pub fn with(id: SemId, fqn: TypeFqn) -> TypeSymbol { TypeSymbol { id, fqn: Some(fqn) } }

    /// Constructs an anonymous [`TypeSymbol`] (`fqn = None`) for `id`.
    pub fn unnamed(id: SemId) -> TypeSymbol { TypeSymbol { id, fqn: None } }

    /// Constructs a named [`TypeSymbol`] from `id`, `lib`, and `name`.
    pub fn named(id: SemId, lib: LibName, name: TypeName) -> TypeSymbol {
        TypeSymbol {
            id,
            fqn: Some(TypeFqn::with(lib, name)),
        }
    }
}

impl SemCommit for TypeSymbol {
    fn sem_commit(&self, hasher: &mut impl CommitConsume) { self.id.sem_commit(hasher); }
}

impl TypeRef for TypeSymbol {}

impl Display for TypeSymbol {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.fqn {
            Some(fqn) => Display::fmt(fqn, f),
            None => Display::fmt(&self.id, f),
        }
    }
}

impl Translate<TypeSymbol> for SemId {
    type Builder = ();
    type Context = SymbolicSys;
    type Error = Error;

    fn translate(
        self,
        _builder: &mut Self::Builder,
        ctx: &Self::Context,
    ) -> Result<TypeSymbol, Self::Error> {
        match ctx.lookup(self) {
            None => Ok(TypeSymbol::unnamed(self)),
            Some(fqn) => Ok(TypeSymbol::with(self, fqn.clone())),
        }
    }
}

/// Linker assembling multiple [`TypeLib`]s into a referentially complete [`SymbolicSys`].
#[derive(Clone, Eq, PartialEq, Debug, Default)]
pub struct SystemBuilder {
    pending_deps: BTreeSet<Dependency>,
    imported_deps: BTreeSet<Dependency>,
    types: BTreeMap<SemId, SymTy>,
}

impl SystemBuilder {
    /// Constructs an empty [`SystemBuilder`].
    pub fn new() -> SystemBuilder { SystemBuilder::default() }

    /// Imports a [`TypeLib`] into the builder, flattening inline subtypes into [`SemId`] entries.
    ///
    /// Importing the exact same [`TypeLib`] multiple times is idempotent; importing a different
    /// library with a conflicting [`TypeLibId`](crate::TypeLibId) or [`LibName`] returns
    /// [`Error::DuplicatedDependency`].
    pub fn import(mut self, lib: TypeLib) -> Result<Self, Error> {
        let dependency = Dependency::from(&lib);
        if let Some(present) = self
            .imported_deps
            .iter()
            .find(|dep| dep.id == dependency.id || dep.name == dependency.name)
        {
            if present != &dependency {
                return Err(Error::DuplicatedDependency {
                    present: present.clone(),
                    new: dependency,
                });
            }
            return Ok(self);
        }
        self.pending_deps.remove(&dependency);
        self.imported_deps.insert(dependency);
        self.pending_deps.extend(
            lib.dependencies
                .into_iter()
                .filter(|dep| !self.imported_deps.contains(dep)),
        );

        for (ty_name, ty) in lib.types {
            let id = ty.sem_id_named(&ty_name);
            let ty = ty.translate(&mut self, &())?;
            let info = SymTy::named(lib.name.clone(), ty_name.clone(), ty);
            self.types.insert(id, info);
        }

        Ok(self)
    }

    /// Verifies that all declared dependencies and transitive subtype [`SemId`]s have been
    /// imported, returning the linked [`SymbolicSys`] or all accumulated [`enum@Error`]s.
    pub fn finalize(self) -> Result<SymbolicSys, Vec<Error>> {
        let mut errors = vec![];

        for dep in self.pending_deps {
            errors.push(Error::AbsentImport(dep));
        }

        for (sem_id, info) in &self.types {
            for (inner_id, _) in info.ty.type_refs() {
                if !self.types.contains_key(inner_id) {
                    errors.push(Error::InnerTypeAbsent {
                        unknown: *inner_id,
                        known: *sem_id,
                    });
                }
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }

        SymbolicSys::with(self.imported_deps, self.types).map_err(|err| vec![err])
    }

    #[allow(clippy::multiple_bound_locations)]
    fn translate_inline<Ref: LibSubref>(&mut self, inline_ty: Ty<Ref>) -> Result<SemId, Error>
    where Ref: Translate<SemId, Context = (), Builder = SystemBuilder, Error = Error> {
        // compute id
        let id = inline_ty.sem_id_unnamed();
        // run for nested types
        let ty = inline_ty.translate(self, &())?;
        // add to system
        self.types.insert(id, SymTy::unnamed(ty));
        Ok(id)
    }
}

impl Translate<SemId> for LibRef {
    type Context = ();
    type Builder = SystemBuilder;
    type Error = Error;

    fn translate(
        self,
        builder: &mut Self::Builder,
        _ctx: &Self::Context,
    ) -> Result<SemId, Self::Error> {
        match self {
            LibRef::Named(sem_id) => Ok(sem_id),
            LibRef::Inline(inline_ty) => builder.translate_inline(inline_ty),
            LibRef::Extern(ExternRef { sem_id, .. }) => Ok(sem_id),
        }
    }
}

impl Translate<SemId> for InlineRef {
    type Context = ();
    type Builder = SystemBuilder;
    type Error = Error;

    fn translate(
        self,
        builder: &mut Self::Builder,
        _ctx: &Self::Context,
    ) -> Result<SemId, Self::Error> {
        match self {
            InlineRef::Named(sem_id) => Ok(sem_id),
            InlineRef::Inline(inline_ty) => builder.translate_inline(inline_ty),
            InlineRef::Extern(ExternRef { sem_id, .. }) => Ok(sem_id),
        }
    }
}

impl Translate<SemId> for InlineRef1 {
    type Context = ();
    type Builder = SystemBuilder;
    type Error = Error;

    fn translate(
        self,
        builder: &mut Self::Builder,
        _ctx: &Self::Context,
    ) -> Result<SemId, Self::Error> {
        match self {
            InlineRef1::Named(sem_id) => Ok(sem_id),
            InlineRef1::Inline(inline_ty) => builder.translate_inline(inline_ty),
            InlineRef1::Extern(ExternRef { sem_id, .. }) => Ok(sem_id),
        }
    }
}

impl Translate<SemId> for InlineRef2 {
    type Context = ();
    type Builder = SystemBuilder;
    type Error = Error;

    fn translate(
        self,
        _builder: &mut Self::Builder,
        _ctx: &Self::Context,
    ) -> Result<SemId, Self::Error> {
        match self {
            InlineRef2::Named(sem_id) => Ok(sem_id),
            InlineRef2::Extern(ExternRef { sem_id, .. }) => Ok(sem_id),
        }
    }
}

/// Error returned when importing [`TypeLib`]s into [`SystemBuilder`] or validating a
/// [`TypeSystem`](crate::TypeSystem) / [`SymbolicSys`].
#[derive(Clone, Eq, PartialEq, Debug, Display, From, Error)]
#[display(doc_comments)]
pub enum Error {
    /// required dependency `{0}` was not imported into the builder.
    AbsentImport(Dependency),

    /// dependency `{new}` conflicts with already imported `{present}`.
    DuplicatedDependency {
        /// Already-imported [`Dependency`].
        present: Dependency,
        /// Conflicting [`Dependency`] being imported.
        new: Dependency,
    },

    /// type `{new}` is already exists in the type system as `{present}`.
    RepeatedType {
        /// Newly encountered [`TypeSymbol`].
        new: TypeSymbol,
        /// Existing [`TypeSymbol`] already registered in the symbol table.
        present: TypeSymbol,
    },

    /// type with id `{0}` is not a part of the type system.
    UnknownType(SemId),

    /// type `{unknown}` referenced from `{known}` is not known; perhaps you need to import a
    /// library defining this type.
    InnerTypeAbsent {
        /// Missing child [`SemId`].
        unknown: SemId,
        /// Enclosing [`SemId`] referencing `unknown`.
        known: SemId,
    },

    /// Collection size exceeded strict confinement bounds.
    #[from]
    #[display(inner)]
    Confinement(confined::Error),

    /// Too deeply nested types.
    TooDeep,
}

#[cfg(test)]
mod test {
    use amplify::confined::{NonEmptyOrdMap, TinyOrdSet};

    use super::*;
    use crate::TypeSystem;

    #[test]
    fn finalize_and_validate_detect_absent_inner_type() {
        let missing_id = SemId::from_byte_array([0xAA; 32]);
        let broken_lib = TypeLib {
            name: libname!("BrokenSysLib"),
            dependencies: TinyOrdSet::new(),
            extern_types: default!(),
            types: NonEmptyOrdMap::with_key_value(
                tn!("Holder"),
                Ty::tuple(fields!(LibRef::Named(missing_id))),
            ),
        };
        let holder_id = broken_lib
            .types
            .get(&tn!("Holder"))
            .unwrap()
            .sem_id_named(&tn!("Holder"));

        let errs = SystemBuilder::new()
            .import(broken_lib)
            .unwrap()
            .finalize()
            .unwrap_err();
        assert_eq!(errs, vec![Error::InnerTypeAbsent {
            unknown: missing_id,
            known: holder_id,
        }]);

        let mut raw_sys = TypeSystem::new();
        raw_sys
            .insert_unchecked(holder_id, Ty::tuple(fields!(missing_id)))
            .unwrap();
        assert_eq!(
            raw_sys.validate(),
            Err(vec![Error::InnerTypeAbsent {
                unknown: missing_id,
                known: holder_id,
            }])
        );

        // TypeSymbol::named, SemCommit, Display, and InlineRef2::Extern translation
        use alloc::string::ToString as _;
        let ts_named = TypeSymbol::named(SemId::UNIT, libname!("Std"), tn!("Unit"));
        let ts_unnamed = TypeSymbol::unnamed(SemId::UNIT);
        assert_eq!(ts_named.to_string(), "Std.Unit");
        assert_eq!(ts_unnamed.to_string(), SemId::UNIT.to_string());
        let mut h1 = sha2::Sha256::new();
        ts_named.sem_commit(&mut h1);
        let mut h2 = sha2::Sha256::new();
        SemId::UNIT.sem_commit(&mut h2);
        use sha2::Digest as _;
        assert_eq!(h1.finalize(), h2.finalize());

        // 3-level inline ExternRef imported into SystemBuilder
        let std = crate::stl::std_stl();
        let bool_id = std
            .types
            .get(&tn!("Bool"))
            .unwrap()
            .sem_id_named(&tn!("Bool"));
        let ext = ExternRef::with(std.id(), bool_id);
        let deep_ty = Ty::<LibRef>::tuple(fields!(LibRef::Inline(Ty::tuple(fields!(
            InlineRef::Inline(Ty::tuple(fields!(InlineRef1::Inline(Ty::tuple(fields!(
                InlineRef2::Extern(ext)
            ))))))
        )))));
        let mut deps = TinyOrdSet::new();
        deps.push(Dependency::from(&std)).unwrap();
        let deep_lib = TypeLib {
            name: libname!("DeepSysLib"),
            dependencies: deps,
            extern_types: default!(),
            types: NonEmptyOrdMap::with_key_value(tn!("DeepHolder"), deep_ty),
        };
        let linked = SystemBuilder::new()
            .import(deep_lib)
            .unwrap()
            .import(std)
            .unwrap()
            .finalize()
            .unwrap();
        assert!(linked.validate().is_ok());
    }
}
