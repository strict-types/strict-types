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

//! Reification module: reads & writes strict values from binary strict encodings.

use amplify::confined::{self, U16MAX as MAX16, U32MAX as MAX32, U64MAX};
use amplify::num::{u24, u40, u48, u56};
use indexmap::IndexMap;

use crate::typesys::{SymbolicSys, TypeSymbol, UnknownType};
use crate::typify::{TypeSpec, TypedVal};
use crate::value::Blob;
use crate::{
    AsciiString, DecodeError, DecodeRawLe, Primitive, ReadRaw, SemId, Sizing, StrictDecode,
    StrictReader, StrictVal, Ty, TypeRef, TypeSystem,
};

fn read_sizing_len(sizing: Sizing, reader: &mut impl ReadRaw) -> Result<usize, DecodeError> {
    let raw_len: u64 = if sizing.max <= u8::MAX as u64 {
        u64::from(u8::decode_raw_le(reader)?)
    } else if sizing.max <= u16::MAX as u64 {
        u64::from(u16::decode_raw_le(reader)?)
    } else if sizing.max <= u24::MAX.to_u32() as u64 {
        u64::from(u24::decode_raw_le(reader)?.to_u32())
    } else if sizing.max <= u32::MAX as u64 {
        u64::from(u32::decode_raw_le(reader)?)
    } else {
        u64::decode_raw_le(reader)?
    };
    if raw_len < sizing.min {
        return Err(confined::Error::Undersize {
            len: usize::try_from(raw_len).unwrap_or(usize::MAX),
            min_len: usize::try_from(sizing.min).unwrap_or(usize::MAX),
        }
        .into());
    }
    if raw_len > sizing.max {
        return Err(confined::Error::Oversize {
            len: usize::try_from(raw_len).unwrap_or(usize::MAX),
            max_len: usize::try_from(sizing.max).unwrap_or(usize::MAX),
        }
        .into());
    }
    usize::try_from(raw_len).map_err(|_| {
        DecodeError::from(confined::Error::Oversize {
            len: usize::MAX,
            max_len: usize::MAX,
        })
    })
}

#[derive(Clone, Eq, PartialEq, Debug, Display, Error, From)]
#[display(doc_comments)]
pub enum Error {
    /// unknown type `{0}`.
    TypeAbsent(TypeSpec),

    #[display(inner)]
    #[from]
    UnknownType(UnknownType),

    /// {0} is not yet implemented. Please update `strict_types` to the latest version.
    NotImplemented(String),

    #[display(inner)]
    #[from]
    Decode(DecodeError),

    /// data provided to reify operation are not entirely consumed during deserialization.
    NotEntirelyConsumed,
}

impl SymbolicSys {
    pub fn strict_deserialize_type(
        &self,
        spec: impl Into<TypeSpec>,
        data: &[u8],
    ) -> Result<TypedVal, Error> {
        let spec = spec.into();
        let sem_id = self
            .to_sem_id(spec.clone())
            .ok_or(Error::TypeAbsent(spec))?;
        self.as_types().strict_deserialize_type(sem_id, data)
    }

    pub fn strict_read_type(
        &self,
        spec: impl Into<TypeSpec>,
        d: &mut impl ReadRaw,
    ) -> Result<TypedVal, Error> {
        let spec = spec.into();
        let sem_id = self
            .to_sem_id(spec.clone())
            .ok_or(Error::TypeAbsent(spec))?;
        self.as_types().strict_read_type(sem_id, d)
    }
}

impl TypeSystem {
    fn strict_read_list(
        &self,
        len: usize,
        ty: SemId,
        d: &mut impl ReadRaw,
    ) -> Result<Vec<StrictVal>, Error> {
        let mut list = Vec::with_capacity(len.min(1024));
        for _ in 0..len {
            let item = self.strict_read_type(ty, d)?;
            list.push(item.val);
        }
        Ok(list)
    }

    fn strict_read_map(
        &self,
        len: usize,
        key_ty: SemId,
        ty: SemId,
        d: &mut impl ReadRaw,
    ) -> Result<Vec<(StrictVal, StrictVal)>, Error> {
        let mut list = Vec::with_capacity(len.min(1024));
        for _ in 0..len {
            let key = self.strict_read_type(key_ty, d)?;
            let item = self.strict_read_type(ty, d)?;
            list.push((key.val, item.val));
        }
        Ok(list)
    }

    pub fn strict_deserialize_type(&self, sem_id: SemId, data: &[u8]) -> Result<TypedVal, Error> {
        let mut cursor = StrictReader::in_memory::<MAX32>(data);
        let ty = self.strict_read_type(sem_id, &mut cursor)?;
        if !cursor.into_cursor().is_eof() {
            return Err(Error::NotEntirelyConsumed);
        }
        Ok(ty)
    }

    pub fn strict_read_type(
        &self,
        sem_id: SemId,
        mut d: &mut impl ReadRaw,
    ) -> Result<TypedVal, Error> {
        let spec = TypeSpec::from(sem_id);
        let ty = self
            .find(sem_id)
            .ok_or_else(|| Error::TypeAbsent(spec.clone()))?;

        let mut reader = StrictReader::with(d);

        let val = match ty {
            Ty::Primitive(prim) => {
                match *prim {
                    Primitive::UNIT => StrictVal::Unit,
                    Primitive::BYTE => StrictVal::num(u8::strict_decode(&mut reader)?),
                    Primitive::U8 => StrictVal::num(u8::strict_decode(&mut reader)?),
                    Primitive::U16 => StrictVal::num(u16::strict_decode(&mut reader)?),
                    Primitive::U24 => StrictVal::num(u24::strict_decode(&mut reader)?.to_u32()),
                    Primitive::U32 => StrictVal::num(u32::strict_decode(&mut reader)?),
                    Primitive::U40 => StrictVal::num(u40::strict_decode(&mut reader)?),
                    Primitive::U48 => StrictVal::num(u48::strict_decode(&mut reader)?),
                    Primitive::U56 => StrictVal::num(u56::strict_decode(&mut reader)?),
                    Primitive::U64 => StrictVal::num(u64::strict_decode(&mut reader)?),
                    // Primitive::U128 => StrictVal::num(u128::strict_decode(&mut reader)?),
                    Primitive::I8 => StrictVal::num(i8::strict_decode(&mut reader)?),
                    Primitive::I16 => StrictVal::num(i16::strict_decode(&mut reader)?),
                    // I24 => StrictVal::num(i24::strict_decode(&mut reader)?),
                    Primitive::I32 => StrictVal::num(i32::strict_decode(&mut reader)?),
                    Primitive::I64 => StrictVal::num(i64::strict_decode(&mut reader)?),
                    // Primitive::I128 => StrictVal::num(i128::strict_decode(&mut reader)?),
                    other => {
                        return Err(Error::NotImplemented(format!(
                            "loading {other} into a typed value is not yet implemented"
                        )));
                    }
                }
            }
            Ty::UnicodeChar => {
                let d = reader.unbox();
                let b0 = d.read_raw_array::<1>().map_err(DecodeError::from)?[0];
                let width = match b0 {
                    0x00..=0x7F => 1,
                    0xC2..=0xDF => 2,
                    0xE0..=0xEF => 3,
                    0xF0..=0xF4 => 4,
                    _ => {
                        return Err(DecodeError::DataIntegrityError(
                            "invalid UTF-8 leading byte for UnicodeChar",
                        )
                        .into());
                    }
                };
                let mut buf = [0u8; 4];
                buf[0] = b0;
                if width > 1 {
                    d.read_raw_buf::<3>(&mut buf[1..width])
                        .map_err(DecodeError::from)?;
                }
                let s = core::str::from_utf8(&buf[..width]).map_err(DecodeError::from)?;
                StrictVal::String(s.to_owned())
            }

            // ASCII strings:
            Ty::List(sem_id, sizing)
                if self
                    .find(*sem_id)
                    .ok_or_else(|| Error::TypeAbsent(spec.clone()))?
                    .is_char_enum() =>
            {
                let len = read_sizing_len(*sizing, &mut reader)?;
                let d = reader.unbox();
                let bytes = d.read_raw::<U64MAX>(len).map_err(DecodeError::from)?;
                let s = AsciiString::<crate::AsciiChar>::from_utf8(bytes)
                    .map_err(|err| DecodeError::from(err.ascii_error()))?;
                StrictVal::String(s.to_string())
            }
            // Restricted strings:
            Ty::Tuple(fields) if self.is_rstring(fields)? => {
                let (_, sizing) = self.rstring_sizing(fields)?.expect("checked in match");
                let len = read_sizing_len(sizing, &mut reader)?;
                let d = reader.unbox();
                let bytes = d.read_raw::<U64MAX>(len).map_err(DecodeError::from)?;
                let s = AsciiString::<crate::AsciiChar>::from_utf8(bytes)
                    .map_err(|err| DecodeError::from(err.ascii_error()))?;
                StrictVal::String(s.to_string())
            }

            Ty::Enum(variants) => {
                let tag = u8::strict_decode(&mut reader)?;
                let Some(name) = variants.name_by_tag(tag) else {
                    return Err(DecodeError::EnumTagNotKnown("__unnamed", tag).into());
                };
                StrictVal::enumer(name.clone())
            }
            Ty::Union(variants) => {
                let tag = u8::strict_decode(&mut reader)?;
                let Some((variant, ty)) = variants.by_tag(tag) else {
                    return Err(DecodeError::UnionTagNotKnown("__unnamed", tag).into());
                };
                let fields = self.strict_read_type(*ty, reader.unbox())?;
                StrictVal::union(variant.name.clone(), fields.val)
            }
            Ty::Tuple(reqs) => {
                let mut fields = Vec::with_capacity(reqs.len());
                let d = reader.unbox();
                for ty in reqs {
                    let checked = self.strict_read_type(*ty, d)?;
                    fields.push(checked.val);
                }
                StrictVal::tuple(fields)
            }
            Ty::Struct(reqs) => {
                let mut fields = IndexMap::with_capacity(reqs.len());
                let d = reader.unbox();
                for field in reqs {
                    let checked = self.strict_read_type(field.ty, d)?;
                    fields.insert(field.name.clone(), checked.val);
                }
                StrictVal::Struct(fields)
            }

            // Fixed-size arrays:
            Ty::Array(ty, len) if ty.is_byte() => {
                let d = reader.unbox();
                let buf = d
                    .read_raw::<MAX16>(*len as usize)
                    .map_err(DecodeError::from)?;
                StrictVal::Bytes(Blob(buf))
            }
            Ty::Array(ty, len) => {
                let mut list = Vec::<StrictVal>::with_capacity((*len as usize).min(1024));
                let d = reader.unbox();
                for _ in 0..*len {
                    let checked = self.strict_read_type(*ty, d)?;
                    list.push(checked.val);
                }
                StrictVal::List(list)
            }

            // Byte strings:
            Ty::List(ty, sizing) if ty.is_byte() => {
                let len = read_sizing_len(*sizing, &mut reader)?;
                let d = reader.unbox();
                let bytes = d.read_raw::<U64MAX>(len).map_err(DecodeError::from)?;
                StrictVal::Bytes(Blob(bytes))
            }

            // Unicode strings:
            Ty::List(ty, sizing) if ty.is_unicode_char() => {
                let len = read_sizing_len(*sizing, &mut reader)?;
                let d = reader.unbox();
                let bytes = d.read_raw::<U64MAX>(len).map_err(DecodeError::from)?;
                let s = String::from_utf8(bytes).map_err(DecodeError::from)?;
                StrictVal::String(s)
            }

            // Other lists:
            Ty::List(ty, sizing) => {
                let len = read_sizing_len(*sizing, &mut reader)?;
                d = reader.unbox();
                let list = self.strict_read_list(len, *ty, d)?;
                StrictVal::List(list)
            }
            // TODO: Find a way to check for the uniqueness of the set values
            Ty::Set(ty, sizing) => {
                let len = read_sizing_len(*sizing, &mut reader)?;
                d = reader.unbox();
                let list = self.strict_read_list(len, *ty, d)?;
                StrictVal::Set(list)
            }
            Ty::Map(key_id, id, sizing) => {
                let len = read_sizing_len(*sizing, &mut reader)?;
                d = reader.unbox();
                let list = self.strict_read_map(len, *key_id, *id, d)?;
                StrictVal::Map(list)
            }
        };

        Ok(TypedVal {
            val,
            orig: TypeSymbol::unnamed(sem_id),
        })
    }
}

#[cfg(test)]
mod test {
    use super::super::test_helpers::*;
    // use super::*;

    #[test]
    fn typify() {
        let sys = test_system();
        let value = ston!(name "Some name", ticker "TICK", precision svenum!(2));
        let checked = sys.typify(value, "TestLib.Nominal").unwrap();
        assert_eq!(
            format!("{}", checked.val),
            r#"name "Some name", ticker "TICK", precision twoDecimals"#
        );
    }

    #[test]
    fn unicode_char_and_unrestricted_ascii_decode() {
        use amplify::confined::{TinyAscii, TinyString};

        use crate::stl::std_stl;
        use crate::typesys::SystemBuilder;
        use crate::{LibBuilder, SemId, StrictReader, StrictSerialize, StrictVal, Ty, TypeLib};

        // Unrestricted TinyAscii (`Std.Ascii`) + TinyString (`Ty::UnicodeChar`) roundtrip
        #[derive(Clone, Eq, PartialEq, Debug, Default)]
        #[derive(StrictType, StrictEncode, StrictDecode, StrictSerialize)]
        #[strict_type(lib = "TestAsciiVal", max_len = 64, crate)]
        struct AsciiMsg {
            text: TinyAscii,
            note: TinyString,
        }

        let std = std_stl();
        let lib: TypeLib = LibBuilder::with("TestAsciiVal", [std.to_dependency_types()])
            .transpile::<AsciiMsg>()
            .compile()
            .unwrap();
        let sys = SystemBuilder::new()
            .import(lib)
            .unwrap()
            .import(std)
            .unwrap()
            .finalize()
            .unwrap();
        let msg = AsciiMsg {
            text: TinyAscii::try_from_str("hello\tascii").unwrap(),
            note: TinyString::try_from(s!("ok")).unwrap(),
        };
        let raw = msg.to_strict_serialized().unwrap();
        let decoded = sys
            .strict_deserialize_type("TestAsciiVal.AsciiMsg", &raw)
            .unwrap();
        assert_eq!(decoded.val, ston!(text "hello\tascii", note "ok"));

        // Direct Ty::UnicodeChar 1..=4 byte scalar decoding & invalid UTF-8 rejection
        let ts = sys.into_type_system();
        let u_id = Ty::<SemId>::UNICODE.sem_id_unnamed();
        for ch in ['A', 'ñ', '€', '🦀'] {
            let mut buf = [0u8; 4];
            let encoded = ch.encode_utf8(&mut buf);
            let got = ts
                .strict_deserialize_type(u_id, encoded.as_bytes())
                .unwrap();
            assert_eq!(got.val, StrictVal::String(ch.to_string()));
        }
        let mut bad = StrictReader::in_memory::<8>([0xFFu8]);
        assert!(ts.strict_read_type(u_id, &mut bad).is_err());

        // Confinement bounds on schema-driven deserialization (`NonEmptyString<32>` and `Ident`)
        let sys = test_system();
        assert!(
            sys.strict_deserialize_type("TestLib.Nominal", &[0x00, 0x01, b'A', 0x00])
                .is_err()
        );
        assert!(
            sys.strict_deserialize_type("TestLib.Nominal", &[0x01, b'T', 0x00, 0x00])
                .is_err()
        );
        assert!(
            sys.strict_deserialize_type("TestLib.Nominal", &[0x01, b'T', 0x01, b'A', 0x99])
                .is_err()
        );
    }
}
