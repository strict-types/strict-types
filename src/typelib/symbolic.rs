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

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::{self, Display, Formatter};

use amplify::confined::{Confined, NonEmptyOrdMap, SmallOrdMap, TinyOrdMap, TinyOrdSet};
use sha2::Digest;

use super::{LibBuilder, SymbolContext};
use crate::ast::{PrimitiveRef, SEM_ID_TAG, SemCommit};
use crate::typelib::{CompileError, ExternRef, NestedContext, SymbolError, TypeIndex, TypeMap};
use crate::{
    DecodeError, Dependency, IoError, LIB_EMBEDDED, LibName, LibRef, ReadRaw, STRICT_TYPES_LIB,
    SemId, StrictDecode, StrictDumb, StrictEncode, Translate, Ty, TypeLib, TypeLibId, TypeName,
    TypeRef, WriteRaw,
};

pub type ExternTypes = TinyOrdMap<LibName, SmallOrdMap<SemId, TypeName>>;

#[derive(Getters, Clone, Eq, PartialEq, Debug)]
#[derive(StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
#[cfg_attr(
    feature = "serde",
    derive(Serialize, Deserialize),
    serde(rename_all = "camelCase")
)]
pub struct SymbolicLib {
    name: LibName,
    dependencies: TinyOrdSet<Dependency>,
    extern_types: ExternTypes,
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

#[derive(Clone, Eq, PartialEq, Debug, Display)]
#[derive(StrictType, StrictDumb, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
#[display("{lib_name}.{ty_name}", alt = "{lib_name}.{ty_name}#{sem_id:#}")]
#[cfg_attr(
    feature = "serde",
    derive(Serialize, Deserialize),
    serde(rename = "camelCase")
)]
pub struct SymbolRef {
    pub lib_name: LibName,
    pub ty_name: TypeName,
    pub lib_id: TypeLibId,
    pub sem_id: SemId,
}

impl SymbolRef {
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

#[derive(Clone, Eq, PartialEq, Debug, From)]
#[derive(StrictDumb, StrictType)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = order, dumb = { Self::Named(strict_dumb!()) }, crate)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum TranspileRef {
    #[from(Ty<TranspileRef>)]
    Embedded(Box<Ty<TranspileRef>>),
    #[from]
    Named(TypeName),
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
    fn read_erased(&mut self, len: usize, max_len: usize) -> Result<Vec<u8>, IoError>;
}

struct ReadRawAdapter<'a, R: ?Sized>(&'a mut R);

impl<R: ReadRaw + ?Sized> DynReadRaw for ReadRawAdapter<'_, R> {
    fn read_erased(&mut self, len: usize, max_len: usize) -> Result<Vec<u8>, IoError> {
        if len > max_len {
            return Err(amplify::io::ConfinedIoError::Oversize {
                count: len,
                max: max_len,
            }
            .into());
        }
        self.0.read_raw::<{ amplify::confined::U64MAX }>(len)
    }
}

impl ReadRaw for &mut dyn DynReadRaw {
    fn read_raw<const MAX_LEN: usize>(&mut self, len: usize) -> Result<Vec<u8>, IoError> {
        (*self).read_erased(len, MAX_LEN)
    }

    fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], IoError> {
        let vec = (*self).read_erased(LEN, LEN)?;
        <[u8; LEN]>::try_from(vec)
            .map_err(|_| IoError::from_kind(amplify::io::ErrorKind::UnexpectedEof))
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
            wrong => Err(DecodeError::UnionTagNotKnown(s!("TranspileRef"), wrong)),
        }
    }
}

impl StrictDumb for Box<Ty<TranspileRef>> {
    fn strict_dumb() -> Self { Box::new(Ty::UNIT) }
}

impl TranspileRef {
    pub fn unit() -> Self { Ty::UNIT.into() }

    pub fn id(&self) -> SemId {
        if let TranspileRef::Extern(r) = self {
            r.sem_id
        } else {
            let tag = sha2::Sha256::new_with_prefix(SEM_ID_TAG).finalize();
            let mut hasher = sha2::Sha256::new();
            hasher.update(tag);
            hasher.update(tag);
            self.sem_commit(&mut hasher);
            SemId::from_byte_array(hasher.finalize())
        }
    }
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

#[derive(Clone, Eq, PartialEq, Debug, Display, Error)]
#[display(doc_comments)]
pub enum TranspileError {
    /// type `{unknown}` referenced inside `{within}` is not known.
    UnknownType {
        unknown: TypeName,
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
            for (subty, _) in ty.type_refs() {
                if let TranspileRef::Named(name) = subty
                    && !types.contains_key(name)
                {
                    return Err(TranspileError::UnknownType {
                        unknown: name.clone(),
                        within: ty.clone(),
                    });
                }
            }
        }

        let mut used_dependencies = HashMap::<LibName, Dependency>::new();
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

    pub fn compile(self) -> Result<TypeLib, CompileError> { self.compile_symbols()?.compile() }
}

impl SymbolicLib {
    pub fn compile(self) -> Result<TypeLib, CompileError> {
        let name = self.name;
        let dependencies = self.dependencies;
        let mut extern_types = self.extern_types;
        let mut old_types = self.types.release();
        let mut index = TypeIndex::new();
        let mut new_types = BTreeMap::<TypeName, Ty<LibRef>>::new();
        let names = old_types.keys().cloned().collect::<BTreeSet<_>>();

        while !old_types.is_empty() {
            let mut found = false;
            for name in &names {
                let Some(ty) = old_types.get(name) else {
                    continue;
                };
                let mut ctx = NestedContext {
                    top_name: name.clone(),
                    index,
                    extern_types,
                    stack: empty!(),
                };
                let ty: Ty<LibRef> = match ty.clone().translate(&mut ctx, &()) {
                    Ok(ty) => ty,
                    Err(CompileError::Continue) => {
                        index = ctx.index;
                        extern_types = ctx.extern_types;
                        continue;
                    }
                    Err(err) => return Err(err),
                };
                index = ctx.index;
                extern_types = ctx.extern_types;
                found = true;
                let id = ty.sem_id_named(name);
                index.insert(name.clone(), id);
                new_types.insert(name.clone(), ty);
                old_types.remove(name);
            }
            debug_assert!(found, "incomplete type definition found in the library");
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
