// Strict encoding schema library, implementing validation and parsing of strict encoded data
// against a schema.
//
// SPDX-License-Identifier: Apache-2.0
//
// Designed in 2019-2025 by Dr Maxim Orlovsky <orlovsky@ubideco.org>
// Written in 2024-2025 by Dr Maxim Orlovsky <orlovsky@ubideco.org>
//
// Copyright (C) 2019-2022 LNP/BP Standards Association.
// Copyright (C) 2022-2025 Laboratories for Ubiquitous Deterministic Computing (UBIDECO),
//                         Institute for Distributed and Cognitive Systems (InDCS), Switzerland.
// Copyright (C) 2019-2025 Dr Maxim Orlovsky.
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

//! Schema-building traits, state trackers, and `StrictType` implementations for Rust, `amplify`,
//! and `confined` embedded types.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::string::String;
use alloc::vec::Vec;
use core::num::{NonZeroU8, NonZeroU16, NonZeroU32, NonZeroU64, NonZeroU128};

#[cfg(feature = "heapless")]
use amplify::ascii::HeaplessAscii;
use amplify::ascii::{AsciiCharset, AsciiString};
use amplify::confined::Confined;
#[cfg(feature = "heapless")]
use amplify::confined::heapless;
use amplify::num::{i256, i512, i1024, u24, u40, u48, u56, u256, u512, u1024};
use amplify::{Array, Wrapper};

use crate::{
    FieldName, IoError, Primitive, Sizing, StrictDumb, StrictEnum, StrictProduct, StrictStruct,
    StrictSum, StrictTuple, StrictType, StrictUnion, TypeName, Variant, VariantName,
};

/// Reserved pseudo-library name (`"_"`) marking anonymous embedded types (primitives, tuples,
/// arrays, `Option`, and confined collections).
pub const LIB_EMBEDDED: &str = "_";
/// Canonical library name (`"Std"`) of the strict types standard library.
pub const LIB_NAME_STD: &str = "Std";
/// Canonical library name (`"StrictTypes"`) of the self-describing strict schema library.
pub const STRICT_TYPES_LIB: &str = "StrictTypes";

/// Marker trait for parent writers and builders returned upon completing a compound type
/// definition or value write.
pub trait TypedParent: Sized {}

/// Visitor-style writer used by [`StrictType::strict_build`] to introspect type schemas and/or
/// serialize typed values.
#[allow(unused_variables)]
pub trait TypedWrite: Sized {
    /// Writer handling unnamed fields of a tuple or newtype.
    type TupleWriter: WriteTuple<Parent = Self>;
    /// Writer handling named fields of a struct.
    type StructWriter: WriteStruct<Parent = Self>;
    /// Definer declaring all variants of a tagged union prior to writing its active variant.
    type UnionDefiner: DefineUnion<Parent = Self>;

    /// Defines and writes a tagged union `T` via `inner`.
    fn write_union<T: StrictUnion>(
        self,
        inner: impl FnOnce(Self::UnionDefiner) -> Result<Self, IoError>,
    ) -> Result<Self, IoError>;

    /// Writes a primitive (unit-only) enum `value`.
    fn write_enum<T: StrictEnum>(self, value: T) -> Result<Self, IoError>
    where u8: From<T>;

    /// Writes a named tuple or newtype `T` via `inner`.
    fn write_tuple<T: StrictTuple>(
        self,
        inner: impl FnOnce(Self::TupleWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError>;

    /// Writes a named-field struct `T` via `inner`.
    fn write_struct<T: StrictStruct>(
        self,
        inner: impl FnOnce(Self::StructWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError>;

    /// Writes a unit struct or zero-sized unit type `T`.
    #[inline]
    fn write_unit<T: StrictType>(self) -> Result<Self, IoError> {
        Ok(self.register_primitive(Primitive::UNIT))
    }

    /// Convenience helper writing a single-field newtype `T` wrapping `value`.
    #[inline]
    fn write_newtype<T: StrictTuple>(self, value: &impl StrictType) -> Result<Self, IoError> {
        self.write_tuple::<T>(|writer| Ok(writer.write_field(value)?.complete()))
    }

    #[doc(hidden)]
    #[inline]
    fn register_tuple(
        self,
        inner: impl FnOnce(Self::TupleWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError> {
        Ok(self)
    }

    #[doc(hidden)]
    #[inline]
    fn register_primitive(self, prim: Primitive) -> Self { self }

    #[doc(hidden)]
    #[inline]
    fn register_array(self, ty: &impl StrictType, len: u16) -> Self { self }

    #[doc(hidden)]
    #[inline]
    fn register_unicode(self, sizing: Sizing) -> Self { self }

    #[doc(hidden)]
    #[inline]
    fn register_ascii(
        self,
        first: &impl StrictType,
        rest: &impl StrictType,
        sizing: Sizing,
    ) -> Self {
        self
    }

    #[doc(hidden)]
    #[inline]
    fn register_list(self, ty: &impl StrictType, sizing: Sizing) -> Self { self }

    #[doc(hidden)]
    #[inline]
    fn register_set(self, ty: &impl StrictType, sizing: Sizing) -> Self { self }

    #[doc(hidden)]
    #[inline]
    fn register_map(self, key: &impl StrictType, ty: &impl StrictType, sizing: Sizing) -> Self {
        self
    }
}

/// Schema definer for positional fields of a tuple variant inside a union.
pub trait DefineTuple: Sized {
    /// Enclosing builder returned when all tuple fields have been declared.
    type Parent: TypedParent;
    /// Appends a positional field of type `T` to the tuple definition.
    fn define_field<T: StrictType + StrictDumb>(self) -> Self;
    /// Finishes defining the tuple and returns the enclosing [`Self::Parent`].
    fn complete(self) -> Self::Parent;
}

/// Value and schema writer for positional fields of a tuple or tuple union variant.
pub trait WriteTuple: Sized {
    /// Enclosing writer returned when all tuple fields have been written.
    type Parent: TypedParent;
    /// Writes the next positional field `value`.
    fn write_field(self, value: &impl StrictType) -> Result<Self, IoError>;
    /// Finishes writing the tuple and returns the enclosing [`Self::Parent`].
    fn complete(self) -> Self::Parent;
}

/// Schema definer for named fields of a struct variant inside a union.
pub trait DefineStruct: Sized {
    /// Enclosing builder returned when all struct fields have been declared.
    type Parent: TypedParent;
    /// Appends a named field `name` of type `T` to the struct definition.
    fn define_field<T: StrictType + StrictDumb>(self, name: FieldName) -> Self;
    /// Finishes defining the struct and returns the enclosing [`Self::Parent`].
    fn complete(self) -> Self::Parent;
}

/// Value and schema writer for named fields of a struct or struct union variant.
pub trait WriteStruct: Sized {
    /// Enclosing writer returned when all struct fields have been written.
    type Parent: TypedParent;
    /// Writes named field `name` with `value` in declaration order.
    fn write_field(self, name: FieldName, value: &impl StrictType) -> Result<Self, IoError>;
    /// Finishes writing the struct and returns the enclosing [`Self::Parent`].
    fn complete(self) -> Self::Parent;
}

/// Schema definer declaring all variants of a primitive (unit-only) enum.
pub trait DefineEnum: Sized {
    /// Enclosing [`TypedWrite`] returned once the enum value is written.
    type Parent: TypedWrite;
    /// Writer transitioned into by [`Self::complete`] to record the active variant.
    type EnumWriter: WriteEnum<Parent = Self::Parent>;
    /// Declares a unit enum variant with `name`.
    fn define_variant(self, name: VariantName) -> Self;
    /// Finishes declaring all enum variants and transitions into [`Self::EnumWriter`].
    fn complete(self) -> Self::EnumWriter;
}

/// Value writer recording the active variant of a primitive (unit-only) enum.
pub trait WriteEnum: Sized {
    /// Enclosing [`TypedWrite`] returned once the enum variant is written.
    type Parent: TypedWrite;
    /// Writes the active enum variant identified by `name`.
    fn write_variant(self, name: VariantName) -> Result<Self, IoError>;
    /// Finishes writing the enum and returns [`Self::Parent`].
    fn complete(self) -> Self::Parent;
}

/// Schema definer declaring all variants of a tagged union before writing its active variant.
pub trait DefineUnion: Sized {
    /// Enclosing [`TypedWrite`] returned once the union value is written.
    type Parent: TypedWrite;
    /// Definer for tuple-style union variants.
    type TupleDefiner: DefineTuple<Parent = Self>;
    /// Definer for struct-style union variants.
    type StructDefiner: DefineStruct<Parent = Self>;
    /// Writer transitioned into by [`Self::complete`] to write the active union variant.
    type UnionWriter: WriteUnion<Parent = Self::Parent>;

    /// Declares a unit variant `name` carrying no payload.
    fn define_unit(self, name: VariantName) -> Self;
    /// Declares a single-field newtype variant `name` wrapping `T`.
    fn define_newtype<T: StrictType + StrictDumb>(self, name: VariantName) -> Self {
        self.define_tuple(name, |definer| definer.define_field::<T>().complete())
    }
    /// Declares a positional tuple variant `name` via `inner`.
    fn define_tuple(
        self,
        name: VariantName,
        inner: impl FnOnce(Self::TupleDefiner) -> Self,
    ) -> Self;
    /// Declares a named-field struct variant `name` via `inner`.
    fn define_struct(
        self,
        name: VariantName,
        inner: impl FnOnce(Self::StructDefiner) -> Self,
    ) -> Self;

    /// Finishes declaring all union variants and transitions into [`Self::UnionWriter`].
    fn complete(self) -> Self::UnionWriter;
}

/// Value writer recording the active variant and payload of a tagged union.
pub trait WriteUnion: Sized {
    /// Enclosing [`TypedWrite`] returned once the union value is written.
    type Parent: TypedWrite;
    /// Writer for tuple-style union variant payloads.
    type TupleWriter: WriteTuple<Parent = Self>;
    /// Writer for struct-style union variant payloads.
    type StructWriter: WriteStruct<Parent = Self>;

    /// Writes a unit union variant `name`.
    fn write_unit(self, name: VariantName) -> Result<Self, IoError>;
    /// Writes a single-field newtype union variant `name` with payload `value`.
    fn write_newtype(self, name: VariantName, value: &impl StrictType) -> Result<Self, IoError> {
        self.write_tuple(name, |writer| Ok(writer.write_field(value)?.complete()))
    }
    /// Writes a tuple union variant `name` via `inner`.
    fn write_tuple(
        self,
        name: VariantName,
        inner: impl FnOnce(Self::TupleWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError>;
    /// Writes a struct union variant `name` via `inner`.
    fn write_struct(
        self,
        name: VariantName,
        inner: impl FnOnce(Self::StructWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError>;

    /// Finishes writing the union and returns [`Self::Parent`].
    fn complete(self) -> Self::Parent;
}

/// Stateful helper validating field order and completeness when defining or writing structs and
/// tuples.
#[derive(Debug)]
pub struct StructWriter<P: TypedParent> {
    named_fields: Option<&'static [&'static str]>,
    tuple_fields: Option<u8>,
    parent: P,
    cursor: usize,
}

impl<P: TypedParent> StructWriter<P> {
    /// Creates a [`StructWriter`] configured to check fields against [`StrictStruct`] `T`.
    #[inline]
    pub fn structure<T: StrictStruct>(parent: P) -> Self {
        T::strict_check_fields();
        StructWriter {
            named_fields: Some(T::ALL_FIELDS),
            tuple_fields: None,
            parent,
            cursor: 0,
        }
    }

    /// Creates a [`StructWriter`] configured to check field count against [`StrictTuple`] `T`.
    #[inline]
    pub fn tuple<T: StrictTuple>(parent: P) -> Self {
        T::strict_check_fields();
        StructWriter {
            named_fields: None,
            tuple_fields: Some(T::FIELD_COUNT),
            parent,
            cursor: 0,
        }
    }

    /// Creates a [`StructWriter`] for an anonymous tuple (`tuple = true`) or anonymous struct
    /// variant (`tuple = false`).
    #[inline]
    pub fn unnamed(parent: P, tuple: bool) -> Self {
        StructWriter {
            named_fields: None,
            tuple_fields: if tuple { Some(0) } else { None },
            parent,
            cursor: 0,
        }
    }

    /// Returns `true` if this writer tracks positional tuple fields.
    #[inline]
    pub fn is_tuple(&self) -> bool { self.tuple_fields.is_some() }

    /// Returns `true` if this writer tracks named struct fields.
    #[inline]
    pub fn is_struct(&self) -> bool { !self.is_tuple() }

    /// Returns the expected or accumulated number of fields.
    #[inline]
    pub fn fields_count(&self) -> u8 {
        self.tuple_fields.unwrap_or_else(|| {
            self.named_fields
                .map(|f| f.len() as u8)
                .unwrap_or(self.cursor as u8)
        })
    }

    /// Unwraps and returns the inner parent writer without running completion assertions.
    #[inline]
    pub fn into_parent(self) -> P { self.parent }

    /// Applies `f` to the inner parent writer while preserving field-tracking state, returning the
    /// updated [`StructWriter`] alongside `f`'s auxiliary result `R`.
    #[inline]
    pub fn map_parent<R>(self, f: impl FnOnce(P) -> (P, R)) -> (Self, R) {
        let Self {
            named_fields,
            tuple_fields,
            parent,
            cursor,
        } = self;
        let (parent, res) = f(parent);
        (
            Self {
                named_fields,
                tuple_fields,
                parent,
                cursor,
            },
            res,
        )
    }

    #[inline]
    fn check_struct_field(&mut self, field: &FieldName) {
        debug_assert!(self.tuple_fields.is_none(), "using struct method on tuple");
        if let Some(fields) = self.named_fields {
            assert_eq!(
                fields.get(self.cursor),
                Some(&field.as_str()),
                "field '{field}' was not defined or is written out of order",
            );
        }
        self.cursor += 1;
    }

    #[inline]
    fn check_struct_complete(&self) {
        if let Some(fields) = self.named_fields {
            assert_eq!(
                self.cursor,
                fields.len(),
                "not all fields were written for struct"
            );
        } else {
            assert_ne!(self.cursor, 0, "struct does not have any fields written");
        }
    }

    #[inline]
    fn check_tuple_field(&mut self) {
        if let Some(count) = self.tuple_fields {
            if count > 0 {
                assert!(
                    self.cursor < count as usize,
                    "writing more unnamed fields to tuple than declared"
                );
            }
        } else {
            panic!("writing tuple field to struct");
        }
        self.cursor += 1;
    }

    #[inline]
    fn check_tuple_complete(&self) {
        assert_ne!(self.cursor, 0, "tuple does not have any fields written");
        if let Some(count) = self.tuple_fields
            && count > 0
        {
            assert_eq!(
                self.cursor, count as usize,
                "not all fields were written for tuple"
            );
        }
    }
}

impl<P: TypedParent> DefineStruct for StructWriter<P> {
    type Parent = P;

    #[inline]
    fn define_field<T: StrictType + StrictDumb>(mut self, _field: FieldName) -> Self {
        debug_assert!(
            self.tuple_fields.is_none(),
            "calling struct method on tuple"
        );
        self.cursor += 1;
        self
    }

    #[inline]
    fn complete(self) -> P {
        assert_ne!(self.cursor, 0, "struct does not have fields defined");
        self.parent
    }
}

impl<P: TypedParent> DefineTuple for StructWriter<P> {
    type Parent = P;

    #[inline]
    fn define_field<T: StrictType + StrictDumb>(mut self) -> Self {
        let count = self
            .tuple_fields
            .as_mut()
            .expect("calling tuple method on struct");
        *count = count
            .checked_add(1)
            .expect("tuple cannot contain more than 255 fields");
        self
    }

    #[inline]
    fn complete(self) -> P {
        assert_ne!(
            self.tuple_fields.expect("tuple defined as struct"),
            0,
            "tuple does not have fields defined"
        );
        self.parent
    }
}

impl<P: TypedParent> WriteStruct for StructWriter<P> {
    type Parent = P;

    #[inline]
    fn write_field(mut self, field: FieldName, _value: &impl StrictType) -> Result<Self, IoError> {
        self.check_struct_field(&field);
        Ok(self)
    }

    #[inline]
    fn complete(self) -> Self::Parent {
        self.check_struct_complete();
        self.parent
    }
}

impl<P: TypedParent> WriteTuple for StructWriter<P> {
    type Parent = P;

    #[inline]
    fn write_field(mut self, _value: &impl StrictType) -> Result<Self, IoError> {
        self.check_tuple_field();
        Ok(self)
    }

    #[inline]
    fn complete(self) -> Self::Parent {
        self.check_tuple_complete();
        self.parent
    }
}

/// Stateful helper validating variant declarations and single-variant writes for enums and unions.
#[derive(Clone, Debug, Default)]
pub struct UnionWriter {
    variants: BTreeMap<Variant, bool>,
    written: bool,
}

impl UnionWriter {
    /// Creates an empty no-op [`UnionWriter`] sink.
    #[inline]
    pub fn sink() -> Self { Self::default() }

    /// Creates a [`UnionWriter`] populated with all variants declared by [`StrictSum`] `T`.
    #[inline]
    pub fn with<T: StrictSum>() -> Self {
        T::strict_check_variants();
        let variants = T::ALL_VARIANTS
            .iter()
            .map(|(tag, name)| (Variant::named(*tag, VariantName::from_static(name)), false))
            .collect();
        UnionWriter {
            variants,
            written: false,
        }
    }

    /// Returns the map of declared [`Variant`]s to whether each variant has been defined.
    #[inline]
    pub fn variants(&self) -> &BTreeMap<Variant, bool> { &self.variants }

    /// Returns `true` once a variant value has been written.
    #[inline]
    pub fn is_written(&self) -> bool { self.written }

    /// Looks up the `u8` tag for variant `name`, panicking if `name` was not declared.
    #[inline]
    pub fn tag_by_name(&self, name: &VariantName) -> u8 {
        self.variants
            .keys()
            .find(|v| &v.name == name)
            .map(|v| v.tag)
            .unwrap_or_else(|| panic!("unknown variant `{name}` for union or enum"))
    }

    /// Marks variant `name` as defined, panicking if unknown or already defined.
    #[inline]
    pub fn define_variant(&mut self, name: VariantName) {
        let (_, defined) = self
            .variants
            .iter_mut()
            .find(|(v, _)| v.name == name)
            .unwrap_or_else(|| panic!("unknown variant `{name}` for union or enum"));
        assert!(
            !*defined,
            "variant `{name}` was already defined for union or enum"
        );
        *defined = true;
    }

    /// Asserts that at least one variant exists and every declared variant has been defined.
    #[inline]
    pub fn complete_definition(&self) {
        assert!(
            !self.variants.is_empty(),
            "union or enum does not have any variants defined"
        );
        assert!(
            self.variants.values().all(|defined| *defined),
            "union or enum has not defined all of its declared variants"
        );
    }

    /// Marks variant `name` as written, panicking if unknown or if a variant was already written.
    #[inline]
    pub fn write_variant(&mut self, name: VariantName) {
        assert!(
            !self.written,
            "multiple attempts to write variants of a union or enum"
        );
        let _ = self.tag_by_name(&name);
        self.written = true;
    }

    /// Asserts that exactly one variant value was written.
    #[inline]
    pub fn complete_write(&self) {
        assert!(
            self.written,
            "not a single variant is written for union or enum"
        );
    }
}

/// Raw untyped byte wrapper mapped to [`Primitive::BYTE`] (distinct from numeric `u8` /
/// [`Primitive::U8`]).
#[derive(
    Wrapper, WrapperMut, Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Default, From
)]
#[wrapper(Display, FromStr, Octal, BitOps)]
#[wrapper_mut(BitAssign)]
#[derive(StrictEncode, StrictDecode)]
#[strict_type(crate)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(transparent))]
pub struct Byte(u8);

impl StrictType for Byte {
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        Ok(writer.register_primitive(Primitive::BYTE))
    }
}
impl StrictProduct for Byte {}
impl StrictTuple for Byte {
    const FIELD_COUNT: u8 = 1;
}

impl StrictType for u8 {
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    const IS_U8: bool = true;

    #[inline]
    fn strict_name() -> Option<TypeName> { Some(tn!("U8")) }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        Ok(writer.register_primitive(Primitive::U8))
    }
}

macro_rules! impl_num_type {
    ($ty:ty, $id:ident) => {
        impl StrictType for $ty {
            const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;

            #[inline]
            fn strict_name() -> Option<TypeName> { Some(tn!(stringify!($id))) }

            #[inline]
            fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
                Ok(writer.register_primitive(Primitive::$id))
            }
        }
    };
}

impl_num_type!(u16, U16);
impl_num_type!(u24, U24);
impl_num_type!(u32, U32);
impl_num_type!(u40, U40);
impl_num_type!(u48, U48);
impl_num_type!(u56, U56);
impl_num_type!(u64, U64);
impl_num_type!(u128, U128);
impl_num_type!(u256, U256);
impl_num_type!(u512, U512);
impl_num_type!(u1024, U1024);

impl_num_type!(i8, I8);
impl_num_type!(i16, I16);
impl_num_type!(i32, I32);
impl_num_type!(i64, I64);
impl_num_type!(i128, I128);
impl_num_type!(i256, I256);
impl_num_type!(i512, I512);
impl_num_type!(i1024, I1024);

impl_num_type!(NonZeroU8, N8);
impl_num_type!(NonZeroU16, N16);
impl_num_type!(NonZeroU32, N32);
impl_num_type!(NonZeroU64, N64);
impl_num_type!(NonZeroU128, N128);

impl<T> StrictType for Box<T>
where T: StrictType
{
    const STRICT_LIB_NAME: &'static str = T::STRICT_LIB_NAME;

    #[inline]
    fn strict_name() -> Option<TypeName> { T::strict_name() }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        self.as_ref().strict_build(writer)
    }
}
impl<T> StrictSum for Box<T>
where T: StrictSum
{
    const ALL_VARIANTS: &'static [(u8, &'static str)] = T::ALL_VARIANTS;
    fn variant_name(&self) -> &'static str { self.as_ref().variant_name() }
}
impl<T> StrictProduct for Box<T>
where
    Self: StrictDumb,
    T: StrictProduct,
{
}
impl<T> StrictUnion for Box<T>
where
    Self: StrictDumb,
    T: StrictUnion,
{
}
impl<T> StrictTuple for Box<T>
where
    Self: StrictDumb,
    T: StrictTuple,
{
    const FIELD_COUNT: u8 = T::FIELD_COUNT;
}
impl<T> StrictStruct for Box<T>
where
    Self: StrictDumb,
    T: StrictStruct,
{
    const ALL_FIELDS: &'static [&'static str] = T::ALL_FIELDS;
}

impl<T> StrictType for Option<T>
where T: StrictType + StrictDumb
{
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        writer.write_union::<Self>(|u| {
            let u = u
                .define_unit(vname!("none"))
                .define_newtype::<T>(vname!("some"))
                .complete();
            Ok(match self {
                None => u.write_unit(vname!("none")),
                Some(val) => u.write_newtype(vname!("some"), val),
            }?
            .complete())
        })
    }
}
impl<T> StrictSum for Option<T>
where T: StrictType + StrictDumb
{
    const ALL_VARIANTS: &'static [(u8, &'static str)] = &[(0u8, "none"), (1u8, "some")];
    #[inline]
    fn variant_name(&self) -> &'static str {
        match self {
            None => "none",
            Some(_) => "some",
        }
    }
}
impl<T> StrictUnion for Option<T> where T: StrictType + StrictDumb {}

impl StrictType for () {
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        Ok(writer.register_primitive(Primitive::UNIT))
    }
}

macro_rules! impl_tuple {
    ($count:literal : $( $idx:tt => $ty:ident ),+ ) => {
        impl<$( $ty: StrictType ),+> StrictType for ( $( $ty, )+ ) {
            const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
            fn strict_name() -> Option<TypeName> { None }

            #[inline]
            fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
                writer.register_tuple(|w| {
                    Ok(w $( .write_field(&self.$idx)? )+ .complete())
                })
            }
        }
        impl<$( $ty: StrictType ),+> StrictProduct for ( $( $ty, )+ )
        where Self: StrictDumb
        {
        }
        impl<$( $ty: StrictType ),+> StrictTuple for ( $( $ty, )+ )
        where Self: StrictDumb
        {
            const FIELD_COUNT: u8 = $count;
        }
    };
}

impl_tuple!(1: 0 => A);
impl_tuple!(2: 0 => A, 1 => B);
impl_tuple!(3: 0 => A, 1 => B, 2 => C);
impl_tuple!(4: 0 => A, 1 => B, 2 => C, 3 => D);
impl_tuple!(5: 0 => A, 1 => B, 2 => C, 3 => D, 4 => E);
impl_tuple!(6: 0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F);
impl_tuple!(7: 0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G);
impl_tuple!(8: 0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G, 7 => H);
impl_tuple!(9: 0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G, 7 => H, 8 => I);
impl_tuple!(10: 0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G, 7 => H, 8 => I, 9 => J);
impl_tuple!(11: 0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G, 7 => H, 8 => I, 9 => J, 10 => K);
impl_tuple!(12: 0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G, 7 => H, 8 => I, 9 => J, 10 => K, 11 => L);

impl<T: StrictType, const LEN: usize> StrictType for [T; LEN] {
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        let len_u16 = const {
            assert!(
                LEN >= 1 && LEN <= u16::MAX as usize,
                "strict array length must be in 1..=u16::MAX"
            );
            LEN as u16
        };
        Ok(if T::IS_U8 {
            writer.register_array(&Byte::strict_dumb(), len_u16)
        } else {
            writer.register_array(&self[0], len_u16)
        })
    }
}

impl<T: StrictType + Copy, const LEN: usize, const REVERSE_STR: bool> StrictType
    for Array<T, LEN, REVERSE_STR>
{
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        self.as_inner().strict_build(writer)
    }
}

impl<const MIN_LEN: usize, const MAX_LEN: usize> StrictType for Confined<String, MIN_LEN, MAX_LEN> {
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        Ok(writer.register_unicode(Sizing::new(MIN_LEN as u64, MAX_LEN as u64)))
    }
}

impl<
    C: AsciiCharset + StrictType + StrictDumb,
    Rest: AsciiCharset + StrictType + StrictDumb,
    const MIN_LEN: usize,
    const MAX_LEN: usize,
> StrictType for Confined<AsciiString<C, Rest>, MIN_LEN, MAX_LEN>
{
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        let sizing = Sizing::new(MIN_LEN as u64, MAX_LEN as u64);
        Ok(writer.register_ascii(&C::strict_dumb(), &Rest::strict_dumb(), sizing))
    }
}

macro_rules! impl_confined_list {
    ($col:ident) => {
        impl<T: StrictType + StrictDumb, const MIN_LEN: usize, const MAX_LEN: usize> StrictType
            for Confined<$col<T>, MIN_LEN, MAX_LEN>
        {
            const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
            fn strict_name() -> Option<TypeName> { None }

            #[inline]
            fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
                let sizing = Sizing::new(MIN_LEN as u64, MAX_LEN as u64);
                Ok(if T::IS_U8 {
                    writer.register_list(&Byte::strict_dumb(), sizing)
                } else {
                    writer.register_list(&T::strict_dumb(), sizing)
                })
            }
        }
    };
}

impl_confined_list!(Vec);
impl_confined_list!(VecDeque);

impl<T: StrictType + StrictDumb + Ord, const MIN_LEN: usize, const MAX_LEN: usize> StrictType
    for Confined<BTreeSet<T>, MIN_LEN, MAX_LEN>
{
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        Ok(writer.register_set(
            &T::strict_dumb(),
            Sizing::new(MIN_LEN as u64, MAX_LEN as u64),
        ))
    }
}

impl<
    K: StrictType + StrictDumb + Ord,
    V: StrictType + StrictDumb,
    const MIN_LEN: usize,
    const MAX_LEN: usize,
> StrictType for Confined<BTreeMap<K, V>, MIN_LEN, MAX_LEN>
{
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        Ok(writer.register_map(
            &K::strict_dumb(),
            &V::strict_dumb(),
            Sizing::new(MIN_LEN as u64, MAX_LEN as u64),
        ))
    }
}

#[cfg(feature = "heapless")]
impl<
    T: StrictType + StrictDumb,
    const CAP: usize,
    L: heapless::LenType,
    const MIN_LEN: usize,
    const MAX_LEN: usize,
> StrictType for Confined<heapless::Vec<T, CAP, L>, MIN_LEN, MAX_LEN>
{
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        let sizing = Sizing::new(MIN_LEN as u64, MAX_LEN as u64);
        Ok(if T::IS_U8 {
            writer.register_list(&Byte::strict_dumb(), sizing)
        } else {
            writer.register_list(&T::strict_dumb(), sizing)
        })
    }
}

#[cfg(feature = "heapless")]
impl<T: StrictType + StrictDumb, const CAP: usize, const MIN_LEN: usize, const MAX_LEN: usize>
    StrictType for Confined<heapless::Deque<T, CAP>, MIN_LEN, MAX_LEN>
{
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        let sizing = Sizing::new(MIN_LEN as u64, MAX_LEN as u64);
        Ok(if T::IS_U8 {
            writer.register_list(&Byte::strict_dumb(), sizing)
        } else {
            writer.register_list(&T::strict_dumb(), sizing)
        })
    }
}

#[cfg(feature = "heapless")]
impl<const CAP: usize, L: heapless::LenType, const MIN_LEN: usize, const MAX_LEN: usize> StrictType
    for Confined<heapless::String<CAP, L>, MIN_LEN, MAX_LEN>
{
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        Ok(writer.register_unicode(Sizing::new(MIN_LEN as u64, MAX_LEN as u64)))
    }
}

#[cfg(feature = "heapless")]
impl<
    const CAP: usize,
    C: AsciiCharset + StrictType + StrictDumb,
    Rest: AsciiCharset + StrictType + StrictDumb,
    L: heapless::LenType,
> StrictType for HeaplessAscii<CAP, C, Rest, L>
{
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        let sizing = Sizing::new(0, CAP as u64);
        Ok(writer.register_ascii(&C::strict_dumb(), &Rest::strict_dumb(), sizing))
    }
}

#[cfg(feature = "heapless")]
impl<
    const CAP: usize,
    C: AsciiCharset + StrictType + StrictDumb,
    Rest: AsciiCharset + StrictType + StrictDumb,
    L: heapless::LenType,
    const MIN_LEN: usize,
    const MAX_LEN: usize,
> StrictType for Confined<HeaplessAscii<CAP, C, Rest, L>, MIN_LEN, MAX_LEN>
{
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        let sizing = Sizing::new(MIN_LEN as u64, MAX_LEN as u64);
        Ok(writer.register_ascii(&C::strict_dumb(), &Rest::strict_dumb(), sizing))
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::LibBuilder;

    struct NoopParent;
    impl TypedParent for NoopParent {}

    struct NoopUnion(NoopWriter);
    impl TypedParent for NoopUnion {}

    impl WriteUnion for NoopUnion {
        type Parent = NoopWriter;
        type TupleWriter = StructWriter<Self>;
        type StructWriter = StructWriter<Self>;

        fn write_unit(self, _name: VariantName) -> Result<Self, IoError> { Ok(self) }
        fn write_tuple(
            self,
            _name: VariantName,
            inner: impl FnOnce(Self::TupleWriter) -> Result<Self, IoError>,
        ) -> Result<Self, IoError> {
            inner(StructWriter::unnamed(self, true))
        }
        fn write_struct(
            self,
            _name: VariantName,
            inner: impl FnOnce(Self::StructWriter) -> Result<Self, IoError>,
        ) -> Result<Self, IoError> {
            inner(StructWriter::unnamed(self, false))
        }
        fn complete(self) -> Self::Parent { self.0 }
    }

    impl DefineUnion for NoopUnion {
        type Parent = NoopWriter;
        type TupleDefiner = StructWriter<Self>;
        type StructDefiner = StructWriter<Self>;
        type UnionWriter = NoopUnion;

        fn define_unit(self, _name: VariantName) -> Self { self }
        fn define_tuple(
            self,
            _name: VariantName,
            inner: impl FnOnce(Self::TupleDefiner) -> Self,
        ) -> Self {
            inner(StructWriter::unnamed(self, true))
        }
        fn define_struct(
            self,
            _name: VariantName,
            inner: impl FnOnce(Self::StructDefiner) -> Self,
        ) -> Self {
            inner(StructWriter::unnamed(self, false))
        }
        fn complete(self) -> Self::UnionWriter { self }
    }

    struct NoopWriter;
    impl TypedParent for NoopWriter {}
    impl TypedWrite for NoopWriter {
        type TupleWriter = StructWriter<Self>;
        type StructWriter = StructWriter<Self>;
        type UnionDefiner = NoopUnion;

        fn write_union<T: StrictUnion>(
            self,
            inner: impl FnOnce(Self::UnionDefiner) -> Result<Self, IoError>,
        ) -> Result<Self, IoError> {
            inner(NoopUnion(self))
        }
        fn write_enum<T: StrictEnum>(self, _value: T) -> Result<Self, IoError>
        where u8: From<T> {
            Ok(self)
        }
        fn write_tuple<T: StrictTuple>(
            self,
            inner: impl FnOnce(Self::TupleWriter) -> Result<Self, IoError>,
        ) -> Result<Self, IoError> {
            inner(StructWriter::tuple::<T>(self))
        }
        fn write_struct<T: StrictStruct>(
            self,
            inner: impl FnOnce(Self::StructWriter) -> Result<Self, IoError>,
        ) -> Result<Self, IoError> {
            inner(StructWriter::structure::<T>(self))
        }
    }

    #[test]
    fn default_typed_write_and_writer_state_helpers() {
        let w = NoopWriter
            .write_unit::<()>()
            .unwrap()
            .register_primitive(Primitive::U8)
            .register_array(&0u8, 4)
            .register_unicode(Sizing::U8)
            .register_ascii(&0u8, &0u8, Sizing::U8)
            .register_list(&0u8, Sizing::U8)
            .register_set(&0u8, Sizing::U8)
            .register_map(&0u8, &0u16, Sizing::U8);
        let w = w
            .register_tuple(|tw| Ok(WriteTuple::complete(WriteTuple::write_field(tw, &1u8)?)))
            .unwrap();

        // Exercise Option<u8>::Some(7) and Option<u8>::None through NoopWriter
        let w = Some(7u8).strict_build(w).unwrap();
        let w = None::<u8>.strict_build(w).unwrap();
        let w = w.write_enum(crate::stl::Bool::True).unwrap();
        let w = Byte(1).strict_build(w).unwrap();
        let w = w
            .write_union::<Option<u8>>(|u| {
                let u = u
                    .define_struct(vname!("some"), |d| {
                        DefineStruct::complete(DefineStruct::define_field::<u8>(d, fname!("v")))
                    })
                    .define_unit(vname!("none"));
                let u = DefineUnion::complete(u);
                let u = u.write_struct(vname!("some"), |sw| {
                    Ok(WriteStruct::complete(WriteStruct::write_field(
                        sw,
                        fname!("v"),
                        &1u8,
                    )?))
                })?;
                Ok(WriteUnion::complete(u))
            })
            .unwrap();
        assert_eq!(None::<u8>.variant_name(), "none");
        assert_eq!(Some(7u8).variant_name(), "some");
        assert_eq!(Box::new(Some(7u8)).variant_name(), "some");

        // StructWriter helpers
        let sw = StructWriter::unnamed(NoopParent, false);
        assert!(sw.is_struct());
        assert!(!sw.is_tuple());
        assert_eq!(sw.fields_count(), 0);
        let _ = sw.into_parent();

        let tw = StructWriter::unnamed(NoopParent, true);
        assert!(tw.is_tuple());
        assert!(!tw.is_struct());

        // UnionWriter helpers
        let sink = UnionWriter::sink();
        assert!(sink.variants().is_empty());
        assert!(!sink.is_written());

        let mut uw = UnionWriter::with::<Option<u8>>();
        assert_eq!(uw.variants().len(), 2);
        assert!(!uw.is_written());
        uw.define_variant(vname!("none"));
        uw.define_variant(vname!("some"));
        uw.complete_definition();
        uw.write_variant(vname!("some"));
        assert!(uw.is_written());
        uw.complete_write();

        // Confined<String>, Confined<VecDeque>, Array
        assert_eq!(Confined::<String, 0, 16>::strict_name(), None);
        let _ = Confined::<String, 0, 16>::default()
            .strict_build(NoopWriter)
            .unwrap();

        #[derive(Default, StrictType)]
        #[strict_type(lib = "TestBuilder", crate)]
        struct DequeAndArray {
            d_bytes: Confined<VecDeque<u8>, 0, 8>,
            d_u16: Confined<VecDeque<u16>, 0, 8>,
            arr: Array<u8, 4>,
        }
        let _ = DequeAndArray::default().strict_build(w).unwrap();
        let _ = NoopWriter
            .write_tuple::<Byte>(|tw| Ok(WriteTuple::complete(WriteTuple::write_field(tw, &0u8)?)))
            .unwrap();
        let lib = LibBuilder::with("TestBuilder", None)
            .transpile::<DequeAndArray>()
            .compile()
            .unwrap();
        assert!(lib.types.contains_key(&tn!("DequeAndArray")));
    }

    #[cfg(feature = "heapless")]
    #[test]
    fn heapless_vec_u16_deque_and_confined_ascii() {
        use crate::stl::{AlphaNum, AlphaUpper, std_stl};

        #[derive(StrictDumb, StrictType)]
        #[strict_type(
            lib = "TestHeaplessBuilder",
            dumb = Self {
                vec_u16: Confined::default(),
                deq_u8: Confined::default(),
                deq_u16: Confined::default(),
                conf_ascii: Confined::try_from(HeaplessAscii::try_from_str("Ab").unwrap()).unwrap(),
            },
            crate
        )]
        struct ExtraHeapless {
            vec_u16: Confined<heapless::Vec<u16, 4>, 0, 4>,
            deq_u8: Confined<heapless::Deque<u8, 4>, 0, 4>,
            deq_u16: Confined<heapless::Deque<u16, 4>, 0, 4>,
            conf_ascii: Confined<HeaplessAscii<8, AlphaUpper, AlphaNum>, 1, 8>,
        }

        let lib = LibBuilder::with("TestHeaplessBuilder", [std_stl().to_dependency_types()])
            .transpile::<ExtraHeapless>()
            .compile()
            .unwrap();
        assert!(lib.types.contains_key(&tn!("ExtraHeapless")));
    }

    #[test]
    #[should_panic(expected = "writing tuple field to struct")]
    fn struct_writer_tuple_field_on_struct_panics() {
        let sw = StructWriter::unnamed(NoopParent, false);
        let _ = WriteTuple::write_field(sw, &1u8);
    }

    #[test]
    #[should_panic(expected = "unknown variant `bogus`")]
    fn union_writer_unknown_tag_panics() {
        let uw = UnionWriter::with::<Option<u8>>();
        let _ = uw.tag_by_name(&vname!("bogus"));
    }

    #[test]
    #[should_panic(expected = "unknown variant `bogus`")]
    fn union_writer_define_unknown_panics() {
        let mut uw = UnionWriter::with::<Option<u8>>();
        uw.define_variant(vname!("bogus"));
    }
}
