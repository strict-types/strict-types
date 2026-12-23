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

//! Embedded lib is a set of compiled type libraries having no external
//! dependencies

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use core::fmt::{self, Display, Formatter};
use core::ops::Index;

use amplify::confined::{self, Confined, MediumOrdMap};
use amplify::num::u24;

use crate::ast::UnnamedFields;
use crate::{LibName, STRICT_TYPES_LIB, SemId, Sizing, Ty, TypeName};

/// Error returned when a [`SemId`] is absent from a [`TypeSystem`].
#[derive(
    Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Display, Error
)]
#[display("type with id `{0}` is not a part of the type system.")]
pub struct UnknownType(SemId);

/// Fully qualified symbolic type name (`LibName.TypeName`).
#[derive(Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Display)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
#[display("{lib}.{name}")]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct TypeFqn {
    /// Library defining the type.
    pub lib: LibName,
    /// Strict name of the type within `lib`.
    pub name: TypeName,
}

impl TypeFqn {
    /// Constructs a [`TypeFqn`] from `lib` and `name`.
    pub fn with(lib: impl Into<LibName>, name: impl Into<TypeName>) -> TypeFqn {
        TypeFqn {
            lib: lib.into(),
            name: name.into(),
        }
    }
}

impl From<&'static str> for TypeFqn {
    fn from(value: &'static str) -> Self {
        let Some((lib, name)) = value.split_once('.') else {
            panic!("invalid fully qualified type name `{value}`");
        };
        TypeFqn {
            lib: LibName::from(lib),
            name: TypeName::from(name),
        }
    }
}

/// Type identifier specifying either a [`SemId`] commitment or a symbolic [`TypeFqn`]
/// (`LibName.TypeName`).
#[derive(Clone, Eq, PartialEq, Hash, Debug, From, Display)]
#[display(inner)]
pub enum TypeSpec {
    /// Direct cryptographic [`SemId`] commitment.
    #[from]
    SemId(SemId),

    /// Symbolic fully qualified type name (`LibName.TypeName`).
    #[from]
    #[from(&'static str)]
    Fqn(TypeFqn),
}

/// Type coupled with symbolic information.
#[derive(Clone, Eq, PartialEq, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct SymTy {
    /// Type origin providing information from which library and under which name the type is
    /// originating from. The origin information may be empty for the unnamed types.
    pub orig: Option<TypeFqn>,
    /// Type definition, potentially referencing other types via semantic type id.
    pub ty: Ty<SemId>,
}

impl SymTy {
    /// Constructs a named [`SymTy`] originating from `lib_name.ty_name`.
    pub fn named(lib_name: LibName, ty_name: TypeName, ty: Ty<SemId>) -> SymTy {
        Self::with(Some(TypeFqn::with(lib_name, ty_name)), ty)
    }

    /// Constructs an anonymous [`SymTy`] without symbolic origin metadata.
    pub fn unnamed(ty: Ty<SemId>) -> SymTy { Self::with(None::<TypeFqn>, ty) }

    /// Constructs a [`SymTy`] from optional `orig` metadata and `ty`.
    pub fn with(orig: Option<impl Into<TypeFqn>>, ty: Ty<SemId>) -> SymTy {
        SymTy {
            orig: orig.map(|o| o.into()),
            ty,
        }
    }
}

/// Type system represents a set of strict types assembled from multiple
/// libraries. It is designed to provide all necessary type information to
/// analyze a type with all types it depends onto.
///
/// # Type guarantees
///
/// - Total number of types do not exceed 2^24-1;
/// - Strict-serialized size is less than 2^24 bytes;
/// - A type with the same semantic id can't appear in more than 256 libraries;
/// - Type system is complete (i.e. no type references a type which is not a part of the system).
#[derive(Wrapper, Clone, Eq, PartialEq, Debug, Default, From)]
#[wrapper(Deref)]
#[derive(
    StrictType,
    StrictEncode,
    StrictDecode,
    StrictSerialize,
    StrictDeserialize
)]
#[strict_type(lib = STRICT_TYPES_LIB, max_len = confined::U24MAX, crate)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct TypeSystem(MediumOrdMap<SemId, Ty<SemId>>);

impl TypeSystem {
    /// Constructs an empty [`TypeSystem`].
    pub fn new() -> Self { Self::default() }

    /// Returns the number of [`SemId`] entries in this type system as a 24-bit integer.
    pub fn count_types(&self) -> u24 { self.0.len_u24() }

    pub(super) fn insert_unchecked(
        &mut self,
        sem_id: SemId,
        ty: Ty<SemId>,
    ) -> Result<bool, confined::Error> {
        self.0.insert(sem_id, ty).map(|r| r.is_some())
    }

    /// Looks up the [`Ty<SemId>`] definition for `sem_id`.
    pub fn get(&self, sem_id: SemId) -> Option<&Ty<SemId>> { self.0.get(&sem_id) }

    /// Alias for [`Self::get`], looking up the [`Ty<SemId>`] definition for `sem_id`.
    #[inline]
    pub fn find(&self, sem_id: SemId) -> Option<&Ty<SemId>> { self.get(sem_id) }

    /// Verifies referential completeness, ensuring every child [`SemId`] referenced by any type in
    /// the system is also present in the system.
    pub fn validate(&self) -> Result<(), Vec<super::Error>> {
        let mut errors = Vec::new();
        for (sem_id, ty) in &self.0 {
            for (inner_id, _) in ty.type_refs() {
                if !self.0.contains_key(inner_id) {
                    errors.push(super::Error::InnerTypeAbsent {
                        unknown: *inner_id,
                        known: *sem_id,
                    });
                }
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// Merges all type definitions from `other` into `self`.
    pub fn extend(&mut self, other: Self) -> Result<(), confined::Error> { self.0.extend(other.0) }

    /// Extracts a minimal self-contained [`TypeSystem`] containing `ids` and all types
    /// transitively referenced by them.
    pub fn extract(&self, ids: impl IntoIterator<Item = SemId>) -> Result<Self, UnknownType> {
        let mut ids = ids.into_iter().collect::<BTreeSet<_>>();
        let mut found = BTreeSet::new();
        let mut extract = BTreeMap::<SemId, Ty<SemId>>::new();

        while let Some(id) = ids.pop_first() {
            let ty = self.get(id).ok_or(UnknownType(id))?.clone();
            found.insert(id);
            ids.extend(
                ty.iter()
                    .filter(|(id, _)| !found.contains(*id))
                    .map(|(id, _)| *id),
            );
            extract.insert(id, ty);
        }

        Ok(Self(Confined::from_checked(extract)))
    }

    /// Inspects the second field of a 2-tuple restricted-ASCII string (`(FirstChar, [RestChar])`)
    /// and returns `(rest_charset_sem_id, total_string_sizing)` if it is a `Ty::List`.
    pub fn rstring_sizing(
        &self,
        fields: &UnnamedFields<SemId>,
    ) -> Result<Option<(SemId, Sizing)>, UnknownType> {
        let rest = fields[1];
        let rest = self.get(rest).ok_or(UnknownType(rest))?;
        if let Ty::List(rest, sizing) = rest {
            let mut sizing = *sizing;
            sizing.min = sizing.min.saturating_add(1);
            sizing.max = sizing.max.saturating_add(1);
            return Ok(Some((*rest, sizing)));
        }
        Ok(None)
    }

    /// Returns `true` if `fields` represents a 2-tuple restricted-ASCII string (`(FirstChar,
    /// [RestChar])`) whose first and rest elements are both ASCII character enums.
    pub fn is_rstring(&self, fields: &UnnamedFields<SemId>) -> Result<bool, UnknownType> {
        if fields.len() != 2 {
            return Ok(false);
        }
        let first = fields[0];
        let Some((rest, _)) = self.rstring_sizing(fields)? else {
            return Ok(false);
        };

        Ok(self.get(first).ok_or(UnknownType(first))?.is_char_enum()
            && self.get(rest).ok_or(UnknownType(rest))?.is_char_enum())
    }
}

impl Index<SemId> for TypeSystem {
    type Output = Ty<SemId>;

    fn index(&self, index: SemId) -> &Self::Output {
        self.get(index).unwrap_or_else(|| {
            panic!("type with semantic id {index} is not a part of the type system")
        })
    }
}

impl Display for TypeSystem {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        writeln!(f, "typesys -- {}", self.id())?;
        writeln!(f)?;
        for (id, ty) in &self.0 {
            writeln!(f, "data {id:-}: {ty:-}")?;
        }
        Ok(())
    }
}

#[cfg(feature = "armor")]
impl crate::StrictArmor for TypeSystem {
    type Id = crate::TypeSysId;
    const PLATE_TITLE: &'static str = "STRICT TYPE SYSTEM";

    fn armor_id(&self) -> Self::Id { self.id() }
}
#[cfg(feature = "armor")]
crate::util::strict_armor::impl_ascii_armor!(TypeSystem);

#[cfg(test)]
mod test {
    use alloc::string::ToString as _;

    use super::*;
    use crate::SystemBuilder;
    use crate::stl::{std_stl, strict_types_stl};

    #[test]
    fn type_fqn_spec_extract_rstring_index_and_display() {
        let fqn = TypeFqn::from("StrictTypes.Ident");
        assert_eq!(fqn.to_string(), "StrictTypes.Ident");
        let spec_fqn = TypeSpec::from("StrictTypes.Ident");
        assert_eq!(spec_fqn.to_string(), "StrictTypes.Ident");
        let spec_id = TypeSpec::from(SemId::UNIT);
        assert_eq!(spec_id.to_string(), SemId::UNIT.to_string());

        let sys = SystemBuilder::new()
            .import(strict_types_stl())
            .unwrap()
            .import(std_stl())
            .unwrap()
            .finalize()
            .unwrap();
        let ident_id = *sys.resolve("StrictTypes.Ident").unwrap();
        let ts = sys.into_type_system();

        // Index<SemId> and Display for TypeSystem
        let ident_ty = &ts[ident_id];
        assert!(ident_ty.is_newtype());
        let ts_disp = ts.to_string();
        assert!(ts_disp.contains("typesys --"));

        // `Ident` wraps an unnamed 2-tuple `(AlphaUnderscore, [AlphaNumUnderscore ^ ..0x63])`
        let Ty::Tuple(wrapper_fields) = ident_ty else {
            panic!("Ident must be a newtype tuple");
        };
        assert!(!ts.is_rstring(wrapper_fields).unwrap());
        let inner_rstr_ty = &ts[wrapper_fields[0]];
        let Ty::Tuple(rstr_fields) = inner_rstr_ty else {
            panic!("Ident inner type must be a 2-tuple RStr");
        };
        assert!(ts.is_rstring(rstr_fields).unwrap());
        let (_, sizing) = ts.rstring_sizing(rstr_fields).unwrap().unwrap();
        assert_eq!(sizing, Sizing::new(1, 100));

        // 2-tuple whose second element is NOT a Ty::List returns Ok(None) / Ok(false)
        let non_list_fields: UnnamedFields<SemId> = fields!(ident_id, ident_id);
        assert_eq!(ts.rstring_sizing(&non_list_fields).unwrap(), None);
        assert!(!ts.is_rstring(&non_list_fields).unwrap());

        // Missing SemId in rstring_sizing / extract returns Err(UnknownType)
        let missing = SemId::from_byte_array([0xFE; 32]);
        let missing_fields: UnnamedFields<SemId> = fields!(ident_id, missing);
        assert!(ts.is_rstring(&missing_fields).is_err());
        let err = ts.extract([missing]).unwrap_err();
        assert!(err.to_string().contains(&missing.to_string()));

        // TypeSystem::extend
        let mut sub_a = ts.extract([ident_id]).unwrap();
        let count_before = sub_a.count_types();
        sub_a.extend(ts.clone()).unwrap();
        assert!(sub_a.count_types() > count_before);
    }

    #[test]
    #[should_panic(expected = "invalid fully qualified type name")]
    fn type_fqn_without_dot_panics() { let _ = TypeFqn::from("InvalidNoDot"); }

    #[test]
    #[should_panic(expected = "is not a part of the type system")]
    fn type_system_index_missing_panics() {
        let ts = TypeSystem::new();
        let _ = &ts[SemId::UNIT];
    }
}
