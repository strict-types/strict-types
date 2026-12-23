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

pub const LIB_EMBEDDED: &str = "_";
pub const LIB_NAME_STD: &str = "Std";
pub const STRICT_TYPES_LIB: &str = "StrictTypes";

pub trait TypedParent: Sized {}

#[allow(unused_variables)]
pub trait TypedWrite: Sized {
    type TupleWriter: WriteTuple<Parent = Self>;
    type StructWriter: WriteStruct<Parent = Self>;
    type UnionDefiner: DefineUnion<Parent = Self>;

    fn write_union<T: StrictUnion>(
        self,
        inner: impl FnOnce(Self::UnionDefiner) -> Result<Self, IoError>,
    ) -> Result<Self, IoError>;

    fn write_enum<T: StrictEnum>(self, value: T) -> Result<Self, IoError>
    where u8: From<T>;

    fn write_tuple<T: StrictTuple>(
        self,
        inner: impl FnOnce(Self::TupleWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError>;

    fn write_struct<T: StrictStruct>(
        self,
        inner: impl FnOnce(Self::StructWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError>;

    #[inline]
    fn write_unit<T: StrictType>(self) -> Result<Self, IoError> {
        Ok(self.register_primitive(Primitive::UNIT))
    }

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

pub trait DefineTuple: Sized {
    type Parent: TypedParent;
    fn define_field<T: StrictType + StrictDumb>(self) -> Self;
    fn complete(self) -> Self::Parent;
}

pub trait WriteTuple: Sized {
    type Parent: TypedParent;
    fn write_field(self, value: &impl StrictType) -> Result<Self, IoError>;
    fn complete(self) -> Self::Parent;
}

pub trait DefineStruct: Sized {
    type Parent: TypedParent;
    fn define_field<T: StrictType + StrictDumb>(self, name: FieldName) -> Self;
    fn complete(self) -> Self::Parent;
}

pub trait WriteStruct: Sized {
    type Parent: TypedParent;
    fn write_field(self, name: FieldName, value: &impl StrictType) -> Result<Self, IoError>;
    fn complete(self) -> Self::Parent;
}

pub trait DefineEnum: Sized {
    type Parent: TypedWrite;
    type EnumWriter: WriteEnum<Parent = Self::Parent>;
    fn define_variant(self, name: VariantName) -> Self;
    fn complete(self) -> Self::EnumWriter;
}

pub trait WriteEnum: Sized {
    type Parent: TypedWrite;
    fn write_variant(self, name: VariantName) -> Result<Self, IoError>;
    fn complete(self) -> Self::Parent;
}

pub trait DefineUnion: Sized {
    type Parent: TypedWrite;
    type TupleDefiner: DefineTuple<Parent = Self>;
    type StructDefiner: DefineStruct<Parent = Self>;
    type UnionWriter: WriteUnion<Parent = Self::Parent>;

    fn define_unit(self, name: VariantName) -> Self;
    fn define_newtype<T: StrictType + StrictDumb>(self, name: VariantName) -> Self {
        self.define_tuple(name, |definer| definer.define_field::<T>().complete())
    }
    fn define_tuple(
        self,
        name: VariantName,
        inner: impl FnOnce(Self::TupleDefiner) -> Self,
    ) -> Self;
    fn define_struct(
        self,
        name: VariantName,
        inner: impl FnOnce(Self::StructDefiner) -> Self,
    ) -> Self;

    fn complete(self) -> Self::UnionWriter;
}

pub trait WriteUnion: Sized {
    type Parent: TypedWrite;
    type TupleWriter: WriteTuple<Parent = Self>;
    type StructWriter: WriteStruct<Parent = Self>;

    fn write_unit(self, name: VariantName) -> Result<Self, IoError>;
    fn write_newtype(self, name: VariantName, value: &impl StrictType) -> Result<Self, IoError> {
        self.write_tuple(name, |writer| Ok(writer.write_field(value)?.complete()))
    }
    fn write_tuple(
        self,
        name: VariantName,
        inner: impl FnOnce(Self::TupleWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError>;
    fn write_struct(
        self,
        name: VariantName,
        inner: impl FnOnce(Self::StructWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError>;

    fn complete(self) -> Self::Parent;
}

#[derive(Debug)]
pub struct StructWriter<P: TypedParent> {
    named_fields: Option<&'static [&'static str]>,
    tuple_fields: Option<u8>,
    parent: P,
    cursor: usize,
}

impl<P: TypedParent> StructWriter<P> {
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

    #[inline]
    pub fn unnamed(parent: P, tuple: bool) -> Self {
        StructWriter {
            named_fields: None,
            tuple_fields: if tuple { Some(0) } else { None },
            parent,
            cursor: 0,
        }
    }

    #[inline]
    pub fn is_tuple(&self) -> bool { self.tuple_fields.is_some() }

    #[inline]
    pub fn is_struct(&self) -> bool { !self.is_tuple() }

    #[inline]
    pub fn fields_count(&self) -> u8 {
        self.tuple_fields.unwrap_or_else(|| {
            self.named_fields
                .map(|f| f.len() as u8)
                .unwrap_or(self.cursor as u8)
        })
    }

    #[inline]
    pub fn into_parent(self) -> P { self.parent }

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

#[derive(Clone, Debug, Default)]
pub struct UnionWriter {
    variants: BTreeMap<Variant, bool>,
    written: bool,
}

impl UnionWriter {
    #[inline]
    pub fn sink() -> Self { Self::default() }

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

    #[inline]
    pub fn variants(&self) -> &BTreeMap<Variant, bool> { &self.variants }

    #[inline]
    pub fn is_written(&self) -> bool { self.written }

    #[inline]
    pub fn tag_by_name(&self, name: &VariantName) -> u8 {
        self.variants
            .keys()
            .find(|v| &v.name == name)
            .map(|v| v.tag)
            .unwrap_or_else(|| panic!("unknown variant `{name}` for union or enum"))
    }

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

    #[inline]
    pub fn write_variant(&mut self, name: VariantName) {
        assert!(
            !self.written,
            "multiple attempts to write variants of a union or enum"
        );
        let _ = self.tag_by_name(&name);
        self.written = true;
    }

    #[inline]
    pub fn complete_write(&self) {
        assert!(
            self.written,
            "not a single variant is written for union or enum"
        );
    }
}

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
