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

//! Strict type object notation (STON): JSON-like text serialization for strict types.

use alloc::borrow::ToOwned;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::{self, Display, Formatter, Write as _};
use core::str::FromStr;

use amplify::hex::{FromHex, ToHex};
use amplify::num::{i1024, u1024};

use super::StrictVal;
use crate::value::val::StructMap;
use crate::value::{Blob, EnumTag, FiniteF64, StrictNum};
use crate::{FieldName, VariantName};

fn write_escaped_str(f: &mut Formatter<'_>, s: &str) -> fmt::Result {
    f.write_char('"')?;
    for ch in s.chars() {
        match ch {
            '"' => f.write_str("\\\"")?,
            '\\' => f.write_str("\\\\")?,
            '\n' => f.write_str("\\n")?,
            '\r' => f.write_str("\\r")?,
            '\t' => f.write_str("\\t")?,
            c if c.is_control() => write!(f, "\\u{{{:04x}}}", c as u32)?,
            c => f.write_char(c)?,
        }
    }
    f.write_char('"')
}

impl StrictVal {
    fn needs_parenthesis(&self) -> bool {
        match self {
            StrictVal::Unit
            | StrictVal::Number(_)
            | StrictVal::String(_)
            | StrictVal::Bytes(_)
            | StrictVal::Enum(_)
            | StrictVal::Union(_, _)
            | StrictVal::List(_)
            | StrictVal::Set(_)
            | StrictVal::Map(_) => false,
            StrictVal::Tuple(fields) if fields.len() == 1 => false,
            StrictVal::Tuple(_) | StrictVal::Struct(_) => true,
        }
    }
}

impl Display for StrictVal {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        // TODO: Add nested formatting with `#` and `width`
        match self {
            StrictVal::Unit => f.write_str("(,)"),
            StrictVal::Number(n) => Display::fmt(n, f),
            StrictVal::String(s) => write_escaped_str(f, s),
            StrictVal::Bytes(blob) => write!(f, "0x{}", blob.to_hex()),
            StrictVal::Tuple(fields) => {
                let mut iter = fields.iter();
                while let Some(field) = iter.next() {
                    if field.needs_parenthesis() {
                        f.write_str("(")?;
                    }
                    Display::fmt(field, f)?;
                    if field.needs_parenthesis() {
                        f.write_str(")")?;
                    }
                    if iter.len() > 0 {
                        f.write_str(", ")?;
                    }
                }
                Ok(())
            }
            StrictVal::Struct(fields) => {
                let mut iter = fields.iter();
                while let Some((fname, fval)) = iter.next() {
                    write!(f, "{fname} ")?;
                    if fval.needs_parenthesis() {
                        f.write_str("(")?;
                    }
                    Display::fmt(fval, f)?;
                    if fval.needs_parenthesis() {
                        f.write_str(")")?;
                    }
                    if iter.len() > 0 {
                        f.write_str(", ")?;
                    }
                }
                Ok(())
            }
            StrictVal::Enum(tag) => Display::fmt(tag, f),
            StrictVal::Union(tag, content)
                if (*tag == EnumTag::Ord(0) || *tag == EnumTag::Name(vname!("none")))
                    && **content == StrictVal::Unit =>
            {
                f.write_str("~")
            }
            StrictVal::Union(tag, content) => {
                if content.needs_parenthesis() {
                    f.write_str("(")?;
                }
                Display::fmt(content, f)?;
                if content.needs_parenthesis() {
                    f.write_str(")")?;
                }
                f.write_str(".")?;
                Display::fmt(tag, f)?;
                Ok(())
            }
            StrictVal::List(items) => {
                let mut iter = items.iter();
                f.write_str("[")?;
                while let Some(item) = iter.next() {
                    if item.needs_parenthesis() {
                        f.write_str("(")?;
                    }
                    Display::fmt(item, f)?;
                    if item.needs_parenthesis() {
                        f.write_str(")")?;
                    }
                    if iter.len() > 0 {
                        f.write_str(", ")?;
                    }
                }
                f.write_str("]")
            }
            StrictVal::Set(items) => {
                let mut iter = items.iter();
                f.write_str("{")?;
                while let Some(item) = iter.next() {
                    if item.needs_parenthesis() {
                        f.write_str("(")?;
                    }
                    Display::fmt(item, f)?;
                    if item.needs_parenthesis() {
                        f.write_str(")")?;
                    }
                    if iter.len() > 0 {
                        f.write_str(", ")?;
                    }
                }
                f.write_str("}")
            }
            StrictVal::Map(items) => {
                let mut iter = items.iter();
                f.write_str("{")?;
                while let Some((fname, fval)) = iter.next() {
                    write!(f, "{fname} -> ")?;
                    if fval.needs_parenthesis() {
                        f.write_str("(")?;
                    }
                    Display::fmt(fval, f)?;
                    if fval.needs_parenthesis() {
                        f.write_str(")")?;
                    }
                    if iter.len() > 0 {
                        f.write_str(", ")?;
                    }
                }
                f.write_str("}")
            }
        }
    }
}

/// Error parsing a STON (Strict Type Object Notation) expression into a [`StrictVal`].
#[derive(Clone, Eq, PartialEq, Debug, Display, Error)]
#[display("STON parse error at byte {pos}: {message}")]
pub struct StonError {
    pub pos: usize,
    pub message: String,
}

struct StonParser<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> StonParser<'a> {
    fn new(src: &'a str) -> Self { Self { src, pos: 0 } }

    fn err(&self, msg: impl Into<String>) -> StonError {
        StonError {
            pos: self.pos,
            message: msg.into(),
        }
    }

    fn rest(&self) -> &'a str { &self.src[self.pos..] }

    fn skip_ws(&mut self) {
        while let Some(ch) = self.rest().chars().next() {
            if ch.is_whitespace() {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<char> { self.rest().chars().next() }

    fn eat_str(&mut self, lit: &str) -> bool {
        if self.rest().starts_with(lit) {
            self.pos += lit.len();
            true
        } else {
            false
        }
    }

    fn parse_top(&mut self) -> Result<StrictVal, StonError> {
        self.skip_ws();
        let val = self.parse_seq_or_struct(None)?;
        self.skip_ws();
        if self.pos != self.src.len() {
            return Err(self.err(format!("unexpected trailing input `{}`", self.rest())));
        }
        Ok(val)
    }

    fn parse_seq_or_struct(&mut self, terminator: Option<char>) -> Result<StrictVal, StonError> {
        self.skip_ws();
        // Check if this is a struct (`fieldName value, ...`)
        if let Some(first_field) = self.try_parse_struct_field()? {
            let mut map = StructMap::default();
            map.insert(first_field.0, first_field.1);
            loop {
                self.skip_ws();
                if terminator.is_some_and(|t| self.peek() == Some(t)) || self.peek().is_none() {
                    break;
                }
                if !self.eat_str(",") {
                    return Err(self.err("expected `,` between struct fields"));
                }
                self.skip_ws();
                let Some((fname, fval)) = self.try_parse_struct_field()? else {
                    return Err(self.err("expected field name and value after `,` in struct"));
                };
                if map.insert(fname.clone(), fval).is_some() {
                    return Err(self.err(format!("duplicate struct field `{fname}`")));
                }
            }
            return Ok(StrictVal::Struct(map));
        }

        let first = self.parse_postfix()?;
        self.skip_ws();
        if !self.eat_str(",") {
            return Ok(first);
        }
        let mut items = vec![first];
        loop {
            self.skip_ws();
            if terminator.is_some_and(|t| self.peek() == Some(t)) || self.peek().is_none() {
                break;
            }
            items.push(self.parse_postfix()?);
            self.skip_ws();
            if !self.eat_str(",") {
                break;
            }
        }
        Ok(StrictVal::Tuple(items))
    }

    fn try_parse_struct_field(&mut self) -> Result<Option<(FieldName, StrictVal)>, StonError> {
        let saved = self.pos;
        let Some(ident) = self.try_read_ident() else {
            return Ok(None);
        };
        let ws_start = self.pos;
        self.skip_ws();
        if self.pos == ws_start {
            self.pos = saved;
            return Ok(None);
        }
        // Must be followed by the start of a value, not `,`, `)`, `]`, `}`, `->`, or `.`
        match self.peek() {
            None | Some(',' | ')' | ']' | '}' | '.') => {
                self.pos = saved;
                return Ok(None);
            }
            Some('-') if self.rest().starts_with("->") => {
                self.pos = saved;
                return Ok(None);
            }
            _ => {}
        }
        let fname = FieldName::try_from(ident.to_owned()).map_err(|e| {
            self.pos = saved;
            self.err(format!("invalid field name `{ident}`: {e}"))
        })?;
        let val = self.parse_postfix()?;
        Ok(Some((fname, val)))
    }

    fn try_read_ident(&mut self) -> Option<&'a str> {
        let bytes = self.rest().as_bytes();
        let first = *bytes.first()?;
        if !(first.is_ascii_lowercase() || first == b'_') {
            return None;
        }
        let len = bytes
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
            .count();
        let s = &self.rest()[..len];
        self.pos += len;
        Some(s)
    }

    fn parse_postfix(&mut self) -> Result<StrictVal, StonError> {
        let mut base = self.parse_atom()?;
        while self.rest().starts_with('.') {
            // Check it's `.variant` or `.0` (not `..`)
            let after_dot = &self.rest()[1..];
            if let Some(first) = after_dot.as_bytes().first().copied() {
                if first.is_ascii_lowercase() || first == b'_' {
                    self.pos += 1;
                    let vname_str = self
                        .try_read_ident()
                        .ok_or_else(|| self.err("expected variant name after `.`"))?;
                    let vname = VariantName::try_from(vname_str.to_owned()).map_err(|e| {
                        self.err(format!("invalid variant name `{vname_str}`: {e}"))
                    })?;
                    base = StrictVal::union(vname, base);
                    continue;
                } else if first.is_ascii_digit() {
                    self.pos += 1;
                    let len = self.rest().bytes().take_while(u8::is_ascii_digit).count();
                    let digits = &self.rest()[..len];
                    let ord: u8 = digits
                        .parse()
                        .map_err(|_| self.err(format!("invalid union tag `{digits}`")))?;
                    self.pos += len;
                    base = StrictVal::union(ord, base);
                    continue;
                }
            }
            break;
        }
        Ok(base)
    }

    fn parse_atom(&mut self) -> Result<StrictVal, StonError> {
        self.skip_ws();
        let Some(ch) = self.peek() else {
            return Err(self.err("unexpected end of STON input"));
        };
        match ch {
            '~' => {
                self.pos += 1;
                Ok(StrictVal::none())
            }
            '"' => self.parse_string(),
            '(' => {
                if self.eat_str("(,)") {
                    return Ok(StrictVal::Unit);
                }
                self.pos += 1;
                self.skip_ws();
                if self.eat_str(",") {
                    self.skip_ws();
                    if self.eat_str(")") {
                        return Ok(StrictVal::Unit);
                    }
                    return Err(self.err("expected `)` after `(,`"));
                }
                let inner = self.parse_seq_or_struct(Some(')'))?;
                self.skip_ws();
                if !self.eat_str(")") {
                    return Err(self.err("expected closing `)`"));
                }
                Ok(inner)
            }
            '[' => {
                self.pos += 1;
                self.skip_ws();
                if self.eat_str("]") {
                    return Ok(StrictVal::List(Vec::new()));
                }
                let mut items = Vec::new();
                loop {
                    items.push(self.parse_postfix()?);
                    self.skip_ws();
                    if self.eat_str(",") {
                        self.skip_ws();
                        if self.eat_str("]") {
                            break;
                        }
                    } else if self.eat_str("]") {
                        break;
                    } else {
                        return Err(self.err("expected `,` or `]` in list"));
                    }
                }
                Ok(StrictVal::List(items))
            }
            '{' => {
                self.pos += 1;
                self.skip_ws();
                if self.eat_str("}") {
                    return Ok(StrictVal::Set(Vec::new()));
                }
                let first = self.parse_postfix()?;
                self.skip_ws();
                if self.eat_str("->") {
                    let first_val = self.parse_postfix()?;
                    let mut pairs = vec![(first, first_val)];
                    loop {
                        self.skip_ws();
                        if self.eat_str(",") {
                            self.skip_ws();
                            if self.eat_str("}") {
                                break;
                            }
                            let k = self.parse_postfix()?;
                            self.skip_ws();
                            if !self.eat_str("->") {
                                return Err(self.err("expected `->` in map entry"));
                            }
                            let v = self.parse_postfix()?;
                            pairs.push((k, v));
                        } else if self.eat_str("}") {
                            break;
                        } else {
                            return Err(self.err("expected `,` or `}` in map"));
                        }
                    }
                    Ok(StrictVal::Map(pairs))
                } else {
                    let mut items = vec![first];
                    loop {
                        self.skip_ws();
                        if self.eat_str(",") {
                            self.skip_ws();
                            if self.eat_str("}") {
                                break;
                            }
                            items.push(self.parse_postfix()?);
                        } else if self.eat_str("}") {
                            break;
                        } else {
                            return Err(self.err("expected `,` or `}` in set"));
                        }
                    }
                    Ok(StrictVal::Set(items))
                }
            }
            '0' if self.rest().starts_with("0x") || self.rest().starts_with("0X") => {
                self.pos += 2;
                let hex_len = self
                    .rest()
                    .bytes()
                    .take_while(u8::is_ascii_hexdigit)
                    .count();
                let hex_str = &self.rest()[..hex_len];
                let blob = Blob::from_hex(hex_str)
                    .map_err(|e| self.err(format!("invalid hex literal `0x{hex_str}`: {e}")))?;
                self.pos += hex_len;
                Ok(StrictVal::Bytes(blob))
            }
            c if c.is_ascii_digit() || c == '-' || c == '+' => self.parse_number(),
            c if c.is_ascii_lowercase() || c == '_' => {
                let ident = self
                    .try_read_ident()
                    .ok_or_else(|| self.err("expected identifier"))?;
                let vname = VariantName::try_from(ident.to_owned())
                    .map_err(|e| self.err(format!("invalid enum variant `{ident}`: {e}")))?;
                Ok(StrictVal::Enum(EnumTag::Name(vname)))
            }
            other => Err(self.err(format!("unexpected character `{other}`"))),
        }
    }

    fn parse_string(&mut self) -> Result<StrictVal, StonError> {
        self.pos += 1; // skip opening quote
        let mut out = String::new();
        while let Some(ch) = self.peek() {
            self.pos += ch.len_utf8();
            match ch {
                '"' => return Ok(StrictVal::String(out)),
                '\\' => {
                    let esc = self
                        .peek()
                        .ok_or_else(|| self.err("unterminated escape sequence in string"))?;
                    self.pos += esc.len_utf8();
                    match esc {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            if !self.eat_str("{") {
                                return Err(self.err("expected `{` after `\\u`"));
                            }
                            let hex_len = self
                                .rest()
                                .bytes()
                                .take_while(u8::is_ascii_hexdigit)
                                .count();
                            if hex_len == 0 || hex_len > 6 {
                                return Err(self.err("invalid `\\u{...}` Unicode escape"));
                            }
                            let code = u32::from_str_radix(&self.rest()[..hex_len], 16)
                                .map_err(|_| self.err("invalid hex in `\\u{...}`"))?;
                            self.pos += hex_len;
                            if !self.eat_str("}") {
                                return Err(self.err("expected `}` closing `\\u{...}`"));
                            }
                            let decoded = char::from_u32(code).ok_or_else(|| {
                                self.err(format!("invalid Unicode scalar U+{code:04X}"))
                            })?;
                            out.push(decoded);
                        }
                        other => {
                            return Err(self.err(format!("unsupported escape `\\{other}`")));
                        }
                    }
                }
                c => out.push(c),
            }
        }
        Err(self.err("unterminated string literal"))
    }

    fn parse_number(&mut self) -> Result<StrictVal, StonError> {
        let start = self.pos;
        if self.peek() == Some('-') || self.peek() == Some('+') {
            self.pos += 1;
        }
        let int_digits = self.rest().bytes().take_while(u8::is_ascii_digit).count();
        if int_digits == 0 {
            self.pos = start;
            return Err(self.err("expected digits in number literal"));
        }
        self.pos += int_digits;

        // Check for float decimal `.digits` (only when followed by digit AND not a union `.0` —
        // note union tags on numeric payloads are written `(10).0` or if `10.5` is float vs union:
        // we treat `.digits` with exponent or fractional part as float if followed by `e`/`E` or
        // decimal; for union numeric tag users can parenthesize `(10).0`).
        let mut is_float = false;
        let saved_after_int = self.pos;
        if self.rest().starts_with('.') {
            let frac_digits = self.rest()[1..]
                .bytes()
                .take_while(u8::is_ascii_digit)
                .count();
            if frac_digits > 0 {
                self.pos += 1 + frac_digits;
                is_float = true;
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            let exp_saved = self.pos;
            self.pos += 1;
            if matches!(self.peek(), Some('+' | '-')) {
                self.pos += 1;
            }
            let exp_digits = self.rest().bytes().take_while(u8::is_ascii_digit).count();
            if exp_digits > 0 {
                self.pos += exp_digits;
                is_float = true;
            } else {
                self.pos = exp_saved;
            }
        }

        let num_str = &self.src[start..self.pos];
        if is_float {
            let f: f64 = num_str.parse().map_err(|_| {
                self.pos = saved_after_int;
                self.err(format!("invalid float literal `{num_str}`"))
            })?;
            let fin = FiniteF64::try_new(f).map_err(|e| self.err(e.to_string()))?;
            return Ok(StrictVal::Number(StrictNum::Float(fin)));
        }

        if num_str.starts_with('-') {
            if let Ok(v) = num_str.parse::<i64>() {
                return Ok(StrictVal::Number(StrictNum::Int(v)));
            }
            let v: i1024 = num_str
                .parse()
                .map_err(|_| self.err(format!("integer `{num_str}` out of i1024 range")))?;
            Ok(StrictVal::Number(StrictNum::BigInt(v)))
        } else {
            let clean = num_str.strip_prefix('+').unwrap_or(num_str);
            if let Ok(v) = clean.parse::<u64>() {
                return Ok(StrictVal::Number(StrictNum::Uint(v)));
            }
            let v: u1024 = clean
                .parse()
                .map_err(|_| self.err(format!("integer `{num_str}` out of u1024 range")))?;
            Ok(StrictVal::Number(StrictNum::BigUint(v)))
        }
    }
}

impl FromStr for StrictVal {
    type Err = StonError;

    fn from_str(s: &str) -> Result<Self, Self::Err> { StonParser::new(s).parse_top() }
}

#[cfg(test)]
mod test {
    use alloc::string::ToString as _;

    #[test]
    fn simple() {
        let data = sv!(10u8);
        assert_eq!(format!("{data}"), "10");

        let data = sv!("string");
        assert_eq!(format!("{data}"), r#""string""#);

        let data = svenum!(1);
        assert_eq!(format!("{data}"), "1");

        let data = svenum!(tag);
        assert_eq!(format!("{data}"), "tag");

        let data = svnone!();
        assert_eq!(format!("{data}"), "~"); // shorthand for `(,).none`

        let data = svsome!("value");
        assert_eq!(format!("{data}"), r#""value".some"#);
    }

    #[test]
    fn complex() {
        let strct = ston!(name "Some \"quoted\"\nname\\", ticker "TICK", precision svenum!(8), data svlist!([0u8, 1, 2, 3, 4]), tuple ston!(a 15u8, b "text"));
        let rendered = format!("{strct}");
        assert_eq!(
            rendered,
            r#"name "Some \"quoted\"\nname\\", ticker "TICK", precision 8, data [0, 1, 2, 3, 4], tuple (a 15, b "text")"#
        );

        // STON Display -> FromStr roundtrip across escapes, blobs, unions, sets, and maps
        let rich = ston!(
            unit super::StrictVal::Unit,
            emptyOpt svnone!(),
            someOpt svsome!("line1\n\"line2\"\t\x01"),
            raw svbytes!([0xde, 0xad, 0xbe, 0xef]),
            variant svenum!(twoDecimals),
            items svset!([1u64, 2u64]),
            dict svtable!([("alpha", 10u64), ("beta", 20u64)])
        );
        let text = rich.to_string();
        let parsed: super::StrictVal = text.parse().unwrap();
        assert_eq!(parsed, rich);
    }

    #[test]
    #[cfg(feature = "serde")]
    fn serde() {
        use std::iter;

        use amplify::confined::{self, SmallVec, TinyBlob, TinyString};

        use crate::{LibBuilder, Primitive, SemId, StrictSerialize, StrictVal, SystemBuilder, Ty};

        #[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Default)]
        #[derive(StrictType, StrictEncode, StrictDecode)]
        #[strict_type(lib = "Test", try_from_u8, into_u8, tags = repr, crate)]
        #[repr(u8)]
        enum Enum {
            One = 1,
            #[default]
            Two = 2,
        }
        #[derive(Default)]
        #[derive(StrictType, StrictEncode, StrictDecode)]
        #[strict_type(lib = "Test", crate)]
        struct Tuple(TinyString, i16, TinyString);
        #[derive(Default)]
        #[derive(
            StrictType,
            StrictEncode,
            StrictDecode,
            StrictSerialize,
            StrictDeserialize
        )]
        #[strict_type(lib = "Test", max_len = confined::U16MAX, crate)]
        struct Test {
            name: TinyString,
            option: Option<u8>,
            precision: Enum,
            data: TinyBlob,
            list: SmallVec<u16>,
            tuple: Tuple,
        }

        let lib = LibBuilder::with(libname!("Test"), iter::empty())
            .transpile::<Test>()
            .compile()
            .unwrap();
        let stl = lib.types.get(&tn!("Test")).unwrap();
        assert_eq!(
            stl.to_string(),
            "name [Unicode ^ ..0xff]
                       , option U8?
                       , precision \
             semid:3KnxzApb-9~6dpmO-YsJf16I-zNiMxSh-sNC3zIL-q~uHyeo#manila-compare-person
                       , data [Byte ^ ..0xff]
                       , list [U16]
                       , tuple \
             semid:61l54MmE-DY1FQ1b-jjkquKp-5UOyhe0-sBSjtr~-VPzs4fk#cabinet-vampire-change"
        );
        let sys = SystemBuilder::new()
            .import(lib)
            .unwrap()
            .finalize()
            .unwrap();
        eprintln!("{}", Ty::<SemId>::Primitive(Primitive::BYTE).is_byte());

        let strct = Test::default();
        let blob = strct.to_strict_serialized().unwrap();
        let typed = sys
            .strict_deserialize_type("Test.Test", blob.as_slice())
            .unwrap();

        assert_eq!(
            format!("{}", typed.val),
            r#"name "", option ~, precision two, data 0x, list [], tuple ("", 0, "")"#
        );
        let typified = sys.typify(typed.val.clone(), "Test.Test").unwrap();
        assert_eq!(typified, typed);

        let ser = serde_yaml::to_string(&typed.val).unwrap();
        assert_eq!(
            ser,
            r#"name: ''
option:
- none
- null
precision: two
data: ''
list: []
tuple:
- ''
- 0
- ''
"#
        );
        let des: StrictVal = serde_yaml::from_str(&ser).unwrap();
        assert_eq!(
            des.to_string(),
            r#"name "", option ~, precision "two", data "", list [], tuple ["", 0, ""]"#
        );
        let typified = sys.typify(des, "Test.Test").unwrap();
        assert_eq!(typified, typed);
    }
}
