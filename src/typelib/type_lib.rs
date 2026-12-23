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

//! Compiled [`TypeLib`] data structures, bounded inline subtype references ([`LibRef`],
//! [`InlineRef`], [`InlineRef1`], [`InlineRef2`]), and external library [`Dependency`] records.

use alloc::collections::BTreeSet;
use core::fmt::{self, Display, Formatter};

use amplify::confined::{NonEmptyOrdMap, TinyOrdSet};
use baid64::DisplayBaid64;

use crate::ast::SemCommit;
use crate::typelib::ExternTypes;
use crate::typelib::compile::CompileError;
use crate::typelib::id::TypeLibId;
use crate::{LibName, STRICT_TYPES_LIB, SemId, StrictDumb, Ty, TypeName, TypeRef};

/// Marker trait for bounded subtype reference levels within a compiled [`TypeLib`] AST.
pub trait LibSubref: TypeRef + SemCommit {}
impl LibSubref for LibRef {}
impl LibSubref for InlineRef {}
impl LibSubref for InlineRef1 {}
impl LibSubref for InlineRef2 {}

/// Reference to a named type exported by an external [`TypeLib`] dependency.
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
    /// Cryptographic identifier of the external library providing the type.
    pub lib_id: TypeLibId,
    /// Semantic identifier of the referenced type within that library.
    pub sem_id: SemId,
}

impl ExternRef {
    /// Constructs an [`ExternRef`] from `lib_id` and `sem_id`.
    pub fn with(lib_id: TypeLibId, sem_id: SemId) -> ExternRef { ExternRef { lib_id, sem_id } }
}

/// First-level nested subtype reference inside an inline [`LibRef::Inline`] type.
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
    /// Anonymous embedded subtype nested one level deeper ([`InlineRef1`]).
    #[from]
    Inline(Ty<InlineRef1>),
    /// Named type defined in the current [`TypeLib`], referenced by [`SemId`].
    Named(SemId),
    /// Named type imported from an external [`TypeLib`] dependency.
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

/// Second-level nested subtype reference inside an [`InlineRef::Inline`] type.
#[derive(Clone, Eq, PartialEq, Debug, From)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = order, dumb = { InlineRef1::Inline(Ty::strict_dumb()) }, crate)]
#[cfg_attr(
    feature = "serde",
    derive(Serialize, Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum InlineRef1 {
    /// Anonymous embedded leaf subtype ([`InlineRef2`]).
    #[from]
    Inline(Ty<InlineRef2>),
    /// Named type defined in the current [`TypeLib`], referenced by [`SemId`].
    Named(SemId),
    /// Named type imported from an external [`TypeLib`] dependency.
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

/// Terminal (third-level) subtype reference inside an [`InlineRef1::Inline`] type, prohibiting
/// further anonymous inline nesting.
#[derive(Clone, Eq, PartialEq, Debug, From)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = order, dumb = { InlineRef2::Named(SemId::strict_dumb()) }, crate)]
#[cfg_attr(
    feature = "serde",
    derive(Serialize, Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum InlineRef2 {
    /// Named type defined in the current [`TypeLib`], referenced by [`SemId`].
    #[from]
    Named(SemId),
    /// Named type imported from an external [`TypeLib`] dependency.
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

/// Top-level subtype reference inside a named [`TypeLib`] type definition.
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
    /// Anonymous inline subtype expression ([`InlineRef`]).
    #[from]
    Inline(Ty<InlineRef>),
    /// Named type defined in the current [`TypeLib`], referenced by [`SemId`].
    Named(SemId),
    /// Named type imported from an external [`TypeLib`] dependency.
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

/// External [`TypeLib`] dependency descriptor pairing its [`TypeLibId`] commitment and [`LibName`].
#[derive(Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Dependency {
    /// Cryptographic [`TypeLibId`] of the imported library.
    pub id: TypeLibId,
    /// Symbolic [`LibName`] of the imported library.
    pub name: LibName,
}

impl Dependency {
    /// Constructs a [`Dependency`] from `id` and `name`.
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

/// Confined non-empty map (`1..=65_535`) of [`TypeName`]s to compiled [`Ty<LibRef>`] definitions.
pub type TypeMap = NonEmptyOrdMap<TypeName, Ty<LibRef>, { u16::MAX as usize }>;

/// Compiled strict type library containing named type definitions resolved to [`SemId`] commitments
/// and bounded inline subtypes.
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
    /// Symbolic name of this type library.
    pub name: LibName,
    /// Set of external library [`Dependency`] commitments imported by this library.
    pub dependencies: TinyOrdSet<Dependency>,
    /// Index of external types (`LibName -> SemId -> TypeName`) referenced from `dependencies`.
    pub extern_types: ExternTypes,
    /// Non-empty map of exported [`TypeName`]s to their compiled [`Ty<LibRef>`] ASTs.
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
    /// Returns a [`Dependency`] record (`(self.id(), self.name)`) representing this library.
    pub fn to_dependency(&self) -> Dependency { Dependency::with(self.id(), self.name.clone()) }

    /// Returns a [`Dependency`] record paired with the set of [`SemId`]s exported by this library,
    /// suitable for passing to [`LibBuilder::with`](crate::LibBuilder::with).
    pub fn to_dependency_types(&self) -> (Dependency, BTreeSet<SemId>) {
        let dependency = Dependency::with(self.id(), self.name.clone());
        let types = self
            .types
            .iter()
            .map(|(name, ty)| ty.sem_id_named(name))
            .collect();
        (dependency, types)
    }

    /// Registers an external [`Dependency`] in this library, rejecting duplicate library IDs or
    /// names.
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

    /// Inserts a compiled named type `(name, ty)` into this library, rejecting duplicate
    /// [`TypeName`]s.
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

    #[test]
    fn inline_refs_type_ref_display_and_typelib_populate() {
        use alloc::string::ToString as _;

        let ext = ExternRef::with(TypeLibId::from_byte_array([9u8; 32]), SemId::U8);
        assert!(ext.to_string().contains('.'));

        // InlineRef2
        let ir2_named = InlineRef2::Named(SemId::UNIT);
        let ir2_ext = InlineRef2::Extern(ext.clone());
        assert!(!ir2_named.is_compound());
        assert!(!ir2_named.is_byte());
        assert!(!ir2_named.is_unicode_char());
        assert_eq!(ir2_named.to_string(), SemId::UNIT.to_string());
        assert_eq!(ir2_ext.to_string(), ext.to_string());

        // InlineRef1
        let ir1_inline_byte = InlineRef1::Inline(Ty::BYTE);
        let ir1_inline_uni = InlineRef1::Inline(Ty::UNICODE);
        let ir1_inline_comp = InlineRef1::Inline(Ty::tuple(fields!(ir2_named.clone(), ir2_ext)));
        let ir1_named = InlineRef1::Named(SemId::UNIT);
        let ir1_ext = InlineRef1::Extern(ext.clone());
        assert!(ir1_inline_byte.is_byte());
        assert!(ir1_inline_uni.is_unicode_char());
        assert!(ir1_inline_comp.is_compound());
        assert!(!ir1_named.is_compound());
        assert!(!ir1_named.is_byte());
        assert!(!ir1_named.is_unicode_char());
        assert_eq!(ir1_named.to_string(), SemId::UNIT.to_string());
        assert_eq!(ir1_ext.to_string(), ext.to_string());
        assert!(!ir1_inline_comp.to_string().is_empty());

        // InlineRef
        let ir_inline_byte = InlineRef::Inline(Ty::BYTE);
        let ir_inline_uni = InlineRef::Inline(Ty::UNICODE);
        let ir_inline_comp =
            InlineRef::Inline(Ty::tuple(fields!(ir1_named.clone(), ir1_ext.clone())));
        let ir_named = InlineRef::Named(SemId::UNIT);
        let ir_ext = InlineRef::Extern(ext.clone());
        assert!(ir_inline_byte.is_byte());
        assert!(ir_inline_uni.is_unicode_char());
        assert!(ir_inline_comp.is_compound());
        assert!(!ir_named.is_compound());
        assert!(!ir_named.is_byte());
        assert!(!ir_named.is_unicode_char());
        assert_eq!(ir_named.to_string(), SemId::UNIT.to_string());
        assert_eq!(ir_ext.to_string(), ext.to_string());
        assert!(!ir_inline_comp.to_string().is_empty());

        // LibRef
        let lr_inline_byte = LibRef::Inline(Ty::BYTE);
        let lr_inline_uni = LibRef::Inline(Ty::UNICODE);
        let lr_inline_comp = LibRef::Inline(Ty::tuple(fields!(ir_named.clone(), ir_ext.clone())));
        let lr_named = LibRef::Named(SemId::UNIT);
        let lr_ext = LibRef::Extern(ext);
        assert!(lr_inline_byte.is_byte());
        assert!(lr_inline_uni.is_unicode_char());
        assert!(lr_inline_comp.is_compound());
        assert!(!lr_named.is_compound());
        assert!(!lr_named.is_byte());
        assert!(!lr_named.is_unicode_char());
        assert_eq!(lr_named.to_string(), SemId::UNIT.to_string());
        assert!(!lr_ext.to_string().is_empty());
        assert!(!lr_inline_comp.to_string().is_empty());

        // TypeLib::strict_dumb and populate
        let mut dumb = TypeLib::strict_dumb();
        assert!(dumb.populate(tn!("FreshType"), Ty::UNIT).is_ok());
        assert_eq!(
            dumb.populate(tn!("FreshType"), Ty::U8),
            Err(CompileError::DuplicateName(tn!("FreshType")))
        );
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
