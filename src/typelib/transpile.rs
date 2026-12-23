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

//! [`LibBuilder`] and structural [`TypedWrite`] builders transpiling Rust [`StrictType`]
//! definitions into symbolic strict ASTs.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use amplify::confined::{Confined, SmallOrdMap, TinyOrdMap, TinyOrdSet};

use crate::ast::{EnumVariants, Field, NamedFields, UnionVariants, UnnamedFields};
use crate::{
    DefineEnum, DefineStruct, DefineTuple, DefineUnion, Dependency, FieldName, IoError,
    LIB_EMBEDDED, LibName, Primitive, SemId, Sizing, StrictDumb, StrictEnum, StrictStruct,
    StrictTuple, StrictType, StrictUnion, StructWriter, SymbolRef, SymbolicLib, TranspileRef, Ty,
    TypeName, TypedParent, TypedWrite, UnionWriter, VariantName, WriteEnum, WriteStruct,
    WriteTuple, WriteUnion,
};

/// Internal parent-builder abstraction shared by [`LibBuilder`] and [`UnionBuilder`].
pub trait BuilderParent: TypedParent {
    /// Compiles `value`'s type into `self` and returns its [`TranspileRef`].
    fn compile_type<T: StrictType>(self, value: &T) -> (Self, TranspileRef);
    /// Records a newly compiled [`Ty<TranspileRef>`] on `self`.
    fn report_compiled(self, lib: LibName, name: Option<TypeName>, ty: Ty<TranspileRef>) -> Self;
}

/// Builder transpiling Rust [`StrictType`] implementations into a [`SymbolicLib`] or
/// [`TypeLib`](crate::TypeLib).
#[derive(Debug)]
pub struct LibBuilder {
    pub(super) lib_name: LibName,
    pub(super) known_libs: BTreeMap<Dependency, Option<BTreeSet<SemId>>>,
    pub(super) extern_types: BTreeMap<LibName, BTreeMap<SemId, TypeName>>,
    pub(super) types: BTreeMap<TypeName, Ty<TranspileRef>>,
    extern_cache: BTreeMap<(LibName, TypeName), SymbolRef>,
    last_compiled: Option<TranspileRef>,
}

impl LibBuilder {
    /// Constructs a [`LibBuilder`] for library `name` without dependency type-set verification.
    #[deprecated(since = "2.7.0", note = "use `LibBuilder::with` instead")]
    pub fn new(
        name: impl Into<LibName>,
        known_libs: impl IntoIterator<Item = Dependency>,
    ) -> LibBuilder {
        LibBuilder {
            lib_name: name.into(),
            known_libs: known_libs.into_iter().map(|dep| (dep, None)).collect(),
            types: Default::default(),
            extern_types: Default::default(),
            extern_cache: Default::default(),
            last_compiled: None,
        }
    }

    /// Constructs a [`LibBuilder`] for library `name` with known external dependencies and their
    /// exported [`SemId`] sets (as returned by
    /// [`TypeLib::to_dependency_types`](crate::TypeLib::to_dependency_types)).
    pub fn with(
        name: impl Into<LibName>,
        known_libs: impl IntoIterator<Item = (Dependency, BTreeSet<SemId>)>,
    ) -> LibBuilder {
        LibBuilder {
            lib_name: name.into(),
            known_libs: known_libs
                .into_iter()
                .map(|(dep, types)| (dep, Some(types)))
                .collect(),
            types: Default::default(),
            extern_types: Default::default(),
            extern_cache: Default::default(),
            last_compiled: None,
        }
    }

    /// Transpiles Rust type `T` (and all transitive types it references) into this library builder.
    pub fn transpile<T: StrictType + StrictDumb>(self) -> Self {
        let dumb = T::strict_dumb();
        let (me, _) = self.compile_type(&dumb);
        me
    }
}

impl TypedParent for LibBuilder {}
impl BuilderParent for LibBuilder {
    fn compile_type<T: StrictType>(mut self, val: &T) -> (Self, TranspileRef) {
        let name = T::strict_name();
        match T::STRICT_LIB_NAME {
            LIB_EMBEDDED => {
                self.last_compiled = None;
                self = val.strict_build(self).expect("in-memory encoding");
                let r = self
                    .last_compiled
                    .take()
                    .expect("no type found after strict encoding procedure");
                (self, r)
            }
            lib if lib == self.lib_name.as_str() => match name {
                Some(n) if self.types.contains_key(&n) => (self, TranspileRef::Named(n)),
                Some(n) => {
                    self.last_compiled = None;
                    self = val.strict_build(self).expect("in-memory encoding");
                    let r = self.last_compiled.take().unwrap_or_else(|| {
                        panic!(
                            "no type found after strict encoding procedure for `{}.{n}`",
                            self.lib_name
                        )
                    });
                    (self, r)
                }
                None => {
                    self.last_compiled = None;
                    self = val.strict_build(self).expect("in-memory encoding");
                    let r = self
                        .last_compiled
                        .take()
                        .expect("no type found after strict encoding procedure");
                    (self, r)
                }
            },
            lib => {
                let lib_name = libname!(lib);
                let ty_name = name.expect("external embedded unnamed type");
                let cache_key = (lib_name.clone(), ty_name.clone());
                if let Some(cached) = self.extern_cache.get(&cache_key).cloned() {
                    self.extern_types
                        .entry(lib_name)
                        .or_default()
                        .insert(cached.sem_id, ty_name);
                    return (self, TranspileRef::Extern(cached));
                }
                let lib_id = self
                    .known_libs
                    .keys()
                    .find(|dep| dep.name == lib_name)
                    .map(|dep| dep.id)
                    .unwrap_or_default();

                let mut subbuilder = LibBuilder {
                    lib_name: lib_name.clone(),
                    known_libs: self.known_libs.clone(),
                    extern_types: Default::default(),
                    types: Default::default(),
                    extern_cache: core::mem::take(&mut self.extern_cache),
                    last_compiled: None,
                };
                subbuilder = val.strict_build(subbuilder).expect("in-memory encoding");
                self.extern_cache = core::mem::take(&mut subbuilder.extern_cache);
                let _ = subbuilder.last_compiled.take().unwrap_or_else(|| {
                    panic!(
                        "no type found after strict encoding procedure for `{lib_name}.{ty_name}`"
                    )
                });

                let sub_extern = TinyOrdMap::try_from(
                    subbuilder
                        .extern_types
                        .into_iter()
                        .map(|(k, v)| (k, SmallOrdMap::from_checked(v)))
                        .collect::<BTreeMap<_, _>>(),
                )
                .expect("transitive dependency count guarantees");
                let sub_deps = TinyOrdSet::try_from_iter(subbuilder.known_libs.into_keys())
                    .expect("known dependency count guarantees");
                let sub_sym = SymbolicLib::with(
                    lib_name.clone(),
                    sub_deps,
                    sub_extern,
                    Confined::try_from_iter(subbuilder.types)
                        .expect("transitive type count guarantees"),
                );
                let sub_lib = sub_sym.compile().expect("valid external type definition");
                let sem_id = sub_lib
                    .types
                    .get(&ty_name)
                    .expect("type guarantees")
                    .sem_id_named(&ty_name);

                let r = SymbolRef::with(lib_name.clone(), ty_name.clone(), lib_id, sem_id);
                self.extern_cache.insert(cache_key, r.clone());
                self.extern_types
                    .entry(lib_name)
                    .or_default()
                    .insert(sem_id, ty_name);
                (self, TranspileRef::Extern(r))
            }
        }
    }

    fn report_compiled(
        mut self,
        lib: LibName,
        name: Option<TypeName>,
        ty: Ty<TranspileRef>,
    ) -> Self {
        match (&lib, name) {
            (lib, Some(name)) if lib == &self.lib_name => {
                if let Some(old_ty) = self.types.get(&name) {
                    assert_eq!(
                        old_ty, &ty,
                        "repeated different types under the same name {name}"
                    )
                } else {
                    self.types.insert(name.clone(), ty);
                }
                self.last_compiled = Some(TranspileRef::Named(name))
            }
            (_, Some(name)) => {
                let sem_id =
                    super::symbolic::transpile_ty_sem_id_named(&ty, &name, &BTreeMap::new())
                        .expect(
                            "external type reported directly must not contain unresolved local \
                             refs",
                        );
                self.extern_types
                    .entry(lib)
                    .or_default()
                    .insert(sem_id, name);
            }
            (_, None) => self.last_compiled = Some(TranspileRef::Embedded(Box::new(ty))),
        }
        self
    }
}

/// Structural field collector used by [`LibBuilder`] and [`UnionBuilder`] to transpile structs and
/// tuples.
pub struct StructBuilder<P: BuilderParent> {
    lib: LibName,
    name: Option<TypeName>,
    writer: StructWriter<P>,
    fields: Vec<(Option<FieldName>, TranspileRef)>,
    definer: bool,
}

impl<P: BuilderParent> StructBuilder<P> {
    /// Constructs a [`StructBuilder`] wrapping `writer`.
    pub fn with(
        lib: LibName,
        name: Option<TypeName>,
        writer: StructWriter<P>,
        definer: bool,
    ) -> Self {
        let capacity = writer.fields_count();
        StructBuilder {
            lib,
            name,
            writer,
            fields: Vec::with_capacity(capacity as usize),
            definer,
        }
    }

    /// Returns the type name being built, or `"<unnamed>"` for anonymous structs/tuples.
    pub fn name(&self) -> String {
        self.name
            .as_ref()
            .map(TypeName::to_string)
            .unwrap_or_else(|| s!("<unnamed>"))
    }

    fn _define_field<T: StrictType + StrictDumb>(mut self, fname: Option<FieldName>) -> Self {
        let (writer, ty) = self
            .writer
            .map_parent(|parent| parent.compile_type(&T::strict_dumb()));
        self.writer = writer;
        self.fields.push((fname, ty));
        self
    }

    fn _write_field(
        mut self,
        fname: Option<FieldName>,
        value: &impl StrictType,
    ) -> Result<Self, IoError> {
        let (writer, ty) = self.writer.map_parent(|parent| parent.compile_type(value));
        self.writer = writer;
        match &fname {
            None => {
                self.writer = WriteTuple::write_field(self.writer, value)?;
            }
            Some(name) => {
                if self.fields.iter().any(|(n, _)| n.as_ref() == Some(name)) {
                    panic!("repeated field name '{name}' in struct '{}'", self.name());
                }
                self.writer = WriteStruct::write_field(self.writer, name.clone(), value)?;
            }
        }
        self.fields.push((fname, ty));
        Ok(self)
    }

    fn _build_struct(&mut self) -> Ty<TranspileRef> {
        assert!(
            !self.fields.is_empty(),
            "empty struct or tuple '{}'",
            self.name()
        );
        let fields = core::mem::take(&mut self.fields);
        if self.writer.is_tuple() {
            let fields = fields.into_iter().map(|(_, ty)| ty).collect::<Vec<_>>();
            let fields = UnnamedFields::try_from(fields)
                .unwrap_or_else(|_| panic!("tuple '{}' contains too many fields", self.name()));
            Ty::Tuple(fields)
        } else {
            let fields = fields
                .into_iter()
                .map(|(name, ty)| Field {
                    name: name.expect("struct field guarantees"),
                    ty,
                })
                .collect::<Vec<_>>();
            let fields = NamedFields::try_from(fields)
                .unwrap_or_else(|_| panic!("struct '{}' contains too many fields", self.name()));
            Ty::Struct(fields)
        }
    }

    fn _complete(mut self) -> P {
        let ty = self._build_struct();
        let parent = match (self.definer, self.writer.is_tuple()) {
            (true, true) => DefineTuple::complete(self.writer),
            (false, true) => WriteTuple::complete(self.writer),
            (true, false) => DefineStruct::complete(self.writer),
            (false, false) => WriteStruct::complete(self.writer),
        };
        parent.report_compiled(self.lib, self.name, ty)
    }
}

impl<P: BuilderParent> DefineStruct for StructBuilder<P> {
    type Parent = P;

    fn define_field<T: StrictType + StrictDumb>(mut self, name: FieldName) -> Self {
        if self.fields.iter().any(|(n, _)| n.as_ref() == Some(&name)) {
            panic!("repeated field name '{name}' in '{}'", self.name());
        }
        self.writer = DefineStruct::define_field::<T>(self.writer, name.clone());
        self._define_field::<T>(Some(name))
    }

    fn complete(self) -> P { self._complete() }
}

impl<P: BuilderParent> WriteStruct for StructBuilder<P> {
    type Parent = P;

    fn write_field(self, name: FieldName, value: &impl StrictType) -> Result<Self, IoError> {
        self._write_field(Some(name), value)
    }

    fn complete(self) -> P { self._complete() }
}

impl<P: BuilderParent> DefineTuple for StructBuilder<P> {
    type Parent = P;

    fn define_field<T: StrictType + StrictDumb>(mut self) -> Self {
        self.writer = DefineTuple::define_field::<T>(self.writer);
        self._define_field::<T>(None)
    }

    fn complete(self) -> P { self._complete() }
}

impl<P: BuilderParent> WriteTuple for StructBuilder<P> {
    type Parent = P;

    fn write_field(self, value: &impl StrictType) -> Result<Self, IoError> {
        self._write_field(None, value)
    }

    fn complete(self) -> P { self._complete() }
}

/// Structural variant collector used by [`LibBuilder`] to transpile enums and tagged unions.
pub struct UnionBuilder {
    lib: LibName,
    name: Option<TypeName>,
    parent: LibBuilder,
    writer: UnionWriter,
    variants: BTreeMap<u8, TranspileRef>,
}

impl TypedParent for UnionBuilder {}
impl BuilderParent for UnionBuilder {
    fn compile_type<T: StrictType>(mut self, value: &T) -> (Self, TranspileRef) {
        let (parent, r) = self.parent.compile_type(value);
        self.parent = parent;
        (self, r)
    }

    fn report_compiled(
        mut self,
        lib: LibName,
        name: Option<TypeName>,
        ty: Ty<TranspileRef>,
    ) -> Self {
        self.parent = self.parent.report_compiled(lib, name, ty);
        self
    }
}

impl UnionBuilder {
    /// Creates a [`UnionBuilder`] initialized for [`StrictUnion`] `T`.
    pub fn with<T: StrictType + StrictUnion>(parent: LibBuilder) -> Self {
        UnionBuilder {
            lib: libname!(T::STRICT_LIB_NAME),
            name: T::strict_name(),
            parent,
            writer: UnionWriter::with::<T>(),
            variants: Default::default(),
        }
    }

    /// Creates a [`UnionBuilder`] initialized for [`StrictEnum`] `T`.
    pub fn with_enum<T: StrictEnum>(parent: LibBuilder) -> Self
    where u8: From<T> {
        UnionBuilder {
            lib: libname!(T::STRICT_LIB_NAME),
            name: T::strict_name(),
            parent,
            writer: UnionWriter::with::<T>(),
            variants: Default::default(),
        }
    }

    /// Returns the union or enum type name, or `"<unnamed>"` if anonymous.
    pub fn name(&self) -> String {
        self.name
            .as_ref()
            .map(TypeName::to_string)
            .unwrap_or_else(|| s!("<unnamed>"))
    }

    fn _build_union(&self) -> Ty<TranspileRef> {
        let variants = self
            .writer
            .variants()
            .keys()
            .map(|variant| {
                let lib_ref = self.variants.get(&variant.tag).expect("type guarantees");
                (variant.clone(), lib_ref.clone())
            })
            .collect::<BTreeMap<_, _>>();
        let variants = UnionVariants::try_from(variants)
            .unwrap_or_else(|_| panic!("union '{}' has invalid number of variants", self.name()));
        Ty::Union(variants)
    }

    fn _build_enum(&self) -> Ty<TranspileRef> {
        let variants = self
            .writer
            .variants()
            .keys()
            .cloned()
            .collect::<BTreeSet<_>>();
        let variants = EnumVariants::try_from(variants)
            .unwrap_or_else(|_| panic!("enum '{}' has invalid number of variants", self.name()));
        Ty::Enum(variants)
    }

    fn _complete_union(self) -> LibBuilder {
        let ty = self._build_union();
        self.parent.report_compiled(self.lib, self.name, ty)
    }

    fn _complete_enum(self) -> LibBuilder {
        let ty = self._build_enum();
        self.parent.report_compiled(self.lib, self.name, ty)
    }

    fn _define_variant(&mut self, name: &VariantName) {
        let tag = self.writer.tag_by_name(name);
        let ty = self
            .parent
            .last_compiled
            .take()
            .expect("variant must have a type");
        let res = self.variants.insert(tag, ty);
        assert!(
            res.is_none(),
            "variant `{name}` (tag {tag}) was already defined in union '{}'",
            self.name()
        );
    }
}

impl TypedWrite for LibBuilder {
    type TupleWriter = StructBuilder<Self>;
    type StructWriter = StructBuilder<Self>;
    type UnionDefiner = UnionBuilder;

    fn write_union<T: StrictUnion>(
        self,
        inner: impl FnOnce(Self::UnionDefiner) -> Result<Self, IoError>,
    ) -> Result<Self, IoError> {
        let builder = UnionBuilder::with::<T>(self);
        inner(builder)
    }

    fn write_enum<T: StrictEnum>(self, value: T) -> Result<Self, IoError>
    where u8: From<T> {
        let mut builder = UnionBuilder::with_enum::<T>(self);
        for (_, variant) in T::ALL_VARIANTS {
            builder = DefineEnum::define_variant(builder, vname!(*variant));
        }
        let writer = DefineEnum::complete(builder);
        let writer = WriteEnum::write_variant(writer, vname!(value.variant_name()))?;
        Ok(WriteEnum::complete(writer))
    }

    fn write_tuple<T: StrictTuple>(
        self,
        inner: impl FnOnce(Self::TupleWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError> {
        let writer = StructWriter::tuple::<T>(self);
        let builder = StructBuilder::with(
            libname!(T::STRICT_LIB_NAME),
            T::strict_name(),
            writer,
            false,
        );
        inner(builder)
    }

    fn write_struct<T: StrictStruct>(
        self,
        inner: impl FnOnce(Self::StructWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError> {
        let writer = StructWriter::structure::<T>(self);
        let builder = StructBuilder::with(
            libname!(T::STRICT_LIB_NAME),
            T::strict_name(),
            writer,
            false,
        );
        inner(builder)
    }

    fn write_unit<T: StrictType>(self) -> Result<Self, IoError> {
        Ok(self.report_compiled(libname!(T::STRICT_LIB_NAME), T::strict_name(), Ty::UNIT))
    }

    fn register_tuple(
        self,
        inner: impl FnOnce(Self::TupleWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError> {
        let writer = StructWriter::unnamed(self, true);
        let builder = StructBuilder::with(libname!(LIB_EMBEDDED), None, writer, false);
        inner(builder)
    }

    fn register_primitive(self, prim: Primitive) -> Self {
        let ty = Ty::Primitive(prim);
        self.report_compiled(libname!(LIB_EMBEDDED), None, ty)
    }

    fn register_unicode(self, sizing: Sizing) -> Self {
        let ty = Ty::List(TranspileRef::Embedded(Box::new(Ty::UnicodeChar)), sizing);
        self.report_compiled(libname!(LIB_EMBEDDED), None, ty)
    }

    fn register_ascii(
        self,
        first: &impl StrictType,
        rest: &impl StrictType,
        mut sizing: Sizing,
    ) -> Self {
        let (me, first_ref) = self.compile_type(first);
        let (me, rest_ref) = me.compile_type(rest);
        let ty = if first_ref == rest_ref {
            Ty::List(first_ref, sizing)
        } else {
            assert!(
                sizing.min > 0 && sizing.max > 0,
                "ASCII string with distinct first-character charset must have minimum length >= 1"
            );
            sizing.min -= 1;
            sizing.max -= 1;
            Ty::Tuple(fields!(first_ref, Ty::List(rest_ref, sizing).into()))
        };
        me.report_compiled(libname!(LIB_EMBEDDED), None, ty)
    }

    fn register_array(self, ty: &impl StrictType, len: u16) -> Self {
        let (me, r) = self.compile_type(ty);
        let ty = Ty::Array(u8_to_byte(r), len);
        me.report_compiled(libname!(LIB_EMBEDDED), None, ty)
    }

    fn register_list(self, ty: &impl StrictType, sizing: Sizing) -> Self {
        let (me, r) = self.compile_type(ty);
        let ty = Ty::List(u8_to_byte(r), sizing);
        me.report_compiled(libname!(LIB_EMBEDDED), None, ty)
    }

    fn register_set(self, ty: &impl StrictType, sizing: Sizing) -> Self {
        let (me, r) = self.compile_type(ty);
        let ty = Ty::Set(r, sizing);
        me.report_compiled(libname!(LIB_EMBEDDED), None, ty)
    }

    fn register_map(self, key: &impl StrictType, ty: &impl StrictType, sizing: Sizing) -> Self {
        let (me, k) = self.compile_type(key);
        assert_ne!(
            k,
            Ty::Primitive(Primitive::BYTE).into(),
            "maps clearly can't have `Byte` as a key since they must be distinguished from `u8` \
             and other keys; use newtype wrapper instead"
        );
        let (me, v) = me.compile_type(ty);
        let ty = Ty::Map(k, v, sizing);
        me.report_compiled(libname!(LIB_EMBEDDED), None, ty)
    }
}

fn u8_to_byte(r: TranspileRef) -> TranspileRef {
    match r {
        TranspileRef::Embedded(mut ty) if *ty == Ty::U8 => {
            *ty = Ty::BYTE;
            TranspileRef::Embedded(ty)
        }
        other => other,
    }
}

impl DefineUnion for UnionBuilder {
    type Parent = LibBuilder;
    type TupleDefiner = StructBuilder<Self>;
    type StructDefiner = StructBuilder<Self>;
    type UnionWriter = Self;

    fn define_unit(mut self, name: VariantName) -> Self {
        self.parent = self
            .parent
            .report_compiled(self.lib.clone(), None, Ty::UNIT);
        self.writer.define_variant(name.clone());
        self._define_variant(&name);
        self
    }

    fn define_tuple(
        mut self,
        name: VariantName,
        inner: impl FnOnce(Self::TupleDefiner) -> Self,
    ) -> Self {
        self.writer.define_variant(name.clone());
        let lib = self.lib.clone();
        let struct_writer = StructWriter::unnamed(self, true);
        let struct_builder = StructBuilder::with(lib, None, struct_writer, true);
        self = inner(struct_builder);
        self._define_variant(&name);
        self
    }

    fn define_struct(
        mut self,
        name: VariantName,
        inner: impl FnOnce(Self::StructDefiner) -> Self,
    ) -> Self {
        self.writer.define_variant(name.clone());
        let lib = self.lib.clone();
        let struct_writer = StructWriter::unnamed(self, false);
        let struct_builder = StructBuilder::with(lib, None, struct_writer, true);
        self = inner(struct_builder);
        self._define_variant(&name);
        self
    }

    fn complete(mut self) -> Self::UnionWriter {
        let ty = self._build_union();
        self.writer.complete_definition();
        self.parent = self
            .parent
            .report_compiled(self.lib.clone(), self.name.clone(), ty);
        self
    }
}

impl WriteUnion for UnionBuilder {
    type Parent = LibBuilder;
    type TupleWriter = StructBuilder<Self>;
    type StructWriter = StructBuilder<Self>;

    fn write_unit(mut self, name: VariantName) -> Result<Self, IoError> {
        self.parent = self
            .parent
            .report_compiled(self.lib.clone(), None, Ty::UNIT);
        self.writer.write_variant(name);
        Ok(self)
    }

    fn write_tuple(
        mut self,
        name: VariantName,
        inner: impl FnOnce(Self::TupleWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError> {
        self.writer.write_variant(name);
        let lib = self.lib.clone();
        let struct_writer = StructWriter::unnamed(self, true);
        let struct_builder = StructBuilder::with(lib, None, struct_writer, false);
        inner(struct_builder)
    }

    fn write_struct(
        mut self,
        name: VariantName,
        inner: impl FnOnce(Self::StructWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError> {
        self.writer.write_variant(name);
        let lib = self.lib.clone();
        let struct_writer = StructWriter::unnamed(self, false);
        let struct_builder = StructBuilder::with(lib, None, struct_writer, false);
        inner(struct_builder)
    }

    fn complete(self) -> Self::Parent {
        self.writer.complete_write();
        self._complete_union()
    }
}

impl DefineEnum for UnionBuilder {
    type Parent = LibBuilder;
    type EnumWriter = UnionBuilder;

    fn define_variant(mut self, name: VariantName) -> Self {
        self.parent = self
            .parent
            .report_compiled(self.lib.clone(), None, Ty::UNIT);
        self.writer.define_variant(name.clone());
        self._define_variant(&name);
        self
    }

    fn complete(mut self) -> Self::EnumWriter {
        let ty = self._build_enum();
        self.writer.complete_definition();
        self.parent = self
            .parent
            .report_compiled(self.lib.clone(), self.name.clone(), ty);
        self
    }
}

impl WriteEnum for UnionBuilder {
    type Parent = LibBuilder;

    fn write_variant(mut self, name: VariantName) -> Result<Self, IoError> {
        self.parent = self
            .parent
            .report_compiled(self.lib.clone(), None, Ty::UNIT);
        self.writer.write_variant(name);
        Ok(self)
    }

    fn complete(self) -> Self::Parent {
        self.writer.complete_write();
        self._complete_enum()
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::Byte;
    use crate::stl::{Bool, std_stl};

    #[test]
    #[allow(deprecated)]
    fn deprecated_new_builder_and_local_unnamed_and_direct_extern_report() {
        #[derive(Default, StrictType)]
        #[strict_type(lib = "LegacyConsumer", crate)]
        struct UsesStdBool(Bool);

        let std_dep = std_stl().to_dependency();
        let sym = LibBuilder::new("LegacyConsumer", [std_dep])
            .transpile::<UsesStdBool>()
            .compile_symbols()
            .unwrap();
        assert!(sym.types().contains_key(&tn!("UsesStdBool")));

        // Local StrictType returning `strict_name() -> None`
        #[derive(Default)]
        struct LocalAnon;
        impl StrictType for LocalAnon {
            const STRICT_LIB_NAME: &'static str = "AnonLib";
            fn strict_name() -> Option<TypeName> { None }
            fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
                writer.write_unit::<Self>()
            }
        }
        #[derive(Default, StrictType)]
        #[strict_type(lib = "AnonLib", crate)]
        struct HoldsLocalAnon(LocalAnon);

        let anon_lib = LibBuilder::with("AnonLib", None)
            .transpile::<HoldsLocalAnon>()
            .compile()
            .unwrap();
        assert!(anon_lib.types.contains_key(&tn!("HoldsLocalAnon")));

        // Direct `report_compiled` for an external type + StructBuilder/UnionBuilder `name()`
        let b = LibBuilder::with("DirectLib", None);
        let ub = UnionBuilder::with::<Option<u8>>(b);
        assert_eq!(ub.name(), "<unnamed>");
        let sw = StructWriter::unnamed(LibBuilder::with("DirectLib", None), true);
        let sb = StructBuilder::with(libname!("DirectLib"), None, sw, false);
        assert_eq!(sb.name(), "<unnamed>");
        let b = sb.writer.into_parent().report_compiled(
            libname!("OtherLib"),
            Some(tn!("ExtUnit")),
            Ty::UNIT,
        );
        assert!(b.extern_types.contains_key(&libname!("OtherLib")));
    }

    #[test]
    fn u8_normalized_to_byte_only_in_arrays_and_lists() {
        use alloc::collections::VecDeque;

        use amplify::Array;

        #[derive(Default, StrictType)]
        #[strict_type(lib = "ByteNorm", crate)]
        struct MyU8(u8);

        #[derive(Default, StrictType)]
        #[strict_type(lib = "ByteNorm", crate)]
        struct ByteContainers {
            scalar: u8,
            arr_u8: [u8; 4],
            arr_box_u8: [Box<u8>; 4],
            arr_wrap: Array<u8, 4>,
            arr_u16: [u16; 4],
            arr_named: [MyU8; 4],
            vec_u8: Confined<Vec<u8>, 0, 8>,
            vec_box_u8: Confined<Vec<Box<u8>>, 0, 8>,
            deq_u8: Confined<VecDeque<u8>, 0, 8>,
            set_u8: Confined<BTreeSet<u8>, 0, 8>,
            map_u8: Confined<BTreeMap<u8, u8>, 0, 8>,
        }

        let sym = LibBuilder::with("ByteNorm", None)
            .transpile::<ByteContainers>()
            .compile_symbols()
            .unwrap();
        let ty = sym.types().get(&tn!("ByteContainers")).unwrap();
        let Ty::Struct(fields) = ty else {
            panic!("expected struct");
        };
        let field_ty = |name: &'static str| fields.ty_by_name(&fname!(name)).unwrap().to_string();

        assert_eq!(field_ty("scalar"), "U8");
        assert_eq!(field_ty("arrU8"), "[Byte ^ 4]");
        assert_eq!(field_ty("arrBoxU8"), "[Byte ^ 4]");
        assert_eq!(field_ty("arrWrap"), "[Byte ^ 4]");
        assert_eq!(field_ty("arrU16"), "[U16 ^ 4]");
        assert_eq!(field_ty("arrNamed"), "[MyU8 ^ 4]");
        assert_eq!(field_ty("vecU8"), "[Byte ^ ..0x8]");
        assert_eq!(field_ty("vecBoxU8"), "[Byte ^ ..0x8]");
        assert_eq!(field_ty("deqU8"), "[Byte ^ ..0x8]");
        assert_eq!(field_ty("setU8"), "{U8 ^ ..0x8}");
        assert_eq!(field_ty("mapU8"), "{U8 -> ^ ..0x8 U8}");

        #[cfg(feature = "heapless")]
        {
            use amplify::confined::heapless;

            #[derive(Default, StrictType)]
            #[strict_type(lib = "ByteNormHeapless", crate)]
            struct HeaplessBytes {
                vec_u8: Confined<heapless::Vec<u8, 4>, 0, 4>,
                deq_u8: Confined<heapless::Deque<u8, 4>, 0, 4>,
                vec_u16: Confined<heapless::Vec<u16, 4>, 0, 4>,
            }

            let h_sym = LibBuilder::with("ByteNormHeapless", None)
                .transpile::<HeaplessBytes>()
                .compile_symbols()
                .unwrap();
            let Ty::Struct(h_fields) = h_sym.types().get(&tn!("HeaplessBytes")).unwrap() else {
                panic!("expected struct");
            };
            assert_eq!(
                h_fields.ty_by_name(&fname!("vecU8")).unwrap().to_string(),
                "[Byte ^ ..0x4]"
            );
            assert_eq!(
                h_fields.ty_by_name(&fname!("deqU8")).unwrap().to_string(),
                "[Byte ^ ..0x4]"
            );
            assert_eq!(
                h_fields.ty_by_name(&fname!("vecU16")).unwrap().to_string(),
                "[U16 ^ ..0x4]"
            );
        }

        let b = LibBuilder::with("ByteNorm", None).register_array(&0u8, 4);
        assert_eq!(
            b.last_compiled,
            Some(TranspileRef::Embedded(Box::new(Ty::Array(
                Ty::BYTE.into(),
                4
            ))))
        );
        let b = b.register_list(&0u8, Sizing::new(0, 8));
        assert_eq!(
            b.last_compiled,
            Some(TranspileRef::Embedded(Box::new(Ty::List(
                Ty::BYTE.into(),
                Sizing::new(0, 8)
            ))))
        );
        let b = b.register_array(&&0u8, 2);
        assert_eq!(
            b.last_compiled,
            Some(TranspileRef::Embedded(Box::new(Ty::Array(
                Ty::BYTE.into(),
                2
            ))))
        );
    }

    #[test]
    #[should_panic(expected = "maps clearly can't have `Byte` as a key")]
    fn byte_map_key_is_rejected() {
        #[derive(Default, StrictType)]
        #[strict_type(lib = "BadMapKey", crate)]
        struct BadMap(Confined<BTreeMap<Byte, u8>, 0, 4>);

        let _ = LibBuilder::with("BadMapKey", None).transpile::<BadMap>();
    }

    #[test]
    #[should_panic(expected = "library builder has no types")]
    fn empty_lib_builder_panics() { let _ = LibBuilder::with("EmptyLib", None).compile_symbols(); }
}
