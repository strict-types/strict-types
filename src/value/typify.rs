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

//! Checks strict values against provided strict type specification.

use alloc::boxed::Box;
use alloc::string::ToString;
use alloc::vec::Vec;

use amplify::ascii::{AsciiChar, AsciiError};
use amplify::confined::{ConfinedAsciiError, NonEmptyOrdSet};
use amplify::num::{i1024, u1024};

use super::{Blob, StrictVal};
use crate::ast::EnumVariants;
use crate::typesys::{SymbolicSys, TypeFqn, TypeSymbol, UnknownType};
use crate::value::val::StructMap;
use crate::value::{EnumTag, StrictNum};
use crate::{FieldName, NumCls, Primitive, SemId, Sizing, Ty, TypeRef, TypeSystem, VariantName};

#[derive(Clone, Eq, PartialEq, Hash, Debug, From, Display)]
#[display(inner)]
pub enum TypeSpec {
    #[from]
    SemId(SemId),

    #[from]
    #[from(&'static str)]
    // TODO: Add optional checkword suffix
    Fqn(TypeFqn /* , Option<CheckWords> */),
}

#[derive(Clone, Eq, PartialEq, Debug, Display)]
#[display("{val}@{orig}")]
pub struct TypedVal {
    pub(super) orig: TypeSymbol,
    pub(super) val: StrictVal,
}

impl TypedVal {
    pub fn as_orig(&self) -> &TypeSymbol { &self.orig }
    pub fn as_val(&self) -> &StrictVal { &self.val }
    pub fn unbox(self) -> StrictVal { self.val }
}

#[derive(Clone, Eq, PartialEq, Debug, Display, Error, From)]
#[display(doc_comments)]
pub enum Error {
    /// unknown type `{0}`.
    TypeAbsent(TypeSpec),

    #[display(inner)]
    #[from]
    UnknownType(UnknownType),

    /// numeric value `{value}` is out of bounds for primitive `{prim}`.
    ValueOutOfRange { prim: Primitive, value: StrictNum },

    /// collection `{0}` has size {1} which is out of type required bounds {2}.
    OutOfBounds(TypeSpec, usize, Sizing),

    /// invalid ASCII string "{0}".
    #[from]
    InvalidAsciiString(AsciiError),

    /// repeated value {1} in set `{0}`.
    RepeatedSetValue(TypeSpec, StrictVal),

    /// repeated key {1} in map `{0}`.
    RepeatedKeyValue(TypeSpec, StrictVal),

    /// type `{spec}` requires {expected} fields, while {found} fields were given.
    FieldNumberMismatch {
        spec: TypeSpec,
        expected: usize,
        found: usize,
    },

    /// unexpected field `{0}`.
    ExtraField(FieldName),

    /// value `{value}` doesn't match type requirements `{expected}`.
    TypeMismatch {
        value: StrictVal,
        expected: Ty<SemId>,
    },

    #[display(inner)]
    #[from]
    InvalidFieldName(ConfinedAsciiError),

    /// invalid enum tag `{0}`; allowed variants are {1}.
    EnumTagInvalid(EnumTag, EnumVariants),

    /// invalid union tag `{0}`; allowed variants are {1}.
    UnionTagInvalid(EnumTag, EnumVariants),

    /// mapping found where a structure value was expected.
    MapNotStructure,

    /// invalid optional structure {0}.
    InvalidOptional(StrictVal),
}

pub(crate) fn check_char_enum_bytes(variants: &EnumVariants, s: &str) -> Result<(), AsciiError> {
    for (pos, b) in s.bytes().enumerate() {
        let ch = AsciiChar::try_from(b).map_err(|cause| AsciiError { pos, cause })?;
        if !variants.has_tag(b) {
            let cause = crate::stl::Alpha::try_from(ch)
                .err()
                .or_else(|| crate::stl::Dec::try_from(ch).err())
                .expect("Alpha and Dec are disjoint charsets");
            return Err(AsciiError { pos, cause });
        }
    }
    Ok(())
}

pub(crate) fn typify_primitive(prim: Primitive, num: StrictNum) -> Result<StrictNum, Error> {
    if prim == Primitive::UNIT || prim == Primitive::RESERVED || prim.is_float_reserved() {
        return Err(Error::ValueOutOfRange { prim, value: num });
    }
    if prim == Primitive::BYTE {
        return match num {
            StrictNum::Uint(v) if v <= u8::MAX as u64 => Ok(StrictNum::Uint(v)),
            StrictNum::Int(v) if (0..=u8::MAX as i64).contains(&v) => Ok(StrictNum::Uint(v as u64)),
            other => Err(Error::ValueOutOfRange { prim, value: other }),
        };
    }

    let info = prim.info();
    let bytes = info.byte_size() as usize;
    match info.ty {
        NumCls::Unsigned | NumCls::NonZero => {
            let non_zero = info.ty == NumCls::NonZero;
            if bytes <= 8 {
                let max = if bytes == 8 {
                    u64::MAX
                } else {
                    (1u64 << (bytes * 8)) - 1
                };
                let v = match num {
                    StrictNum::Uint(v) => v,
                    StrictNum::Int(v) if v >= 0 => v as u64,
                    StrictNum::BigUint(v) => {
                        let le = v.to_le_bytes();
                        if le[8..].iter().any(|b| *b != 0) {
                            return Err(Error::ValueOutOfRange { prim, value: num });
                        }
                        u64::from_le_bytes(le[..8].try_into().expect("8 bytes"))
                    }
                    other => return Err(Error::ValueOutOfRange { prim, value: other }),
                };
                if v > max || (non_zero && v == 0) {
                    return Err(Error::ValueOutOfRange { prim, value: num });
                }
                Ok(StrictNum::Uint(v))
            } else if bytes <= 128 {
                let v = match num {
                    StrictNum::Uint(v) => u1024::from(v),
                    StrictNum::Int(v) if v >= 0 => u1024::from(v as u64),
                    StrictNum::BigUint(v) => v,
                    other => return Err(Error::ValueOutOfRange { prim, value: other }),
                };
                let le = v.to_le_bytes();
                if le[bytes..].iter().any(|b| *b != 0)
                    || (non_zero && le[..bytes].iter().all(|b| *b == 0))
                {
                    return Err(Error::ValueOutOfRange { prim, value: num });
                }
                Ok(StrictNum::BigUint(v))
            } else {
                Err(Error::ValueOutOfRange { prim, value: num })
            }
        }
        NumCls::Signed => {
            if bytes <= 8 {
                let bits = bytes * 8;
                let (min, max) = if bits == 64 {
                    (i64::MIN, i64::MAX)
                } else {
                    (-(1i64 << (bits - 1)), (1i64 << (bits - 1)) - 1)
                };
                let v = match num {
                    StrictNum::Int(v) => v,
                    StrictNum::Uint(v) => {
                        i64::try_from(v).map_err(|_| Error::ValueOutOfRange { prim, value: num })?
                    }
                    StrictNum::BigInt(v) => {
                        let le = v.to_le_bytes();
                        let sign_fill = if le[7] & 0x80 != 0 { 0xFF } else { 0x00 };
                        if le[8..].iter().any(|b| *b != sign_fill) {
                            return Err(Error::ValueOutOfRange { prim, value: num });
                        }
                        i64::from_le_bytes(le[..8].try_into().expect("8 bytes"))
                    }
                    other => return Err(Error::ValueOutOfRange { prim, value: other }),
                };
                if !(min..=max).contains(&v) {
                    return Err(Error::ValueOutOfRange { prim, value: num });
                }
                Ok(StrictNum::Int(v))
            } else if bytes <= 128 {
                let v = match num {
                    StrictNum::Int(v) => i1024::from(v),
                    StrictNum::Uint(v) => i1024::from(v),
                    StrictNum::BigInt(v) => v,
                    StrictNum::BigUint(v) => {
                        let le = v.to_le_bytes();
                        if le[127] & 0x80 != 0 {
                            return Err(Error::ValueOutOfRange { prim, value: num });
                        }
                        i1024::from_le_bytes(le)
                    }
                    other => return Err(Error::ValueOutOfRange { prim, value: other }),
                };
                let le = v.to_le_bytes();
                let sign_fill = if le[bytes - 1] & 0x80 != 0 {
                    0xFF
                } else {
                    0x00
                };
                if le[bytes..].iter().any(|b| *b != sign_fill) {
                    return Err(Error::ValueOutOfRange { prim, value: num });
                }
                Ok(StrictNum::BigInt(v))
            } else {
                Err(Error::ValueOutOfRange { prim, value: num })
            }
        }
        NumCls::Float => match (prim, num) {
            (Primitive::F32, StrictNum::Float(f)) if (f.to_f64() as f32).is_finite() => {
                Ok(StrictNum::Float(f))
            }
            (Primitive::F64, StrictNum::Float(f)) => Ok(StrictNum::Float(f)),
            (_, other) => Err(Error::ValueOutOfRange { prim, value: other }),
        },
    }
}

impl SymbolicSys {
    pub fn typify(&self, val: StrictVal, spec: impl Into<TypeSpec>) -> Result<TypedVal, Error> {
        let spec = spec.into();
        let sem_id = self
            .to_sem_id(spec.clone())
            .ok_or(Error::TypeAbsent(spec))?;
        self.as_types().typify(val, sem_id)
    }
}

impl TypeSystem {
    #[inline]
    pub fn find(&self, sem_id: SemId) -> Option<&Ty<SemId>> { self.get(sem_id) }

    pub fn typify(&self, val: StrictVal, sem_id: SemId) -> Result<TypedVal, Error> {
        let spec = TypeSpec::from(sem_id);
        let ty = if sem_id == SemId::unit() {
            &Ty::UNIT
        } else {
            self.find(sem_id)
                .ok_or_else(|| Error::TypeAbsent(spec.clone()))?
        };
        let val = match (val, ty) {
            // Primitive direct matches:
            (val @ StrictVal::Unit, Ty::Primitive(prim)) if *prim == Primitive::UNIT => val,
            (StrictVal::Tuple(fields), Ty::Primitive(prim))
                if *prim == Primitive::UNIT && fields.is_empty() =>
            {
                StrictVal::Unit
            }
            (StrictVal::Struct(fields), Ty::Primitive(prim))
                if *prim == Primitive::UNIT && fields.is_empty() =>
            {
                StrictVal::Unit
            }
            (StrictVal::List(items), Ty::Primitive(prim))
                if *prim == Primitive::UNIT && items.is_empty() =>
            {
                StrictVal::Unit
            }
            (StrictVal::Map(items), Ty::Primitive(prim))
                if *prim == Primitive::UNIT && items.is_empty() =>
            {
                StrictVal::Unit
            }

            (StrictVal::Number(num), Ty::Primitive(prim)) => {
                StrictVal::Number(typify_primitive(*prim, num)?)
            }

            // Collection bounds check:
            (StrictVal::Bytes(s), Ty::Array(id, len))
                if id.is_byte() && s.len() != *len as usize =>
            {
                return Err(Error::OutOfBounds(
                    spec,
                    s.len(),
                    Sizing::fixed(*len as u64),
                ));
            }
            (StrictVal::String(s), Ty::Array(id, len))
                if id.is_unicode_char() && s.chars().count() != *len as usize =>
            {
                return Err(Error::OutOfBounds(
                    spec,
                    s.chars().count(),
                    Sizing::fixed(*len as u64),
                ));
            }
            (StrictVal::String(s), Ty::Array(id, len))
                if self.find(*id).is_some_and(Ty::is_char_enum) && s.len() != *len as usize =>
            {
                return Err(Error::OutOfBounds(
                    spec,
                    s.len(),
                    Sizing::fixed(*len as u64),
                ));
            }
            (StrictVal::List(s), Ty::Array(_, len)) if s.len() != *len as usize => {
                return Err(Error::OutOfBounds(
                    spec,
                    s.len(),
                    Sizing::fixed(*len as u64),
                ));
            }
            (StrictVal::String(s), Ty::List(_, sizing)) if !sizing.check(s.len()) => {
                return Err(Error::OutOfBounds(spec, s.len(), *sizing));
            }
            (StrictVal::Bytes(s), Ty::List(_, sizing)) if !sizing.check(s.len()) => {
                return Err(Error::OutOfBounds(spec, s.len(), *sizing));
            }
            (StrictVal::List(s), Ty::List(_, sizing)) | (StrictVal::Set(s), Ty::Set(_, sizing))
                if !sizing.check(s.len()) =>
            {
                return Err(Error::OutOfBounds(spec, s.len(), *sizing));
            }
            (StrictVal::Map(s), Ty::Map(_, _, sizing)) if !sizing.check(s.len()) => {
                return Err(Error::OutOfBounds(spec, s.len(), *sizing));
            }

            // Ascii or other sub-byte character
            (StrictVal::String(s), Ty::Enum(en))
                if ty.is_char_enum() && s.len() == 1 && en.has_tag(s.as_bytes()[0]) =>
            {
                StrictVal::String(s)
            }
            // Unicode character
            (StrictVal::String(s), ty @ Ty::UnicodeChar)
                if ty.is_unicode_char() && s.chars().count() == 1 =>
            {
                StrictVal::String(s)
            }

            (val @ StrictVal::Bytes(_), Ty::Array(id, _)) if id.is_byte() => val,
            (StrictVal::String(s), Ty::Array(id, _)) if id.is_unicode_char() => {
                StrictVal::String(s)
            }
            (StrictVal::String(s), Ty::Array(id, _))
                if self.find(*id).is_some_and(Ty::is_char_enum) =>
            {
                let Some(Ty::Enum(variants)) = self.find(*id) else {
                    unreachable!()
                };
                check_char_enum_bytes(variants, &s)?;
                StrictVal::String(s)
            }
            (StrictVal::List(s), Ty::Array(id, _)) => {
                let mut new = Vec::with_capacity(s.len());
                for item in s {
                    let checked = self.typify(item, *id)?;
                    new.push(checked.val);
                }
                StrictVal::List(new)
            }

            // Confined ASCII string with distinct first-character charset
            (StrictVal::String(s), Ty::Tuple(fields)) if self.is_rstring(fields)? => {
                let (rest_id, sizing) =
                    self.rstring_sizing(fields)?.expect("checked by is_rstring");
                if !sizing.check(s.len()) {
                    return Err(Error::OutOfBounds(spec, s.len(), sizing));
                }
                let Some(Ty::Enum(first_vars)) = self.find(fields[0]) else {
                    unreachable!("checked by is_rstring")
                };
                let Some(Ty::Enum(rest_vars)) = self.find(rest_id) else {
                    unreachable!("checked by is_rstring")
                };
                check_char_enum_bytes(first_vars, &s[..1])?;
                check_char_enum_bytes(rest_vars, &s[1..]).map_err(|mut e| {
                    e.pos += 1;
                    e
                })?;
                StrictVal::String(s)
            }

            // Collection items type checks:
            (val @ StrictVal::Bytes(_), Ty::List(id, _)) if id.is_byte() => val,
            (val @ StrictVal::String(_), Ty::List(id, _)) if id.is_unicode_char() => val,
            (StrictVal::String(s), Ty::List(id, _)) if id.is_byte() => {
                StrictVal::Bytes(Blob(s.into_bytes()))
            }
            (StrictVal::String(s), Ty::List(id, _))
                if self.find(*id).is_some_and(Ty::is_char_enum) =>
            {
                let Some(Ty::Enum(variants)) = self.find(*id) else {
                    unreachable!()
                };
                check_char_enum_bytes(variants, &s)?;
                StrictVal::String(s)
            }
            (StrictVal::List(s), Ty::List(id, _)) => {
                let mut new = Vec::with_capacity(s.len());
                for item in s {
                    let checked = self.typify(item, *id)?;
                    new.push(checked.val);
                }
                StrictVal::List(new)
            }
            (StrictVal::Set(s), Ty::Set(id, _)) => {
                let mut new = Vec::with_capacity(s.len());
                for item in s {
                    let checked = self.typify(item, *id)?;
                    if new.contains(&checked.val) {
                        return Err(Error::RepeatedSetValue(spec, checked.val));
                    }
                    new.push(checked.val);
                }
                StrictVal::Set(new)
            }
            (StrictVal::Map(s), Ty::Map(key_id, id, _)) => {
                let mut new = Vec::<(StrictVal, StrictVal)>::with_capacity(s.len());
                for (key, item) in s {
                    let checked_key = self.typify(key, *key_id)?;
                    let checked_val = self.typify(item, *id)?;
                    if new.iter().any(|(k, _)| k == &checked_key.val) {
                        return Err(Error::RepeatedKeyValue(spec, checked_key.val));
                    }
                    new.push((checked_key.val, checked_val.val));
                }
                StrictVal::Map(new)
            }

            // Enums:
            (StrictVal::Enum(tag), Ty::Enum(variants)) => {
                let vname = match &tag {
                    EnumTag::Name(name) => variants.tag_by_name(name).map(|_| name),
                    EnumTag::Ord(ord) => variants.name_by_tag(*ord),
                };
                match vname {
                    None => return Err(Error::EnumTagInvalid(tag, variants.clone())),
                    Some(name) => StrictVal::enumer(name.clone()),
                }
            }
            (StrictVal::String(s), Ty::Enum(variants)) => {
                if let Ok(vname) = VariantName::try_from(s.clone()) {
                    if !variants.has_name(&vname) {
                        return Err(Error::EnumTagInvalid(vname.into(), variants.clone()));
                    }
                    StrictVal::enumer(vname)
                } else {
                    return Err(Error::TypeMismatch {
                        value: StrictVal::String(s),
                        expected: ty.clone(),
                    });
                }
            }
            (StrictVal::Number(StrictNum::Uint(tag)), Ty::Enum(variants)) if tag < 0x100 => {
                let tag = tag as u8;
                let vname = variants.name_by_tag(tag);
                match vname {
                    None => return Err(Error::EnumTagInvalid(tag.into(), variants.clone())),
                    Some(name) => StrictVal::enumer(name.clone()),
                }
            }
            (StrictVal::Union(tag, content), Ty::Union(vars_req)) => {
                let Some(id) = (match &tag {
                    EnumTag::Name(name) => vars_req.ty_by_name(name),
                    EnumTag::Ord(ord) => vars_req.ty_by_tag(*ord),
                }) else {
                    return Err(Error::UnionTagInvalid(
                        tag,
                        NonEmptyOrdSet::from_iter_checked(vars_req.keys().cloned()).into(),
                    ));
                };
                let checked = self.typify(*content, *id)?;
                StrictVal::Union(tag, Box::new(checked.val))
            }

            // Field count check:
            (StrictVal::Tuple(fields), Ty::Tuple(fields_req))
                if fields.len() != fields_req.len() =>
            {
                return Err(Error::FieldNumberMismatch {
                    spec,
                    expected: fields_req.len(),
                    found: fields.len(),
                });
            }
            (StrictVal::Struct(fields), Ty::Struct(fields_req))
                if fields.len() != fields_req.len() =>
            {
                return Err(Error::FieldNumberMismatch {
                    spec,
                    expected: fields_req.len(),
                    found: fields.len(),
                });
            }

            // Check specific field types:
            (StrictVal::Tuple(s) | StrictVal::List(s), Ty::Tuple(fields_req)) => {
                let mut new = Vec::with_capacity(s.len());
                for (item, id) in s.into_iter().zip(fields_req) {
                    let checked = self.typify(item, *id)?;
                    new.push(checked.val);
                }
                StrictVal::Tuple(new)
            }
            (StrictVal::Struct(s), Ty::Struct(fields_req)) => {
                let mut new = StructMap::with_capacity_and_hasher(s.len(), default!());
                for (fname, item) in s.into_iter() {
                    let Some(field) = fields_req.ty_by_name(&fname) else {
                        return Err(Error::ExtraField(fname));
                    };
                    let checked = self.typify(item, *field)?;
                    new.insert(fname, checked.val);
                }
                if new.len() != fields_req.len() {
                    return Err(Error::FieldNumberMismatch {
                        spec,
                        expected: fields_req.len(),
                        found: new.len(),
                    });
                }
                StrictVal::Struct(new)
            }
            (StrictVal::Map(s), Ty::Struct(fields_req)) => {
                let mut raw = StructMap::with_capacity_and_hasher(s.len(), default!());
                for (fname, item) in s.into_iter() {
                    let StrictVal::String(fname_str) = fname else {
                        return Err(Error::MapNotStructure);
                    };
                    let fname = FieldName::try_from(fname_str)?;
                    if fields_req.ty_by_name(&fname).is_none() {
                        return Err(Error::ExtraField(fname));
                    }
                    if raw.contains_key(&fname) {
                        return Err(Error::RepeatedKeyValue(
                            spec,
                            StrictVal::String(fname.to_string()),
                        ));
                    }
                    raw.insert(fname, item);
                }
                if raw.len() != fields_req.len() {
                    return Err(Error::FieldNumberMismatch {
                        spec,
                        expected: fields_req.len(),
                        found: raw.len(),
                    });
                }
                let mut new = StructMap::with_capacity_and_hasher(fields_req.len(), default!());
                for field in fields_req {
                    let item = raw.swap_remove(&field.name).expect("length verified");
                    let checked = self.typify(item, field.ty)?;
                    new.insert(field.name.clone(), checked.val);
                }
                StrictVal::Struct(new)
            }

            // Optional
            (StrictVal::Unit, ty @ Ty::Union(_)) if ty.is_option() => {
                // this is `None`
                StrictVal::union("none", ())
            }
            (StrictVal::Tuple(mut tuple), ty @ Ty::Union(fields))
                if ty.is_option() && tuple.len() == 2 =>
            {
                let content = *fields.ty_by_tag(1).expect("optional always have `Some`");
                if tuple[0] == StrictVal::String(s!("none")) && tuple[1] == StrictVal::Unit {
                    StrictVal::union("none", StrictVal::Unit)
                } else if tuple[0] == StrictVal::String(s!("some")) {
                    let inner = self
                        .typify(tuple.pop().expect("two elements"), content)?
                        .val;
                    StrictVal::union("some", inner)
                } else {
                    return Err(Error::InvalidOptional(StrictVal::Tuple(tuple)));
                }
            }
            (val, ty @ Ty::Union(fields)) if ty.is_option() => {
                // this is `Some`
                let content = *fields.ty_by_tag(1).expect("optional always have `Some`");
                let inner = self.typify(val, content)?.val;
                StrictVal::union("some", inner)
            }

            // Newtype wrapper
            (val, Ty::Tuple(fields)) if fields.len() == 1 => {
                let inner = self.typify(val, fields[0])?.val;
                StrictVal::Tuple(vec![inner])
            }

            (val, ty) => {
                return Err(Error::TypeMismatch {
                    value: val,
                    expected: ty.clone(),
                });
            }
        };
        Ok(TypedVal {
            orig: TypeSymbol::unnamed(sem_id),
            val,
        })
    }
}

#[cfg(test)]
mod test {
    use amplify::confined::U32MAX as MAX32;

    use super::super::test_helpers::*;
    use crate::{StrictReader, StrictSerialize};

    #[test]
    fn load() {
        let sys = test_system();
        let nominal = Nominal::with("TICK", "Some name", 2);
        let value =
            ston!(name "Some name", ticker svnewtype!("TICK"), precision svenum!(twoDecimals));

        let data = nominal.to_strict_serialized().unwrap();
        let mut reader = StrictReader::in_memory::<MAX32>(data);
        let loaded = sys
            .strict_read_type("TestLib.Nominal", &mut reader)
            .unwrap();
        assert_eq!(loaded.val, value);
    }
}
