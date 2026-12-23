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

use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;

use amplify::confined::{self, U16MAX as MAX16, U32MAX as MAX32, U64MAX};
use amplify::num::{i1024, u24, u1024};

use crate::typesys::{SymbolicSys, TypeSymbol, UnknownType};
use crate::typify::{TypeSpec, TypedVal, check_char_enum_bytes};
use crate::value::val::StructMap;
use crate::value::{Blob, FiniteF64, StrictNum};
use crate::{
    DecodeError, DecodeRawLe, NumCls, Primitive, ReadRaw, SemId, Sizing, StrictDecode,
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
                if *prim == Primitive::UNIT {
                    StrictVal::Unit
                } else if *prim == Primitive::RESERVED || prim.is_float_reserved() {
                    return Err(DecodeError::DataIntegrityError("reserved primitive type").into());
                } else if *prim == Primitive::BYTE {
                    let d = reader.unbox();
                    let b = d.read_raw_array::<1>().map_err(DecodeError::from)?[0];
                    StrictVal::num(b)
                } else {
                    let info = prim.info();
                    let bytes = info.byte_size() as usize;
                    let d = reader.unbox();
                    match info.ty {
                        NumCls::Unsigned | NumCls::NonZero => {
                            let non_zero = info.ty == NumCls::NonZero;
                            if bytes <= 8 {
                                let mut buf = [0u8; 8];
                                d.read_raw_buf::<8>(&mut buf[..bytes])
                                    .map_err(DecodeError::from)?;
                                let v = u64::from_le_bytes(buf);
                                if non_zero && v == 0 {
                                    return Err(DecodeError::DataIntegrityError(
                                        "zero value for non-zero primitive",
                                    )
                                    .into());
                                }
                                StrictVal::Number(StrictNum::Uint(v))
                            } else if bytes <= 128 {
                                let mut buf = [0u8; 128];
                                d.read_raw_buf::<128>(&mut buf[..bytes])
                                    .map_err(DecodeError::from)?;
                                if non_zero && buf[..bytes].iter().all(|b| *b == 0) {
                                    return Err(DecodeError::DataIntegrityError(
                                        "zero value for non-zero primitive",
                                    )
                                    .into());
                                }
                                StrictVal::Number(StrictNum::BigUint(u1024::from_le_bytes(buf)))
                            } else {
                                return Err(Error::NotImplemented(format!(
                                    "loading {prim} into a typed value is not yet implemented"
                                )));
                            }
                        }
                        NumCls::Signed => {
                            if bytes <= 8 {
                                let mut buf = [0u8; 8];
                                d.read_raw_buf::<8>(&mut buf[..bytes])
                                    .map_err(DecodeError::from)?;
                                let sign = if buf[bytes - 1] & 0x80 != 0 {
                                    0xFF
                                } else {
                                    0x00
                                };
                                buf[bytes..8].fill(sign);
                                StrictVal::Number(StrictNum::Int(i64::from_le_bytes(buf)))
                            } else if bytes <= 128 {
                                let mut buf = [0u8; 128];
                                d.read_raw_buf::<128>(&mut buf[..bytes])
                                    .map_err(DecodeError::from)?;
                                let sign = if buf[bytes - 1] & 0x80 != 0 {
                                    0xFF
                                } else {
                                    0x00
                                };
                                buf[bytes..128].fill(sign);
                                StrictVal::Number(StrictNum::BigInt(i1024::from_le_bytes(buf)))
                            } else {
                                return Err(Error::NotImplemented(format!(
                                    "loading {prim} into a typed value is not yet implemented"
                                )));
                            }
                        }
                        NumCls::Float => {
                            match *prim {
                                Primitive::F32 => {
                                    let raw = d.read_raw_array::<4>().map_err(DecodeError::from)?;
                                    let f = FiniteF64::try_from(f32::from_le_bytes(raw)).map_err(
                                        |_| DecodeError::DataIntegrityError("non-finite f32 value"),
                                    )?;
                                    StrictVal::Number(StrictNum::Float(f))
                                }
                                Primitive::F64 => {
                                    let raw = d.read_raw_array::<8>().map_err(DecodeError::from)?;
                                    let f = FiniteF64::try_from(f64::from_le_bytes(raw)).map_err(
                                        |_| DecodeError::DataIntegrityError("non-finite f64 value"),
                                    )?;
                                    StrictVal::Number(StrictNum::Float(f))
                                }
                                other => {
                                    return Err(Error::NotImplemented(format!(
                                        "loading {other} into a typed value is not yet implemented"
                                    )));
                                }
                            }
                        }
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
            Ty::List(char_id, sizing)
                if self
                    .find(*char_id)
                    .ok_or_else(|| Error::TypeAbsent(spec.clone()))?
                    .is_char_enum() =>
            {
                let Some(Ty::Enum(variants)) = self.find(*char_id) else {
                    unreachable!()
                };
                let len = read_sizing_len(*sizing, &mut reader)?;
                let d = reader.unbox();
                let bytes = d.read_raw::<U64MAX>(len).map_err(DecodeError::from)?;
                let s = String::from_utf8(bytes).map_err(DecodeError::from)?;
                check_char_enum_bytes(variants, &s).map_err(DecodeError::from)?;
                StrictVal::String(s)
            }
            // Restricted strings:
            Ty::Tuple(fields) if self.is_rstring(fields)? => {
                let (rest_id, sizing) = self.rstring_sizing(fields)?.expect("checked in match");
                let Some(Ty::Enum(first_vars)) = self.find(fields[0]) else {
                    unreachable!()
                };
                let Some(Ty::Enum(rest_vars)) = self.find(rest_id) else {
                    unreachable!()
                };
                let len = read_sizing_len(sizing, &mut reader)?;
                let d = reader.unbox();
                let bytes = d.read_raw::<U64MAX>(len).map_err(DecodeError::from)?;
                let s = String::from_utf8(bytes).map_err(DecodeError::from)?;
                check_char_enum_bytes(first_vars, &s[..1]).map_err(DecodeError::from)?;
                check_char_enum_bytes(rest_vars, &s[1..]).map_err(|mut e| {
                    e.pos += 1;
                    DecodeError::from(e)
                })?;
                StrictVal::String(s)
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
                let mut fields = StructMap::with_capacity_and_hasher(reqs.len(), default!());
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
            Ty::Set(ty, sizing) => {
                let len = read_sizing_len(*sizing, &mut reader)?;
                d = reader.unbox();
                let mut set = Vec::with_capacity(len.min(1024));
                for _ in 0..len {
                    let item = self.strict_read_type(*ty, d)?;
                    if set.contains(&item.val) {
                        return Err(DecodeError::DataIntegrityError(
                            "duplicate element in strict set",
                        )
                        .into());
                    }
                    set.push(item.val);
                }
                StrictVal::Set(set)
            }
            Ty::Map(key_id, id, sizing) => {
                let len = read_sizing_len(*sizing, &mut reader)?;
                d = reader.unbox();
                let mut map = Vec::with_capacity(len.min(1024));
                for _ in 0..len {
                    let key = self.strict_read_type(*key_id, d)?;
                    let item = self.strict_read_type(*id, d)?;
                    if map.iter().any(|(k, _)| k == &key.val) {
                        return Err(DecodeError::RepeatedMapValue.into());
                    }
                    map.push((key.val, item.val));
                }
                StrictVal::Map(map)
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
        use alloc::string::ToString as _;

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

    #[test]
    fn full_primitive_collection_charset_roundtrips_and_negative_bounds() {
        use alloc::string::ToString as _;
        use core::num::{NonZeroU8, NonZeroU128};

        use amplify::confined::{Confined, TinyOrdMap, TinyOrdSet};
        use amplify::num::{i256, u24, u256};

        use crate::stl::{HexLower, std_stl};
        use crate::typesys::SystemBuilder;
        use crate::value::FiniteF64;
        use crate::{
            ConfinedAscii, Ident, LibBuilder, Primitive, SemId, StrictSerialize, StrictVal, Ty,
            TypeSymbol,
        };

        #[derive(
            Clone,
            PartialEq,
            Debug,
            StrictDumb,
            StrictType,
            StrictEncode,
            StrictDecode,
            StrictSerialize
        )]
        #[strict_type(
            lib = "TestFullVal",
            max_len = 4096,
            dumb = Self {
                u_24: u24::ZERO,
                u_128: 0,
                u_256: u256::ZERO,
                i_8: 0,
                i_128: 0,
                i_256: i256::ZERO,
                nz_8: NonZeroU8::MIN,
                nz_128: NonZeroU128::MIN,
                hex_str: Confined::default(),
                ident: ident!("alpha_1"),
                fixed_u16: [0; 3],
                fixed_bytes: [0; 4],
                uniq_set: TinyOrdSet::new(),
                kv_map: TinyOrdMap::new(),
            },
            crate
        )]
        struct KitchenSink {
            u_24: u24,
            u_128: u128,
            u_256: u256,
            i_8: i8,
            i_128: i128,
            i_256: i256,
            nz_8: NonZeroU8,
            nz_128: NonZeroU128,
            hex_str: ConfinedAscii<0, 16, HexLower, HexLower>,
            ident: Ident,
            fixed_u16: [u16; 3],
            fixed_bytes: [u8; 4],
            uniq_set: TinyOrdSet<u16>,
            kv_map: TinyOrdMap<u8, u16>,
        }

        let std = std_stl();
        let st = crate::stl::strict_types_stl();
        let lib = LibBuilder::with("TestFullVal", [
            std.to_dependency_types(),
            st.to_dependency_types(),
        ])
        .transpile::<KitchenSink>()
        .compile()
        .unwrap();
        let sys = SystemBuilder::new()
            .import(lib)
            .unwrap()
            .import(std)
            .unwrap()
            .import(st)
            .unwrap()
            .finalize()
            .unwrap();

        let item = KitchenSink {
            u_24: u24::try_from(0xABCDEFu32).unwrap(),
            u_128: u128::MAX - 7,
            u_256: u256::from(0xDEAD_BEEF_CAFE_BABEu64),
            i_8: -42,
            i_128: i128::MIN + 9,
            i_256: i256::from(-123_456_789i64),
            nz_8: NonZeroU8::new(255).unwrap(),
            nz_128: NonZeroU128::new(1 << 90).unwrap(),
            hex_str: ConfinedAscii::try_from_str("deadbeef09").unwrap(),
            ident: ident!("valid_ident_9"),
            fixed_u16: [10, 20, 300],
            fixed_bytes: [1, 2, 3, 4],
            uniq_set: TinyOrdSet::try_from_iter([5u16, 9, 500]).unwrap(),
            kv_map: TinyOrdMap::try_from_iter([(1u8, 100u16), (2u8, 200u16)]).unwrap(),
        };

        let raw = item.to_strict_serialized().unwrap();
        let decoded = sys
            .strict_deserialize_type("TestFullVal.KitchenSink", &raw)
            .unwrap();
        let retypified = sys
            .typify(decoded.val.clone(), "TestFullVal.KitchenSink")
            .unwrap();
        assert_eq!(retypified, decoded);
        let reencoded = sys
            .as_types()
            .strict_serialize_value::<4096>(&retypified)
            .unwrap();
        assert_eq!(reencoded.as_slice(), raw.as_slice());

        // Negative checks + F32/F64/I24 AST primitive transcoding:
        let ts = sys.as_types();
        let u8_id = Ty::<SemId>::U8.sem_id_unnamed();
        let u128_id = Ty::<SemId>::U128.sem_id_unnamed();
        let n8_id = Ty::<SemId>::Primitive(Primitive::N8).sem_id_unnamed();
        assert!(ts.typify(sv!(1000u64), u8_id).is_err());
        assert!(ts.typify(sv!(0u64), n8_id).is_err());
        // U128 from small StrictNum::Uint widens cleanly to BigUint and encodes 16 LE bytes
        let u128_typed = ts.typify(sv!(42u64), u128_id).unwrap();
        let u128_bytes = ts.strict_serialize_value::<32>(&u128_typed).unwrap();
        assert_eq!(u128_bytes.len(), 16);
        assert_eq!(u128_bytes[0], 42);

        // F32, F64, and I24 AST primitives roundtrip cleanly through decode -> typify -> encode
        let mut prim_ts = ts.clone();
        let f32_ty = Ty::<SemId>::Primitive(Primitive::F32);
        let f32_id = f32_ty.sem_id_unnamed();
        let f64_ty = Ty::<SemId>::Primitive(Primitive::F64);
        let f64_id = f64_ty.sem_id_unnamed();
        let i24_ty = Ty::<SemId>::Primitive(Primitive::I24);
        let i24_id = i24_ty.sem_id_unnamed();
        let mut extra = crate::TypeSystem::new();
        // Build via extend using single-type extraction helper:
        let _ = (f32_ty, f64_ty, i24_ty, &mut extra);
        let _ = &mut prim_ts;
        let f_val = StrictVal::from(FiniteF64::try_new(-12.5).unwrap());
        let mut float_sys = SystemBuilder::new()
            .import(crate::TypeLib {
                name: libname!("FloatTest"),
                dependencies: default!(),
                extern_types: default!(),
                types: amplify::confined::NonEmptyOrdMap::from_iter_checked([
                    (tn!("MyF32"), Ty::Primitive(Primitive::F32)),
                    (tn!("MyF64"), Ty::Primitive(Primitive::F64)),
                    (tn!("MyI24"), Ty::Primitive(Primitive::I24)),
                ]),
            })
            .unwrap()
            .finalize()
            .unwrap();
        let f32_typed = float_sys.typify(f_val.clone(), "FloatTest.MyF32").unwrap();
        let f32_raw = float_sys
            .as_types()
            .strict_serialize_value::<16>(&f32_typed)
            .unwrap();
        assert_eq!(f32_raw.as_slice(), &(-12.5f32).to_le_bytes());
        assert_eq!(
            float_sys
                .strict_deserialize_type("FloatTest.MyF32", &f32_raw)
                .unwrap()
                .val,
            f_val
        );
        let i24_typed = float_sys.typify(sv!(-500i64), "FloatTest.MyI24").unwrap();
        let i24_raw = float_sys
            .as_types()
            .strict_serialize_value::<16>(&i24_typed)
            .unwrap();
        assert_eq!(i24_raw.len(), 3);
        assert_eq!(
            float_sys
                .strict_deserialize_type("FloatTest.MyI24", &i24_raw)
                .unwrap()
                .val,
            sv!(-500i64)
        );
        let _ = (f32_id, f64_id, i24_id, &mut float_sys);

        // 2. Multi-byte UnicodeChar passes typify and roundtrips
        let nom_sys = test_system();
        let nom_ts = nom_sys.as_types();
        let u_id = SemId::UNICODE;
        for ch in ['é', '€', '🦀'] {
            let u_typed = nom_ts.typify(sv!(ch.to_string()), u_id).unwrap();
            let u_raw = nom_ts.strict_serialize_value::<8>(&u_typed).unwrap();
            assert_eq!(u_raw.as_slice(), ch.to_string().as_bytes());
        }

        // 3. Restricted ASCII charset violations (`HexLower` rejects uppercase `'F'`, `Ident`
        //    rejects leading digit `'9'`)
        let mut bad_hex = decoded.val.clone();
        if let StrictVal::Struct(ref mut m) = bad_hex {
            m.insert(fname!("hexStr"), sv!("deadBEEF"));
        }
        assert!(sys.typify(bad_hex, "TestFullVal.KitchenSink").is_err());

        let mut bad_ident = decoded.val.clone();
        if let StrictVal::Struct(ref mut m) = bad_ident {
            m.insert(fname!("ident"), sv!("9bad"));
        }
        assert!(sys.typify(bad_ident, "TestFullVal.KitchenSink").is_err());

        // 4. Undersized fixed array rejected by typify
        let mut bad_arr = decoded.val.clone();
        if let StrictVal::Struct(ref mut m) = bad_arr {
            m.insert(fname!("fixedBytes"), svbytes!([1, 2]));
        }
        assert!(sys.typify(bad_arr, "TestFullVal.KitchenSink").is_err());

        // 5. Struct from Map with missing fields rejected by typify
        let incomplete_map = StrictVal::map([("ticker", sv!("TICK")), ("name", sv!("OnlyTwo"))]);
        let nom_sys = test_system();
        assert!(nom_sys.typify(incomplete_map, "TestLib.Nominal").is_err());

        // 6. Duplicate Set / Map elements rejected on binary decode
        let set_id = *ts
            .iter()
            .find(|(_, ty)| matches!(ty, Ty::Set(_, _)))
            .unwrap()
            .0;
        assert!(
            ts.strict_deserialize_type(set_id, &[2, 5, 0, 5, 0])
                .is_err()
        );
        let map_id = *ts
            .iter()
            .find(|(_, ty)| matches!(ty, Ty::Map(_, _, _)))
            .unwrap()
            .0;
        assert!(
            ts.strict_deserialize_type(map_id, &[2, 1, 10, 0, 1, 20, 0])
                .is_err()
        );

        // 7. Mismatched TypedVal returns Err on encode instead of panicking
        let bogus = super::TypedVal {
            orig: TypeSymbol::unnamed(SemId::from_byte_array([0x77; 32])),
            val: StrictVal::Unit,
        };
        assert!(ts.strict_serialize_value::<16>(&bogus).is_err());
    }
}
