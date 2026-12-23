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

use alloc::string::{String, ToString};
use alloc::vec::Vec;
#[cfg(feature = "std")]
use std::io;

use amplify::confined::{Confined, ConfinedBlob};
use amplify::num::u24;

use crate::typify::{TypedVal, check_char_enum_bytes, typify_primitive};
use crate::value::{EnumTag, StrictNum};
use crate::{
    IoError, MaxLen, Primitive, SemId, SerializeError, Sizing, StrictEncode, StrictSerialize,
    StrictType, StrictVal, Ty, TypeName, TypeRef, TypeSystem, TypedWrite, WriteRaw,
};

trait ByteSink {
    type Error;
    fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), Self::Error>;
    fn invalid_data(msg: String) -> Self::Error;
    fn unsupported(msg: String) -> Self::Error;
}

#[derive(Clone, Eq, PartialEq, Debug, Display, Error)]
#[display(inner)]
struct ValueEncodeError(String);

impl ByteSink for Vec<u8> {
    type Error = SerializeError;

    #[inline]
    fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), Self::Error> {
        self.extend_from_slice(bytes);
        Ok(())
    }

    #[inline]
    fn invalid_data(msg: String) -> Self::Error { IoError::other(ValueEncodeError(msg)).into() }

    #[inline]
    fn unsupported(msg: String) -> Self::Error { IoError::other(ValueEncodeError(msg)).into() }
}

#[cfg(feature = "std")]
struct StdIoSink<'a, W: io::Write + ?Sized>(&'a mut W);

#[cfg(feature = "std")]
impl<W: io::Write + ?Sized> ByteSink for StdIoSink<'_, W> {
    type Error = io::Error;

    #[inline]
    fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), Self::Error> { self.0.write_all(bytes) }

    #[inline]
    fn invalid_data(msg: String) -> Self::Error { io::Error::new(io::ErrorKind::InvalidData, msg) }

    #[inline]
    fn unsupported(msg: String) -> Self::Error { io::Error::new(io::ErrorKind::Unsupported, msg) }
}

#[derive(Clone, Debug)]
pub struct SerializedType<const MAX_LEN: usize>(Confined<Vec<u8>, 0, MAX_LEN>);

#[doc(hidden)]
impl<const MAX_LEN: usize> StrictType for SerializedType<MAX_LEN> {
    const STRICT_LIB_NAME: &'static str = "";
    fn strict_name() -> Option<TypeName> { None }
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        Ok(writer.register_primitive(Primitive::UNIT))
    }
}
#[doc(hidden)]
impl<const MAX_LEN: usize> StrictEncode for SerializedType<MAX_LEN> {
    fn strict_encode<W: WriteRaw>(&self, mut writer: W) -> Result<W, IoError> {
        writer.write_raw::<MAX_LEN>(&self.0)?;
        Ok(writer)
    }
}
impl<const MAX_LEN: usize> StrictSerialize for SerializedType<MAX_LEN> {
    type MaxLen = MaxLen<MAX_LEN>;
}

impl TypeSystem {
    pub fn strict_serialize_value<const MAX_LEN: usize>(
        &self,
        typed: &TypedVal,
    ) -> Result<ConfinedBlob<0, MAX_LEN>, SerializeError> {
        let mut buf = Vec::new();
        self.strict_write_val(&typed.val, typed.orig.id, &mut buf)?;
        Confined::try_from(buf).map_err(SerializeError::from)
    }

    #[deprecated(since = "2.7.2", note = "use strict_serialize_value instead")]
    pub fn strict_serialize_type<const MAX_LEN: usize>(
        &self,
        typed: &TypedVal,
    ) -> Result<SerializedType<MAX_LEN>, SerializeError> {
        let mut buf = Vec::new();
        self.strict_write_val(&typed.val, typed.orig.id, &mut buf)?;
        Confined::try_from(buf)
            .map(SerializedType)
            .map_err(SerializeError::from)
    }

    #[cfg(feature = "std")]
    pub fn strict_write_value(
        &self,
        typed: &TypedVal,
        writer: &mut impl io::Write,
    ) -> Result<(), io::Error> {
        self.strict_write_val(&typed.val, typed.orig.id, &mut StdIoSink(writer))
    }

    #[cfg(feature = "std")]
    #[deprecated(since = "2.7.2", note = "use strict_write_value instead")]
    pub fn strict_write_type(
        &self,
        typed: &TypedVal,
        writer: &mut impl io::Write,
    ) -> Result<(), io::Error> {
        self.strict_write_val(&typed.val, typed.orig.id, &mut StdIoSink(writer))
    }

    fn strict_write_val<S: ByteSink>(
        &self,
        val: &StrictVal,
        sem_id: SemId,
        writer: &mut S,
    ) -> Result<(), S::Error> {
        let ty = if sem_id == SemId::unit() {
            &Ty::UNIT
        } else {
            self.find(sem_id).ok_or_else(|| {
                S::invalid_data(format!("type `{sem_id}` is absent from TypeSystem"))
            })?
        };
        self.strict_write_ty(val, ty, writer)
    }

    fn strict_write_ty<S: ByteSink>(
        &self,
        val: &StrictVal,
        ty: &Ty<SemId>,
        writer: &mut S,
    ) -> Result<(), S::Error> {
        let invalid = S::invalid_data;
        match (val, ty) {
            (StrictVal::Unit, Ty::Primitive(prim)) if *prim == Primitive::UNIT => {}
            (StrictVal::Number(num), Ty::Primitive(prim)) => {
                let checked = typify_primitive(*prim, *num).map_err(|e| invalid(e.to_string()))?;
                let bytes_count = prim.byte_size() as usize;
                match checked {
                    StrictNum::Uint(v) => {
                        writer.write_bytes(&v.to_le_bytes()[..bytes_count])?;
                    }
                    StrictNum::BigUint(v) => {
                        writer.write_bytes(&v.to_le_bytes()[..bytes_count])?;
                    }
                    StrictNum::Int(v) => {
                        writer.write_bytes(&v.to_le_bytes()[..bytes_count])?;
                    }
                    StrictNum::BigInt(v) => {
                        writer.write_bytes(&v.to_le_bytes()[..bytes_count])?;
                    }
                    StrictNum::Float(f) => match *prim {
                        Primitive::F32 => {
                            writer.write_bytes(&(f.to_f64() as f32).to_le_bytes())?;
                        }
                        Primitive::F64 => {
                            writer.write_bytes(&f.to_f64().to_le_bytes())?;
                        }
                        other => {
                            return Err(S::unsupported(format!(
                                "encoding {other} is not supported"
                            )));
                        }
                    },
                }
            }

            (StrictVal::String(s), Ty::UnicodeChar) => {
                if s.chars().count() != 1 {
                    return Err(invalid(format!(
                        "UnicodeChar requires exactly 1 scalar, got {}",
                        s.chars().count()
                    )));
                }
                writer.write_bytes(s.as_bytes())?;
            }
            (StrictVal::String(s), Ty::Enum(variants)) if ty.is_char_enum() => {
                if s.len() != 1 || !variants.has_tag(s.as_bytes()[0]) {
                    return Err(invalid(format!("invalid character `{s}` for char enum")));
                }
                writer.write_bytes(s.as_bytes())?;
            }
            (StrictVal::Bytes(vec), Ty::Array(id, len)) if id.is_byte() => {
                if vec.len() != *len as usize {
                    return Err(invalid(format!(
                        "byte array length mismatch: expected {len}, got {}",
                        vec.len()
                    )));
                }
                writer.write_bytes(vec)?;
            }
            (StrictVal::String(s), Ty::Array(id, len)) if id.is_unicode_char() => {
                if s.chars().count() != *len as usize {
                    return Err(invalid(format!(
                        "unicode char array length mismatch: expected {len}, got {}",
                        s.chars().count()
                    )));
                }
                writer.write_bytes(s.as_bytes())?;
            }
            (StrictVal::String(s), Ty::Array(id, len)) => {
                let Some(Ty::Enum(variants)) = self.find(*id) else {
                    return Err(invalid(format!("string given for non-char array `{ty}`")));
                };
                if !Ty::<SemId>::Enum(variants.clone()).is_char_enum()
                    || s.len() != *len as usize
                    || check_char_enum_bytes(variants, s).is_err()
                {
                    return Err(invalid(format!(
                        "invalid ASCII array value `{s}` for `{ty}`"
                    )));
                }
                writer.write_bytes(s.as_bytes())?;
            }
            (StrictVal::List(list), Ty::Array(sem_id, len)) => {
                if list.len() != *len as usize {
                    return Err(invalid(format!(
                        "array length mismatch: expected {len}, got {}",
                        list.len()
                    )));
                }
                for item in list {
                    self.strict_write_val(item, *sem_id, writer)?;
                }
            }

            (StrictVal::String(s), Ty::Tuple(fields))
                if self
                    .is_rstring(fields)
                    .map_err(|e| invalid(e.to_string()))? =>
            {
                let (rest_id, sizing) = self
                    .rstring_sizing(fields)
                    .map_err(|e| invalid(e.to_string()))?
                    .ok_or_else(|| invalid(s!("invalid rstring schema")))?;
                if !sizing.check(s.len()) {
                    return Err(invalid(format!(
                        "restricted ASCII string length {} out of bounds {sizing}",
                        s.len()
                    )));
                }
                let Some(Ty::Enum(first_vars)) = self.find(fields[0]) else {
                    return Err(invalid(s!("missing first rstring char enum")));
                };
                let Some(Ty::Enum(rest_vars)) = self.find(rest_id) else {
                    return Err(invalid(s!("missing rest rstring char enum")));
                };
                check_char_enum_bytes(first_vars, &s[..1]).map_err(|e| invalid(e.to_string()))?;
                check_char_enum_bytes(rest_vars, &s[1..]).map_err(|e| invalid(e.to_string()))?;
                let bytes_count = sizing.byte_size();
                let le_bytes = &(s.len() as u64).to_le_bytes()[0..bytes_count];
                writer.write_bytes(le_bytes)?;
                writer.write_bytes(s.as_bytes())?;
            }

            (StrictVal::Tuple(vals), Ty::Tuple(fields)) => {
                if vals.len() != fields.len() {
                    return Err(invalid(format!(
                        "tuple field count mismatch: expected {}, got {}",
                        fields.len(),
                        vals.len()
                    )));
                }
                for (val, sem_id) in vals.iter().zip(fields) {
                    self.strict_write_val(val, *sem_id, writer)?;
                }
            }
            (StrictVal::Struct(vals), Ty::Struct(fields)) => {
                if vals.len() != fields.len() {
                    return Err(invalid(format!(
                        "struct field count mismatch: expected {}, got {}",
                        fields.len(),
                        vals.len()
                    )));
                }

                for field in fields {
                    let fname = &field.name;
                    let Some(item) = vals.get(fname) else {
                        return Err(invalid(format!("missing field: {fname}")));
                    };
                    self.strict_write_val(item, field.ty, writer)?;
                }
            }
            (StrictVal::Enum(EnumTag::Ord(tag)), Ty::Enum(variants)) => {
                if !variants.has_tag(*tag) {
                    return Err(invalid(format!("unknown enum tag {tag}")));
                }
                writer.write_bytes(&[*tag])?;
            }
            (StrictVal::Enum(EnumTag::Name(tag)), Ty::Enum(variants)) => {
                let tag = variants
                    .tag_by_name(tag)
                    .ok_or_else(|| invalid(format!("unknown enum variant `{tag}`")))?;
                writer.write_bytes(&[tag])?;
            }
            (StrictVal::Union(EnumTag::Ord(tag), val), Ty::Union(variants)) => {
                let sem_id = variants
                    .ty_by_tag(*tag)
                    .ok_or_else(|| invalid(format!("unknown union tag {tag}")))?;
                writer.write_bytes(&[*tag])?;
                self.strict_write_val(val, *sem_id, writer)?;
            }
            (StrictVal::Union(EnumTag::Name(tag), val), Ty::Union(variants)) => {
                let (variant, sem_id) = variants
                    .by_name(tag)
                    .ok_or_else(|| invalid(format!("unknown union variant `{tag}`")))?;
                writer.write_bytes(&[variant.tag])?;
                self.strict_write_val(val, *sem_id, writer)?;
            }

            (StrictVal::String(s), Ty::List(id, sizing)) => {
                if !sizing.check(s.len()) {
                    return Err(invalid(format!(
                        "string length {} out of bounds {sizing}",
                        s.len()
                    )));
                }
                if !id.is_unicode_char() && !id.is_byte() {
                    let Some(Ty::Enum(variants)) = self.find(*id) else {
                        return Err(invalid(format!("string given for non-string list `{ty}`")));
                    };
                    check_char_enum_bytes(variants, s).map_err(|e| invalid(e.to_string()))?;
                }
                let bytes_count = sizing.byte_size();
                let le_bytes = &(s.len() as u64).to_le_bytes()[0..bytes_count];
                writer.write_bytes(le_bytes)?;
                writer.write_bytes(s.as_bytes())?;
            }
            (StrictVal::Bytes(s), Ty::List(id, sizing)) if id.is_byte() => {
                if !sizing.check(s.len()) {
                    return Err(invalid(format!(
                        "byte string length {} out of bounds {sizing}",
                        s.len()
                    )));
                }
                let bytes_count = sizing.byte_size();
                let le_bytes = &(s.len() as u64).to_le_bytes()[0..bytes_count];
                writer.write_bytes(le_bytes)?;
                writer.write_bytes(s)?;
            }
            (StrictVal::List(list), Ty::List(sem_id, sizing))
            | (StrictVal::Set(list), Ty::Set(sem_id, sizing)) => {
                if !sizing.check(list.len()) {
                    return Err(invalid(format!(
                        "collection length {} out of bounds {sizing}",
                        list.len()
                    )));
                }
                let bytes_count = sizing.byte_size();
                let le_bytes = &(list.len() as u64).to_le_bytes()[0..bytes_count];
                writer.write_bytes(le_bytes)?;
                for val in list {
                    self.strict_write_val(val, *sem_id, writer)?;
                }
            }
            (StrictVal::Map(list), Ty::Map(key_id, sem_id, sizing)) => {
                if !sizing.check(list.len()) {
                    return Err(invalid(format!(
                        "map length {} out of bounds {sizing}",
                        list.len()
                    )));
                }
                let bytes_count = sizing.byte_size();
                let le_bytes = &(list.len() as u64).to_le_bytes()[0..bytes_count];
                writer.write_bytes(le_bytes)?;
                for (key, val) in list {
                    self.strict_write_val(key, *key_id, writer)?;
                    self.strict_write_val(val, *sem_id, writer)?;
                }
            }

            (a, b) => {
                return Err(invalid(format!(
                    "value `{a}` does not match schema type `{b}`"
                )));
            }
        }

        Ok(())
    }
}

trait SizingExt {
    fn byte_size(&self) -> usize;
}

impl SizingExt for Sizing {
    fn byte_size(&self) -> usize {
        match self.max {
            one if one <= u8::MAX as u64 => 1,
            two if two <= u16::MAX as u64 => 2,
            three if three <= u24::MAX.to_u32() as u64 => 3,
            four if four <= u32::MAX as u64 => 4,
            _ => 8,
        }
    }
}
