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

//! Symbolic type libraries ([`SymbolicLib`]), symbolic type references ([`SymbolRef`],
//! [`TranspileRef`]), and two-way conversion with compiled [`TypeLib`]s.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use core::fmt::{self, Display, Formatter};

use amplify::confined::{Confined, NonEmptyOrdMap, SmallOrdMap, TinyOrdMap, TinyOrdSet};
use sha2::Digest;

use super::{LibBuilder, SymbolContext};
use crate::ast::{PrimitiveRef, SEM_ID_TAG_MID, SemCommit};
use crate::typelib::{CompileError, ExternRef, NestedContext, SymbolError, TypeIndex, TypeMap};
use crate::{
    CommitConsume, DecodeError, Dependency, IoError, LIB_EMBEDDED, LibName, LibRef, ReadRaw,
    STRICT_TYPES_LIB, SemId, StrictDecode, StrictDumb, StrictEncode, Translate, Ty, TypeLib,
    TypeLibId, TypeName, TypeRef, WriteRaw,
};

/// Map of external library names to the `SemId -> TypeName` table of types imported from each
/// dependency.
pub type ExternTypes = TinyOrdMap<LibName, SmallOrdMap<SemId, TypeName>>;

/// Symbolic strict type library preserving human-readable [`TypeName`] and [`SymbolRef`]
/// references prior to (or reconstructed from) [`TypeLib`] compilation.
#[derive(Getters, Clone, Eq, PartialEq, Debug)]
#[derive(
    StrictType,
    StrictEncode,
    StrictDecode,
    StrictSerialize,
    StrictDeserialize
)]
#[strict_type(lib = STRICT_TYPES_LIB, max_len = amplify::confined::U24MAX, crate)]
#[cfg_attr(
    feature = "serde",
    derive(Serialize, Deserialize),
    serde(rename_all = "camelCase")
)]
pub struct SymbolicLib {
    /// Symbolic name of this library.
    name: LibName,
    /// Set of external library [`Dependency`] records used by this library.
    dependencies: TinyOrdSet<Dependency>,
    /// External types imported per dependency library.
    extern_types: ExternTypes,
    /// Exported [`TypeName`] definitions referencing subtypes via [`TranspileRef`].
    types: NonEmptyOrdMap<TypeName, Ty<TranspileRef>>,
}

impl SymbolicLib {
    pub(super) fn with(
        name: LibName,
        dependencies: TinyOrdSet<Dependency>,
        extern_types: ExternTypes,
        types: NonEmptyOrdMap<TypeName, Ty<TranspileRef>>,
    ) -> Self {
        Self {
            name,
            dependencies,
            extern_types,
            types,
        }
    }
}

impl StrictDumb for SymbolicLib {
    fn strict_dumb() -> Self {
        SymbolicLib {
            name: strict_dumb!(),
            dependencies: strict_dumb!(),
            extern_types: strict_dumb!(),
            types: NonEmptyOrdMap::with_key_value(strict_dumb!(), strict_dumb!()),
        }
    }
}

/// Fully qualified symbolic reference to an external type (`LibName.TypeName` paired with
/// [`TypeLibId`] and [`SemId`]).
#[derive(Clone, Eq, PartialEq, Debug, Display)]
#[derive(StrictType, StrictDumb, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
#[display("{lib_name}.{ty_name}", alt = "{lib_name}.{ty_name}#{sem_id:#}")]
#[cfg_attr(
    feature = "serde",
    derive(Serialize, Deserialize),
    serde(rename_all = "camelCase")
)]
pub struct SymbolRef {
    /// Symbolic name of the external library.
    pub lib_name: LibName,
    /// Symbolic name of the referenced type within `lib_name`.
    pub ty_name: TypeName,
    /// Cryptographic [`TypeLibId`] of the external library.
    pub lib_id: TypeLibId,
    /// Cryptographic [`SemId`] of the referenced type.
    pub sem_id: SemId,
}

impl SymbolRef {
    /// Constructs a [`SymbolRef`] from library/type names and their cryptographic IDs.
    pub fn with(
        lib_name: LibName,
        ty_name: TypeName,
        lib_id: TypeLibId,
        sem_id: SemId,
    ) -> SymbolRef {
        SymbolRef {
            lib_name,
            ty_name,
            lib_id,
            sem_id,
        }
    }
}

impl From<SymbolRef> for ExternRef {
    fn from(r: SymbolRef) -> Self { ExternRef::with(r.lib_id, r.sem_id) }
}

/// Subtype reference used during Rust-to-strict-AST transpilation and inside [`SymbolicLib`].
#[derive(Clone, Eq, PartialEq, Debug, From)]
#[derive(StrictDumb, StrictType)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = order, dumb = { Self::Named(strict_dumb!()) }, crate)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum TranspileRef {
    /// Anonymous inline [`Ty`] expression.
    #[from(Ty<TranspileRef>)]
    Embedded(Box<Ty<TranspileRef>>),
    /// Local type within the same library referenced by [`TypeName`].
    #[from]
    Named(TypeName),
    /// External type from an imported library referenced by [`SymbolRef`].
    Extern(SymbolRef),
}

trait DynWriteRaw {
    fn write_erased(&mut self, bytes: &[u8], max_len: usize) -> Result<(), IoError>;
}

struct WriteRawAdapter<W>(W);

impl<W: WriteRaw> DynWriteRaw for WriteRawAdapter<W> {
    fn write_erased(&mut self, bytes: &[u8], max_len: usize) -> Result<(), IoError> {
        if bytes.len() > max_len {
            return Err(amplify::io::ConfinedIoError::Oversize {
                count: bytes.len(),
                max: max_len,
            }
            .into());
        }
        self.0.write_raw::<{ amplify::confined::U64MAX }>(bytes)
    }
}

impl WriteRaw for &mut dyn DynWriteRaw {
    fn write_raw<const MAX_LEN: usize>(&mut self, bytes: impl AsRef<[u8]>) -> Result<(), IoError> {
        (*self).write_erased(bytes.as_ref(), MAX_LEN)
    }
}

fn encode_embedded_ty(
    ty: &Ty<TranspileRef>,
    mut writer: &mut dyn DynWriteRaw,
) -> Result<(), IoError> {
    let _ = ty.strict_encode(&mut writer)?;
    Ok(())
}

trait DynReadRaw {
    fn read_erased_buf(&mut self, buf: &mut [u8], max_len: usize) -> Result<(), IoError>;
}

struct ReadRawAdapter<'a, R: ?Sized>(&'a mut R);

impl<R: ReadRaw + ?Sized> DynReadRaw for ReadRawAdapter<'_, R> {
    fn read_erased_buf(&mut self, buf: &mut [u8], max_len: usize) -> Result<(), IoError> {
        if buf.len() > max_len {
            return Err(amplify::io::ConfinedIoError::Oversize {
                count: buf.len(),
                max: max_len,
            }
            .into());
        }
        self.0.read_raw_buf::<{ amplify::confined::U64MAX }>(buf)
    }
}

impl ReadRaw for &mut dyn DynReadRaw {
    fn read_raw_buf<const MAX_LEN: usize>(&mut self, buf: &mut [u8]) -> Result<(), IoError> {
        (*self).read_erased_buf(buf, MAX_LEN)
    }
}

fn decode_embedded_ty(mut reader: &mut dyn DynReadRaw) -> Result<Ty<TranspileRef>, DecodeError> {
    Ty::<TranspileRef>::strict_decode(&mut reader)
}

impl StrictEncode for TranspileRef {
    fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> {
        match self {
            Self::Embedded(ty) => {
                let writer = 0u8.strict_encode(writer)?;
                let mut adapter = WriteRawAdapter(writer);
                encode_embedded_ty(ty, &mut adapter)?;
                Ok(adapter.0)
            }
            Self::Named(name) => {
                let writer = 1u8.strict_encode(writer)?;
                name.strict_encode(writer)
            }
            Self::Extern(ext) => {
                let writer = 2u8.strict_encode(writer)?;
                ext.strict_encode(writer)
            }
        }
    }
}

impl StrictDecode for TranspileRef {
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        let tag = u8::strict_decode(reader)?;
        match tag {
            0 => {
                let mut adapter = ReadRawAdapter(reader);
                decode_embedded_ty(&mut adapter)
                    .map(Box::new)
                    .map(Self::Embedded)
            }
            1 => TypeName::strict_decode(reader).map(Self::Named),
            2 => SymbolRef::strict_decode(reader).map(Self::Extern),
            wrong => Err(DecodeError::UnionTagNotKnown("TranspileRef", wrong)),
        }
    }
}

impl StrictDumb for Box<Ty<TranspileRef>> {
    fn strict_dumb() -> Self { Box::new(Ty::UNIT) }
}

impl TranspileRef {
    /// Returns an embedded [`Ty::UNIT`] (`()`) [`TranspileRef`].
    pub fn unit() -> Self { Ty::UNIT.into() }
}

fn check_transpile_refs<F: Fn(&TypeName) -> bool>(
    top_ty: &Ty<TranspileRef>,
    cur: &Ty<TranspileRef>,
    has_type: &F,
) -> Result<(), (TypeName, Ty<TranspileRef>)> {
    for (subty, _) in cur.type_refs() {
        match subty {
            TranspileRef::Named(name) if !has_type(name) => {
                return Err((name.clone(), top_ty.clone()));
            }
            TranspileRef::Embedded(inner) => {
                check_transpile_refs(top_ty, inner, has_type)?;
            }
            TranspileRef::Named(_) | TranspileRef::Extern(_) => {}
        }
    }
    Ok(())
}

fn collect_named_deps<'a>(cur: &'a Ty<TranspileRef>, out: &mut Vec<&'a TypeName>) {
    for (subty, _) in cur.type_refs() {
        match subty {
            TranspileRef::Named(name) => out.push(name),
            TranspileRef::Embedded(inner) => collect_named_deps(inner, out),
            TranspileRef::Extern(_) => {}
        }
    }
}

pub(crate) fn commit_transpile_ty(
    ty: &Ty<TranspileRef>,
    index: &TypeIndex,
    hasher: &mut impl CommitConsume,
) -> Option<()> {
    ty.cls().sem_commit(hasher);
    match ty {
        Ty::Primitive(prim) => hasher.commit_consume([prim.into_code()]),
        Ty::Enum(vars) => vars.sem_commit(hasher),
        Ty::Union(fields) => {
            for (variant, sub) in fields {
                variant.sem_commit(hasher);
                commit_transpile_ref(sub, index, hasher)?;
            }
        }
        Ty::Tuple(fields) => {
            for sub in fields {
                commit_transpile_ref(sub, index, hasher)?;
            }
        }
        Ty::Struct(fields) => {
            for field in fields {
                field.name.sem_commit(hasher);
                commit_transpile_ref(&field.ty, index, hasher)?;
            }
        }
        Ty::Array(sub, len) => {
            commit_transpile_ref(sub, index, hasher)?;
            hasher.commit_consume(len.to_le_bytes());
        }
        Ty::UnicodeChar => {}
        Ty::List(sub, sizing) | Ty::Set(sub, sizing) => {
            commit_transpile_ref(sub, index, hasher)?;
            sizing.sem_commit(hasher);
        }
        Ty::Map(key, val, sizing) => {
            commit_transpile_ref(key, index, hasher)?;
            commit_transpile_ref(val, index, hasher)?;
            sizing.sem_commit(hasher);
        }
    }
    Some(())
}

fn commit_transpile_ref(
    r: &TranspileRef,
    index: &TypeIndex,
    hasher: &mut impl CommitConsume,
) -> Option<()> {
    match r {
        TranspileRef::Embedded(ty) => commit_transpile_ty(ty, index, hasher),
        TranspileRef::Named(name) => {
            let id = index.get(name)?;
            id.sem_commit(hasher);
            Some(())
        }
        TranspileRef::Extern(ext) => {
            ext.sem_commit(hasher);
            Some(())
        }
    }
}

pub(crate) fn transpile_ty_sem_id_named(
    ty: &Ty<TranspileRef>,
    name: &TypeName,
    index: &TypeIndex,
) -> Option<SemId> {
    let mut hasher = sha2::Sha256::new_with_prefix(SEM_ID_TAG_MID);
    name.sem_commit(&mut hasher);
    commit_transpile_ty(ty, index, &mut hasher)?;
    Some(SemId::from_byte_array(hasher.finalize()))
}

impl TypeRef for TranspileRef {
    fn as_ty(&self) -> Option<&Ty<Self>> {
        match self {
            TranspileRef::Embedded(ty) => Some(ty),
            TranspileRef::Named(_) | TranspileRef::Extern(_) => None,
        }
    }

    fn is_compound(&self) -> bool {
        match self {
            TranspileRef::Embedded(ty) => ty.is_compound(),
            _ => false,
        }
    }
    fn is_byte(&self) -> bool {
        match self {
            TranspileRef::Embedded(ty) => ty.is_byte(),
            _ => false,
        }
    }
    fn is_unicode_char(&self) -> bool {
        match self {
            TranspileRef::Embedded(ty) => ty.is_unicode_char(),
            _ => false,
        }
    }
}

impl PrimitiveRef for TranspileRef {
    fn byte() -> Self { TranspileRef::Embedded(Box::new(Ty::BYTE)) }
    fn unicode_char() -> Self { TranspileRef::Embedded(Box::new(Ty::UNICODE)) }
}

impl Display for TranspileRef {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            TranspileRef::Embedded(ty) => Display::fmt(ty, f),
            TranspileRef::Named(name) => Display::fmt(name, f),
            TranspileRef::Extern(ext) => Display::fmt(ext, f),
        }
    }
}

/// Error returned by [`LibBuilder::compile_symbols`] when validating transpiled types and
/// dependencies.
#[derive(Clone, Eq, PartialEq, Debug, Display, Error)]
#[display(doc_comments)]
pub enum TranspileError {
    /// type `{unknown}` referenced inside `{within}` is not known.
    UnknownType {
        /// Unresolved [`TypeName`].
        unknown: TypeName,
        /// Enclosing [`Ty`] expression that referenced `unknown`.
        within: Ty<TranspileRef>,
    },

    /// unknown library `{0}` absent from dependencies.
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

impl LibBuilder {
    /// Validates all transpiled types and external dependencies, producing a [`SymbolicLib`].
    pub fn compile_symbols(self) -> Result<SymbolicLib, TranspileError> {
        assert!(
            !self.types.is_empty(),
            "library builder has no types; use `transpile` method to add types to it"
        );

        let (name, known_libs, extern_types, types) = (
            self.lib_name,
            self.known_libs,
            self.extern_types,
            self.types,
        );

        for ty in types.values() {
            check_transpile_refs(ty, ty, &|n| types.contains_key(n))
                .map_err(|(unknown, within)| TranspileError::UnknownType { unknown, within })?;
        }

        let mut used_dependencies = BTreeMap::<LibName, Dependency>::new();
        for lib in extern_types.keys() {
            if lib == &libname!(LIB_EMBEDDED) {
                continue;
            }
            match known_libs.keys().find(|dep| &dep.name == lib) {
                None if !used_dependencies.contains_key(lib) => {
                    return Err(TranspileError::UnknownLib(lib.clone()));
                }
                None => {}
                Some(dep) => {
                    used_dependencies.insert(lib.clone(), dep.clone());
                }
            }
        }

        let types = Confined::try_from_iter(types).map_err(|_| TranspileError::TooManyTypes)?;
        let mut type_map = BTreeMap::new();
        for (dep_name, dep_types) in extern_types {
            for (sem_id, type_name) in &dep_types {
                let Some(dependency_types) = used_dependencies
                    .get(&dep_name)
                    .and_then(|dep| known_libs.get(dep))
                    .expect("the presence checked above")
                else {
                    #[cfg(feature = "std")]
                    eprintln!(
                        "use of deprecated API for strict_types::LibBuilder put at risk of \
                         non-determinism"
                    );
                    continue;
                };
                if !dependency_types.contains(sem_id) {
                    return Err(TranspileError::DependencyMissesType(
                        dep_name,
                        *sem_id,
                        type_name.clone(),
                    ));
                }
            }
            let dep_types = SmallOrdMap::try_from_iter(dep_types)
                .map_err(|_| TranspileError::LibTooLarge(dep_name.clone()))?;
            type_map.insert(dep_name, dep_types);
        }
        let extern_types =
            TinyOrdMap::try_from(type_map).map_err(|_| TranspileError::TooManyDependencies)?;
        let dependencies = TinyOrdSet::try_from_iter(used_dependencies.into_values())
            .map_err(|_| TranspileError::TooManyDependencies)?;

        Ok(SymbolicLib {
            name,
            extern_types,
            dependencies,
            types,
        })
    }

    /// Transpiles symbols and compiles this builder directly into a [`TypeLib`].
    pub fn compile(self) -> Result<TypeLib, CompileError> { self.compile_symbols()?.compile() }
}

impl SymbolicLib {
    /// Computes the [`TypeIndex`] (`TypeName -> SemId`) for all acyclic types in this symbolic
    /// library.
    pub fn type_ids(&self) -> TypeIndex {
        fn resolve_one(
            name: &TypeName,
            types: &NonEmptyOrdMap<TypeName, Ty<TranspileRef>>,
            visiting: &mut BTreeSet<TypeName>,
            index: &mut TypeIndex,
        ) -> Option<SemId> {
            if let Some(id) = index.get(name) {
                return Some(*id);
            }
            let ty = types.get(name)?;
            if !visiting.insert(name.clone()) {
                return None;
            }
            let mut deps = Vec::new();
            collect_named_deps(ty, &mut deps);
            for dep in deps {
                if resolve_one(dep, types, visiting, index).is_none() {
                    visiting.remove(name);
                    return None;
                }
            }
            visiting.remove(name);
            let id = transpile_ty_sem_id_named(ty, name, index)?;
            index.insert(name.clone(), id);
            Some(id)
        }

        let mut index = TypeIndex::new();
        let mut visiting = BTreeSet::new();
        for name in self.types.keys() {
            let _ = resolve_one(name, &self.types, &mut visiting, &mut index);
        }
        index
    }

    /// Compiles this [`SymbolicLib`] into a [`TypeLib`], resolving all local [`TypeName`]s to
    /// [`SemId`]s and enforcing inline nesting bounds.
    pub fn compile(self) -> Result<TypeLib, CompileError> {
        #[allow(clippy::too_many_arguments)]
        fn compile_one(
            name: &TypeName,
            old_types: &BTreeMap<TypeName, Ty<TranspileRef>>,
            visiting: &mut BTreeSet<TypeName>,
            index: &mut TypeIndex,
            extern_types: &mut ExternTypes,
            new_types: &mut BTreeMap<TypeName, Ty<LibRef>>,
        ) -> Result<(), CompileError> {
            if new_types.contains_key(name) {
                return Ok(());
            }
            let ty = old_types
                .get(name)
                .expect("existence verified before recursion");
            if !visiting.insert(name.clone()) {
                return Err(CompileError::CyclicType(name.clone()));
            }
            let mut deps = Vec::new();
            collect_named_deps(ty, &mut deps);
            for dep in deps {
                if !old_types.contains_key(dep) && !new_types.contains_key(dep) {
                    return Err(CompileError::UnknownType {
                        unknown: dep.clone(),
                        within: ty.clone(),
                    });
                }
                compile_one(dep, old_types, visiting, index, extern_types, new_types)?;
            }
            let mut ctx = NestedContext {
                top_name: name.clone(),
                index: core::mem::take(index),
                extern_types: core::mem::take(extern_types),
                stack: empty!(),
            };
            let res = ty.clone().translate(&mut ctx, &());
            *index = ctx.index;
            *extern_types = ctx.extern_types;
            let compiled_ty: Ty<LibRef> = res?;
            visiting.remove(name);
            let id = compiled_ty.sem_id_named(name);
            index.insert(name.clone(), id);
            new_types.insert(name.clone(), compiled_ty);
            Ok(())
        }

        let name = self.name;
        let dependencies = self.dependencies;
        let mut extern_types = self.extern_types;
        let old_types = self.types.release();
        let mut index = TypeIndex::new();
        let mut new_types = BTreeMap::<TypeName, Ty<LibRef>>::new();
        let mut visiting = BTreeSet::<TypeName>::new();

        for ty_name in old_types.keys() {
            compile_one(
                ty_name,
                &old_types,
                &mut visiting,
                &mut index,
                &mut extern_types,
                &mut new_types,
            )?;
        }

        let mut used_dependencies = BTreeSet::<Dependency>::new();
        for lib in extern_types.keys() {
            if lib == &libname!(LIB_EMBEDDED) {
                continue;
            }
            match dependencies.iter().find(|dep| &dep.name == lib) {
                None if !used_dependencies.iter().any(|dep| &dep.name == lib) => {
                    return Err(CompileError::UnknownLib(lib.clone()));
                }
                None => {}
                Some(dep) => {
                    used_dependencies.insert(dep.clone());
                }
            }
        }

        let types = TypeMap::from_checked(new_types);
        let dependencies = Confined::from_checked(used_dependencies);

        Ok(TypeLib {
            name,
            dependencies,
            extern_types,
            types,
        })
    }
}

impl TypeLib {
    /// Reconstructs a [`SymbolicLib`] from this compiled [`TypeLib`] using its exported type names
    /// and `extern_types` table.
    pub fn to_symbolic(&self) -> Result<SymbolicLib, SymbolError> {
        let lib_index = self
            .dependencies
            .iter()
            .map(|dep| (dep.id, dep.name.clone()))
            .collect();
        let reverse_index = self
            .types
            .iter()
            .map(|(name, ty)| (ty.sem_id_named(name), name.clone()))
            .collect();
        let ctx = SymbolContext {
            reverse_index,
            lib_index,
        };
        let mut extern_types = self.extern_types.clone();
        let types = Confined::try_from(
            self.types
                .iter()
                .map(|(name, ty)| {
                    Ok((name.clone(), ty.clone().translate(&mut extern_types, &ctx)?))
                })
                .collect::<Result<_, _>>()?,
        )
        .expect("same collection size");
        Ok(SymbolicLib {
            name: self.name.clone(),
            dependencies: self.dependencies.clone(),
            extern_types,
            types,
        })
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::stl::{std_stl, std_sym, strict_types_stl, strict_types_sym};

    #[test]
    fn symbolic_type_ids_match_compiled_typelib() {
        for (sym, stl) in [
            (std_sym(), std_stl()),
            (strict_types_sym(), strict_types_stl()),
        ] {
            let sym_ids = sym.type_ids();
            assert_eq!(sym_ids.len(), stl.types.len());
            for (name, ty) in &stl.types {
                assert_eq!(
                    sym_ids.get(name),
                    Some(&ty.sem_id_named(name)),
                    "mismatched SemId for `{name}`"
                );
            }
        }
    }

    #[test]
    fn reject_cyclic_and_nested_unknown_types_without_hanging() {
        // Direct mutual cycle: A -> B -> A
        let mut cycle_map = BTreeMap::new();
        cycle_map.insert(
            tn!("NodeA"),
            Ty::tuple(fields!(TranspileRef::Named(tn!("NodeB")))),
        );
        cycle_map.insert(
            tn!("NodeB"),
            Ty::Array(
                TranspileRef::Embedded(Box::new(Ty::tuple(fields!(TranspileRef::Named(tn!(
                    "NodeA"
                )))))),
                2,
            ),
        );
        let cyclic_sym = SymbolicLib::with(
            libname!("CyclicLib"),
            default!(),
            default!(),
            NonEmptyOrdMap::try_from(cycle_map).unwrap(),
        );
        assert!(cyclic_sym.type_ids().is_empty());
        assert!(matches!(
            cyclic_sym.compile(),
            Err(CompileError::CyclicType(_))
        ));

        // Nested unknown type inside Embedded (e.g. [Ghost; 4] inside Holder)
        let nested_unknown_ty = Ty::tuple(fields!(TranspileRef::Embedded(Box::new(Ty::Array(
            TranspileRef::Named(tn!("Ghost")),
            4,
        )))));
        let mut unknown_map = BTreeMap::new();
        unknown_map.insert(tn!("Holder"), nested_unknown_ty.clone());
        let unknown_sym = SymbolicLib::with(
            libname!("BrokenLib"),
            default!(),
            default!(),
            NonEmptyOrdMap::try_from(unknown_map).unwrap(),
        );
        assert!(matches!(
            unknown_sym.compile(),
            Err(CompileError::UnknownType { ref unknown, .. }) if unknown == &tn!("Ghost")
        ));

        // Also verify LibBuilder::compile_symbols catches nested Embedded unknown types
        let mut builder = LibBuilder::with("BrokenLib", None);
        builder.types.insert(tn!("Holder"), nested_unknown_ty);
        assert!(matches!(
            builder.compile_symbols(),
            Err(TranspileError::UnknownType { ref unknown, .. }) if unknown == &tn!("Ghost")
        ));
    }

    #[test]
    fn transpile_ref_traits_errors_and_symbolic_lib_helpers() {
        use alloc::string::ToString as _;

        use crate::StrictMaxLen as _;

        let dumb_sym = SymbolicLib::strict_dumb();
        assert_eq!(dumb_sym.name().as_str(), "_");
        let dumb_box: Box<Ty<TranspileRef>> = StrictDumb::strict_dumb();
        assert_eq!(*dumb_box, Ty::UNIT);
        assert_eq!(
            TranspileRef::unit(),
            TranspileRef::Embedded(Box::new(Ty::UNIT))
        );
        assert!(<TranspileRef as PrimitiveRef>::byte().is_byte());
        assert!(<TranspileRef as PrimitiveRef>::unicode_char().is_unicode_char());

        let named = TranspileRef::Named(tn!("Local"));
        assert!(!named.is_compound());
        assert!(!named.is_byte());
        assert!(!named.is_unicode_char());
        assert_eq!(named.as_ty(), None);

        let comp = TranspileRef::Embedded(Box::new(Ty::tuple(fields!(
            TranspileRef::unit(),
            TranspileRef::unit()
        ))));
        assert!(comp.is_compound());

        let sym_ref = SymbolRef::with(
            libname!("Std"),
            tn!("Bool"),
            TypeLibId::from_byte_array([1u8; 32]),
            SemId::UNIT,
        );
        assert_eq!(sym_ref.to_string(), "Std.Bool");
        assert!(alloc::format!("{sym_ref:#}").starts_with("Std.Bool#"));
        assert_eq!(
            TranspileRef::Extern(sym_ref.clone()).to_string(),
            "Std.Bool"
        );

        // Unknown union tag in TranspileRef::strict_decode
        assert!(matches!(
            crate::MaxLen::<16>::from_serialized_slice::<TranspileRef>(&[9u8]),
            Err(crate::DeserializeError::Decode(
                DecodeError::UnionTagNotKnown("TranspileRef", 9)
            ))
        ));

        // Oversize guard in WriteRawAdapter / ReadRawAdapter when MAX_LEN is tiny
        let big_embedded = TranspileRef::Embedded(Box::new(Ty::tuple(fields!(
            TranspileRef::Named(tn!("VeryLongTypeNameOne")),
            TranspileRef::Named(tn!("VeryLongTypeNameTwo"))
        ))));
        assert!(crate::MaxLen::<4>::to_serialized(&big_embedded).is_err());
        let valid_bytes = crate::MaxLen::<256>::to_serialized(&big_embedded).unwrap();
        assert!(crate::MaxLen::<4>::from_serialized_slice::<TranspileRef>(&valid_bytes).is_err());

        // DependencyMissesType when external library set omits the referenced SemId
        #[derive(Default, StrictType)]
        #[strict_type(lib = "UsesStd2", crate)]
        struct UsesBool(crate::stl::Bool);

        let err = LibBuilder::with("UsesStd2", [(
            Dependency::from(&std_stl()),
            BTreeSet::new(),
        )])
        .transpile::<UsesBool>()
        .compile_symbols()
        .unwrap_err();
        assert!(matches!(err, TranspileError::DependencyMissesType(..)));

        // SymbolicLib::compile rejects extern_types referencing an undeclared library
        let mut ext_map = BTreeMap::new();
        let mut inner_ext = SmallOrdMap::new();
        inner_ext.insert(SemId::UNIT, tn!("Ghost")).unwrap();
        ext_map.insert(libname!("MissingDep"), inner_ext);
        let mut types = BTreeMap::new();
        types.insert(tn!("Only"), Ty::UNIT);
        let bad_sym = SymbolicLib::with(
            libname!("Owner"),
            default!(),
            TinyOrdMap::try_from(ext_map).unwrap(),
            NonEmptyOrdMap::try_from(types).unwrap(),
        );
        assert!(matches!(
            bad_sym.compile(),
            Err(CompileError::UnknownLib(lib)) if lib == libname!("MissingDep")
        ));
    }
}
