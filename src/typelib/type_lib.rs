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

use alloc::collections::BTreeSet;
use core::fmt::{self, Display, Formatter};

use amplify::confined::{NonEmptyOrdMap, TinyOrdSet};
use baid64::DisplayBaid64;

use crate::ast::SemCommit;
use crate::typelib::ExternTypes;
use crate::typelib::compile::CompileError;
use crate::typelib::id::TypeLibId;
use crate::{LibName, STRICT_TYPES_LIB, SemId, StrictDumb, Ty, TypeName, TypeRef};

pub trait LibSubref: TypeRef + SemCommit {}
impl LibSubref for LibRef {}
impl LibSubref for InlineRef {}
impl LibSubref for InlineRef1 {}
impl LibSubref for InlineRef2 {}

#[derive(Clone, Eq, PartialEq, Debug, Display)]
#[derive(StrictType, StrictDumb, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
#[display("{lib_id}.{sem_id}")]
#[cfg_attr(
    feature = "serde",
    derive(Serialize, Deserialize),
    serde(rename_all = "camelCase")
)]
pub struct ExternRef {
    pub lib_id: TypeLibId,
    pub sem_id: SemId,
}

impl ExternRef {
    pub fn with(lib_id: TypeLibId, sem_id: SemId) -> ExternRef { ExternRef { lib_id, sem_id } }
}

#[derive(Clone, Eq, PartialEq, Debug, From)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = order, dumb = { InlineRef::Inline(Ty::strict_dumb()) }, crate)]
#[cfg_attr(
    feature = "serde",
    derive(Serialize, Deserialize),
    serde(rename_all = "camelCase")
)]
#[allow(clippy::large_enum_variant)]
pub enum InlineRef {
    #[from]
    Inline(Ty<InlineRef1>),
    Named(SemId),
    Extern(ExternRef),
}

impl TypeRef for InlineRef {
    fn is_compound(&self) -> bool {
        match self {
            InlineRef::Inline(ty) => ty.is_compound(),
            _ => false,
        }
    }
    fn is_byte(&self) -> bool {
        match self {
            InlineRef::Inline(ty) => ty.is_byte(),
            _ => false,
        }
    }
    fn is_unicode_char(&self) -> bool {
        match self {
            InlineRef::Inline(ty) => ty.is_unicode_char(),
            _ => false,
        }
    }
}

impl Display for InlineRef {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            InlineRef::Named(sem_id) => write!(f, "{sem_id}"),
            InlineRef::Extern(ext) => Display::fmt(ext, f),
            InlineRef::Inline(ty) => Display::fmt(ty, f),
        }
    }
}

#[derive(Clone, Eq, PartialEq, Debug, From)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = order, dumb = { InlineRef1::Inline(Ty::strict_dumb()) }, crate)]
#[cfg_attr(
    feature = "serde",
    derive(Serialize, Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum InlineRef1 {
    #[from]
    Inline(Ty<InlineRef2>),
    Named(SemId),
    Extern(ExternRef),
}

impl TypeRef for InlineRef1 {
    fn is_compound(&self) -> bool {
        match self {
            InlineRef1::Inline(ty) => ty.is_compound(),
            _ => false,
        }
    }
    fn is_byte(&self) -> bool {
        match self {
            InlineRef1::Inline(ty) => ty.is_byte(),
            _ => false,
        }
    }
    fn is_unicode_char(&self) -> bool {
        match self {
            InlineRef1::Inline(ty) => ty.is_unicode_char(),
            _ => false,
        }
    }
}

impl Display for InlineRef1 {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            InlineRef1::Named(sem_id) => write!(f, "{sem_id}"),
            InlineRef1::Extern(ext) => Display::fmt(ext, f),
            InlineRef1::Inline(ty) => Display::fmt(ty, f),
        }
    }
}

#[derive(Clone, Eq, PartialEq, Debug, From)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = order, dumb = { InlineRef2::Named(SemId::strict_dumb()) }, crate)]
#[cfg_attr(
    feature = "serde",
    derive(Serialize, Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum InlineRef2 {
    #[from]
    Named(SemId),
    #[from]
    Extern(ExternRef),
}

impl TypeRef for InlineRef2 {
    fn is_compound(&self) -> bool { false }
    fn is_byte(&self) -> bool { false }
    fn is_unicode_char(&self) -> bool { false }
}

impl Display for InlineRef2 {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            InlineRef2::Named(sem_id) => write!(f, "{sem_id}"),
            InlineRef2::Extern(ext) => Display::fmt(ext, f),
        }
    }
}

#[derive(Clone, Eq, PartialEq, Debug, From)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = order, dumb = { LibRef::Inline(Ty::strict_dumb()) }, crate)]
#[cfg_attr(
    feature = "serde",
    derive(Serialize, Deserialize),
    serde(rename_all = "camelCase")
)]
#[allow(clippy::large_enum_variant)]
pub enum LibRef {
    #[from]
    Inline(Ty<InlineRef>),
    Named(SemId),
    Extern(ExternRef),
}

impl TypeRef for LibRef {
    fn is_compound(&self) -> bool {
        match self {
            LibRef::Inline(ty) => ty.is_compound(),
            _ => false,
        }
    }
    fn is_byte(&self) -> bool {
        match self {
            LibRef::Inline(ty) => ty.is_byte(),
            _ => false,
        }
    }
    fn is_unicode_char(&self) -> bool {
        match self {
            LibRef::Inline(ty) => ty.is_unicode_char(),
            _ => false,
        }
    }
}

impl Display for LibRef {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            LibRef::Named(sem_id) => Display::fmt(sem_id, f),
            LibRef::Inline(ty) => Display::fmt(ty, f),
            LibRef::Extern(ext) => Display::fmt(ext, f),
        }
    }
}

#[derive(Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Dependency {
    pub id: TypeLibId,
    pub name: LibName,
}

impl Dependency {
    pub fn with(id: TypeLibId, name: LibName) -> Self { Dependency { id, name } }
}

impl From<&TypeLib> for Dependency {
    fn from(lib: &TypeLib) -> Self {
        Dependency {
            id: lib.id(),
            name: lib.name.clone(),
        }
    }
}

impl Display for Dependency {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.name, self.id.to_baid64_mnemonic())
    }
}

pub type TypeMap = NonEmptyOrdMap<TypeName, Ty<LibRef>, { u16::MAX as usize }>;

#[derive(Clone, Eq, PartialEq, Debug)]
#[derive(
    StrictType,
    StrictEncode,
    StrictDecode,
    StrictSerialize,
    StrictDeserialize
)]
#[strict_type(lib = STRICT_TYPES_LIB, max_len = amplify::confined::U24MAX, crate)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct TypeLib {
    pub name: LibName,
    pub dependencies: TinyOrdSet<Dependency>,
    pub extern_types: ExternTypes,
    pub types: TypeMap,
}

impl StrictDumb for TypeLib {
    fn strict_dumb() -> Self {
        TypeLib {
            name: LibName::strict_dumb(),
            dependencies: default!(),
            extern_types: default!(),
            types: TypeMap::with_key_value(tn!("DumbType"), Ty::strict_dumb()),
        }
    }
}

impl TypeLib {
    pub fn to_dependency(&self) -> Dependency { Dependency::with(self.id(), self.name.clone()) }

    pub fn to_dependency_types(&self) -> (Dependency, BTreeSet<SemId>) {
        let dependency = Dependency::with(self.id(), self.name.clone());
        let types = self
            .types
            .iter()
            .map(|(name, ty)| ty.sem_id_named(name))
            .collect();
        (dependency, types)
    }

    pub fn import(&mut self, dependency: Dependency) -> Result<(), CompileError> {
        if self
            .dependencies
            .iter()
            .any(|dep| dep.id == dependency.id || dep.name == dependency.name)
        {
            return Err(CompileError::DuplicatedDependency(dependency));
        }
        self.dependencies
            .push(dependency)
            .map_err(|_| CompileError::TooManyDependencies)?;
        Ok(())
    }

    pub fn populate(&mut self, name: TypeName, ty: Ty<LibRef>) -> Result<(), CompileError> {
        if self.types.contains_key(&name) {
            return Err(CompileError::DuplicateName(name));
        }
        self.types
            .insert(name, ty)
            .map_err(|_| CompileError::TooManyTypes)?;
        Ok(())
    }

    // TODO: Check that all dependencies are used
}

#[cfg(test)]
mod test {
    use alloc::collections::BTreeSet;
    use core::cmp::Ordering;
    use core::hash::{Hash, Hasher};

    use super::*;
    use crate::stl::std_stl;

    #[derive(Default)]
    struct TestHasher(u64);

    impl Hasher for TestHasher {
        fn finish(&self) -> u64 { self.0 }
        fn write(&mut self, bytes: &[u8]) {
            for &b in bytes {
                self.0 = self.0.wrapping_mul(0x0100_0000_01b3) ^ u64::from(b);
            }
        }
    }

    fn hash_of(dep: &Dependency) -> u64 {
        let mut hasher = TestHasher(0xcbf2_9ce4_8422_2325);
        dep.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn dependency_eq_ord_hash_consistency_and_import_conflict() {
        let id1 = TypeLibId::from_byte_array([1u8; 32]);
        let id2 = TypeLibId::from_byte_array([2u8; 32]);
        let d_a1 = Dependency::with(id1, libname!("Alpha"));
        let d_a2 = Dependency::with(id2, libname!("Alpha"));
        let d_b2 = Dependency::with(id2, libname!("Beta"));

        // Transitivity: d_a1 != d_a2 and d_a2 != d_b2 (previously both were `==` while d_a1 !=
        // d_b2)
        assert_ne!(d_a1, d_a2);
        assert_ne!(d_a2, d_b2);
        assert_ne!(d_a1, d_b2);
        assert_eq!(d_a1, d_a1.clone());
        assert_eq!(hash_of(&d_a1), hash_of(&d_a1.clone()));
        assert_eq!(d_a1.cmp(&d_a1.clone()), Ordering::Equal);
        assert_ne!(d_a1.cmp(&d_a2), Ordering::Equal);
        assert_ne!(d_a2.cmp(&d_b2), Ordering::Equal);

        let mut bset = BTreeSet::new();
        assert!(bset.insert(d_a1.clone()));
        assert!(bset.insert(d_a2.clone()));
        assert!(bset.insert(d_b2.clone()));
        assert_eq!(bset.len(), 3);

        assert_ne!(hash_of(&d_a1), hash_of(&d_a2));
        assert_ne!(hash_of(&d_a2), hash_of(&d_b2));

        // TypeLib::import rejects duplicate dependency ID and duplicate dependency LibName
        let mut lib = std_stl();
        lib.import(d_a1.clone()).unwrap();
        assert!(matches!(
            lib.import(d_a1),
            Err(CompileError::DuplicatedDependency(_))
        ));
        assert!(matches!(
            lib.import(d_a2),
            Err(CompileError::DuplicatedDependency(_))
        ));
        assert!(matches!(
            lib.import(Dependency::with(id1, libname!("Gamma"))),
            Err(CompileError::DuplicatedDependency(_))
        ));

        // SystemBuilder::import is idempotent for identical lib and rejects conflicting LibName
        let std = std_stl();
        let builder = crate::SystemBuilder::new()
            .import(std.clone())
            .unwrap()
            .import(std)
            .unwrap();
        let mut modified_std = std_stl();
        modified_std.import(d_b2).unwrap();
        assert!(matches!(
            builder.import(modified_std),
            Err(crate::typesys::Error::DuplicatedDependency { .. })
        ));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn symbol_ref_serde_camel_case() {
        let sym = crate::SymbolRef::with(
            libname!("Std"),
            tn!("Bool"),
            TypeLibId::from_byte_array([3u8; 32]),
            SemId::unit(),
        );
        let json = serde_json::to_string(&sym).unwrap();
        assert!(json.contains("\"libName\""));
        assert!(json.contains("\"tyName\""));
        assert!(json.contains("\"libId\""));
        assert!(json.contains("\"semId\""));
        let roundtrip: crate::SymbolRef = serde_json::from_str(&json).unwrap();
        assert_eq!(roundtrip, sym);
    }
}
