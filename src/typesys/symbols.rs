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

#![allow(rustdoc::private_intra_doc_links)]

//! Bidirectional symbol tables ([`Symbols`]) and linked symbolic type systems ([`SymbolicSys`]).

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::fmt::{self, Display, Formatter};
use core::ops::Index;

use amplify::confined::{self, MediumOrdSet, SmallOrdSet};

use crate::typesys::{SymTy, TypeFqn, TypeSpec, TypeSymbol, TypeSysId, TypeTree, translate};
use crate::{
    DecodeError, Dependency, ReadRaw, STRICT_TYPES_LIB, SemId, StrictDecode, Translate, Ty,
    TypeSystem,
};

/// Bidirectional symbol table mapping between [`TypeFqn`]s and [`SemId`]s across imported
/// libraries.
#[derive(Clone, Debug)]
#[derive(
    StrictType,
    StrictDumb,
    StrictEncode,
    StrictSerialize,
    StrictDeserialize
)]
#[strict_type(lib = STRICT_TYPES_LIB, max_len = confined::U24MAX, crate)]
#[cfg_attr(feature = "serde", derive(Serialize))]
pub struct Symbols {
    libs: SmallOrdSet<Dependency>,
    symbols: MediumOrdSet<TypeSymbol>,
    #[strict_type(skip)]
    #[cfg_attr(feature = "serde", serde(skip))]
    by_fqn: BTreeMap<TypeFqn, SemId>,
}

impl PartialEq for Symbols {
    fn eq(&self, other: &Self) -> bool { self.libs == other.libs && self.symbols == other.symbols }
}
impl Eq for Symbols {}

impl StrictDecode for Symbols {
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        let libs = SmallOrdSet::<Dependency>::strict_decode(reader)?;
        let symbols = MediumOrdSet::<TypeSymbol>::strict_decode(reader)?;
        Ok(Self::from_parts(libs, symbols))
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Symbols {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        struct SymbolsHelper {
            libs: SmallOrdSet<Dependency>,
            symbols: MediumOrdSet<TypeSymbol>,
        }
        let helper = SymbolsHelper::deserialize(deserializer)?;
        Ok(Self::from_parts(helper.libs, helper.symbols))
    }
}

impl Symbols {
    fn from_parts(libs: SmallOrdSet<Dependency>, symbols: MediumOrdSet<TypeSymbol>) -> Self {
        let mut by_fqn = BTreeMap::new();
        for sym in &symbols {
            if let Some(fqn) = &sym.fqn {
                by_fqn.insert(fqn.clone(), sym.id);
            }
        }
        Self {
            libs,
            symbols,
            by_fqn,
        }
    }

    pub(crate) fn with(
        libs: impl IntoIterator<Item = Dependency>,
    ) -> Result<Self, confined::Error> {
        Ok(Self {
            libs: SmallOrdSet::try_from_iter(libs)?,
            symbols: empty!(),
            by_fqn: BTreeMap::new(),
        })
    }

    pub(crate) fn update_unchecked(
        &mut self,
        sem_id: SemId,
        orig: Option<TypeFqn>,
    ) -> Result<(), translate::Error> {
        let sym = TypeSymbol {
            id: sem_id,
            fqn: orig.clone(),
        };
        if let Some(present) = self.symbols.get(&sym) {
            return Err(translate::Error::RepeatedType {
                new: sym,
                present: present.clone(),
            });
        }
        self.symbols.push(sym)?;
        if let Some(fqn) = orig {
            self.by_fqn.insert(fqn, sem_id);
        }
        Ok(())
    }

    /// Resolves a fully qualified type name (`spec`) to its [`SemId`].
    pub fn get(&self, spec: impl Into<TypeFqn>) -> Option<&SemId> {
        let needle = spec.into();
        self.by_fqn.get(&needle)
    }

    /// Looks up the [`TypeFqn`] associated with `sem_id`, if the type is named.
    pub fn lookup(&self, sem_id: SemId) -> Option<&TypeFqn> {
        self.symbols
            .as_unconfined()
            .range(TypeSymbol::unnamed(sem_id)..)
            .next()
            .filter(|sym| sym.id == sem_id)
            .and_then(|sym| sym.fqn.as_ref())
    }
}

impl Index<&'static str> for Symbols {
    type Output = SemId;

    fn index(&self, index: &'static str) -> &Self::Output {
        self.get(index)
            .unwrap_or_else(|| panic!("type {index} is absent in the type system"))
    }
}

impl Display for Symbols {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        writeln!(f)?;
        for dep in &self.libs {
            writeln!(f, "{dep} as {}", dep.name)?;
        }
        writeln!(f, "{{--")?;
        for sym in &self.symbols {
            if let Some(fqn) = &sym.fqn {
                writeln!(f, "  {} => {}", fqn, sym.id)?;
            }
        }
        writeln!(f, "--}}")
    }
}

/// Linked [`TypeSystem`] paired with its [`Symbols`] table for human-readable name resolution and
/// [`TypeTree`] layout inspection.
#[derive(Getters, Clone, Eq, PartialEq, Debug)]
#[getter(prefix = "as_")]
#[derive(
    StrictType,
    StrictDumb,
    StrictEncode,
    StrictDecode,
    StrictSerialize,
    StrictDeserialize
)]
#[strict_type(lib = STRICT_TYPES_LIB, max_len = confined::U24MAX, crate)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct SymbolicSys {
    /// Symbol table mapping between [`TypeFqn`]s and [`SemId`]s.
    pub(super) symbols: Symbols,
    /// Underlying linked [`TypeSystem`].
    pub(super) types: TypeSystem,
}

impl SymbolicSys {
    pub(crate) fn with(
        libs: impl IntoIterator<Item = Dependency>,
        types: BTreeMap<SemId, SymTy>,
    ) -> Result<Self, translate::Error> {
        let mut sys = TypeSystem::new();
        let mut sym = Symbols::with(libs)?;

        for (sem_id, info) in types {
            sys.insert_unchecked(sem_id, info.ty)?;
            sym.update_unchecked(sem_id, info.orig)?;
        }

        Ok(Self {
            symbols: sym,
            types: sys,
        })
    }

    /// Combines an existing [`TypeSystem`] and [`Symbols`] table into a [`SymbolicSys`].
    pub fn new(types: TypeSystem, symbols: Symbols) -> Self { Self { symbols, types } }

    /// Computes the cryptographic [`TypeSysId`] of the underlying [`TypeSystem`].
    pub fn id(&self) -> TypeSysId { self.types.id() }

    /// Looks up a [`Ty<SemId>`] definition by either [`SemId`] or [`TypeFqn`] ([`TypeSpec`]).
    pub fn get(&self, spec: impl Into<TypeSpec>) -> Option<&Ty<SemId>> {
        let sem_id = self.to_sem_id(spec)?;
        self.types.get(sem_id)
    }

    /// Returns a [`TypeTree`] view rooted at `spec`, if the type exists in this system.
    pub fn type_tree(&self, spec: impl Into<TypeSpec>) -> Option<TypeTree<'_>> {
        let sem_id = self.to_sem_id(spec)?;
        let _ = self.types.get(sem_id)?;
        Some(TypeTree::new(sem_id, self))
    }

    /// Resolves a symbolic [`TypeFqn`] (or `"LibName.TypeName"` `&'static str`) to its [`SemId`].
    pub fn resolve(&self, fqn: impl Into<TypeFqn>) -> Option<&SemId> { self.symbols.get(fqn) }

    /// Looks up the symbolic [`TypeFqn`] for `sem_id`, if named.
    pub fn lookup(&self, sem_id: SemId) -> Option<&TypeFqn> { self.symbols.lookup(sem_id) }

    /// Converts a [`TypeSpec`] (`SemId` or `TypeFqn`) into a [`SemId`].
    pub fn to_sem_id(&self, spec: impl Into<TypeSpec>) -> Option<SemId> {
        match spec.into() {
            TypeSpec::SemId(sem_id) => Some(sem_id),
            TypeSpec::Fqn(fqn) => self.resolve(fqn).copied(),
        }
    }

    /// Discards symbolic metadata and returns the inner [`TypeSystem`].
    pub fn into_type_system(self) -> TypeSystem { self.types }

    /// Validates referential completeness of the [`TypeSystem`] and consistency of the [`Symbols`]
    /// table (checking that all symbol IDs exist and no [`TypeFqn`] is duplicated).
    pub fn validate(&self) -> Result<(), Vec<translate::Error>> {
        let mut errors = match self.types.validate() {
            Ok(()) => Vec::new(),
            Err(errs) => errs,
        };
        let mut seen_fqns = BTreeMap::<&TypeFqn, &TypeSymbol>::new();
        for sym in &self.symbols.symbols {
            if !self.types.contains_key(&sym.id) {
                errors.push(translate::Error::UnknownType(sym.id));
            }
            if let Some(fqn) = &sym.fqn
                && let Some(present) = seen_fqns.insert(fqn, sym)
            {
                errors.push(translate::Error::RepeatedType {
                    new: sym.clone(),
                    present: (*present).clone(),
                });
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

impl Display for SymbolicSys {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        writeln!(f, "typesys -- {:+}", self.id())?;
        writeln!(f)?;
        for (id, ty) in self.types.as_unconfined() {
            let ty = ty
                .clone()
                .translate(&mut (), self)
                .expect("type system inconsistency");
            match self.lookup(*id) {
                Some(fqn) => {
                    writeln!(f, "-- {id:-}")?;
                    writeln!(f, "data {fqn}: {ty:-}")?;
                }
                None => writeln!(f, "data {id:-}: {ty:-}")?,
            }
        }
        Ok(())
    }
}

#[cfg(feature = "armor")]
impl crate::StrictArmor for SymbolicSys {
    type Id = TypeSysId;
    const PLATE_TITLE: &'static str = "STRICT SYMBOLIC TYPES";

    fn armor_id(&self) -> Self::Id { self.id() }
}
#[cfg(feature = "armor")]
crate::util::strict_armor::impl_ascii_armor!(SymbolicSys);

#[cfg(test)]
mod test {
    use super::*;
    use crate::stl::{std_stl, strict_types_stl};
    use crate::{StrictDeserialize, StrictSerialize, SystemBuilder};

    #[test]
    fn indexed_symbol_lookup_survives_strict_and_serde_roundtrips() {
        let sys = SystemBuilder::new()
            .import(strict_types_stl())
            .unwrap()
            .import(std_stl())
            .unwrap()
            .finalize()
            .unwrap();
        let dep_id = *sys.resolve("StrictTypes.Dependency").unwrap();
        assert_eq!(
            sys.lookup(dep_id),
            Some(&TypeFqn::from("StrictTypes.Dependency"))
        );
        assert_eq!(sys.as_types().find(dep_id), sys.get(dep_id));

        let raw = sys.to_strict_serialized().unwrap();
        let decoded = SymbolicSys::from_strict_serialized(raw).unwrap();
        assert_eq!(decoded.resolve("StrictTypes.Dependency"), Some(&dep_id));
        assert_eq!(
            decoded.lookup(dep_id),
            Some(&TypeFqn::from("StrictTypes.Dependency"))
        );

        #[cfg(feature = "serde")]
        {
            let json = serde_json::to_string(&sys).unwrap();
            let from_json: SymbolicSys = serde_json::from_str(&json).unwrap();
            assert_eq!(from_json.resolve("StrictTypes.Dependency"), Some(&dep_id));
            assert_eq!(
                from_json.lookup(dep_id),
                Some(&TypeFqn::from("StrictTypes.Dependency"))
            );
        }

        // Index<&'static str>, Display for Symbols & SymbolicSys, SymbolicSys::new, and validate()
        use alloc::string::ToString as _;
        assert_eq!(sys.as_symbols()["StrictTypes.Dependency"], dep_id);
        let sym_disp = sys.as_symbols().to_string();
        assert!(sym_disp.contains("StrictTypes.Dependency =>"));
        let sys_disp = sys.to_string();
        assert!(sys_disp.contains("typesys --"));

        let mut dup_syms = sys.as_symbols().clone();
        assert!(matches!(
            dup_syms.update_unchecked(dep_id, Some(TypeFqn::from("StrictTypes.Dependency"))),
            Err(translate::Error::RepeatedType { .. })
        ));

        // Inject dangling symbol + duplicate FQN across two distinct SemIds and check validate()
        let ghost_id = SemId::from_byte_array([0xDD; 32]);
        let mut custom_set = sys.as_symbols().symbols.clone();
        custom_set
            .push(TypeSymbol::with(
                ghost_id,
                TypeFqn::from("StrictTypes.Dependency"),
            ))
            .unwrap();
        let bad_symbols = Symbols::from_parts(sys.as_symbols().libs.clone(), custom_set);
        let mut bad_types = sys.clone().into_type_system();
        bad_types
            .insert_unchecked(
                SemId::from_byte_array([0xCC; 32]),
                Ty::tuple(fields!(SemId::from_byte_array([0xBB; 32]))),
            )
            .unwrap();
        let bad_sys = SymbolicSys::new(bad_types, bad_symbols);
        let errs = bad_sys.validate().unwrap_err();
        assert!(
            errs.iter()
                .any(|e| matches!(e, translate::Error::UnknownType(id) if *id == ghost_id))
        );
        assert!(
            errs.iter()
                .any(|e| matches!(e, translate::Error::RepeatedType { .. }))
        );
        assert!(
            errs.iter()
                .any(|e| matches!(e, translate::Error::InnerTypeAbsent { .. }))
        );
    }

    #[test]
    #[should_panic(expected = "is absent in the type system")]
    fn symbols_index_missing_panics() {
        let sys = SystemBuilder::new()
            .import(std_stl())
            .unwrap()
            .finalize()
            .unwrap();
        let _ = sys.as_symbols()["Std.NonExistent"];
    }
}
