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

//! Built-in strict type libraries (`Std` and `StrictTypes`), boolean and sub-byte unsigned integer
//! enums (`Bool`, `U1`..=`U7`), and `StrictType` implementations for validated ASCII character
//! sets.

pub use amplify::ascii::{
    Alpha, AlphaDash, AlphaDot, AlphaLower, AlphaLowerDash, AlphaLowerDot, AlphaLowerNum,
    AlphaLowerUnderscore, AlphaNum, AlphaNumDash, AlphaNumDot, AlphaNumUnderscore, AlphaUnderscore,
    AlphaUpper, AlphaUpperDash, AlphaUpperDot, AlphaUpperNum, AlphaUpperUnderscore, AsciiChar,
    AsciiCharset, AsciiError, AsciiPrintable, AsciiStr, AsciiString, Dec, DecDot, FromAsciiError,
    Hex, HexLower, HexUpper, InvalidAsciiChar,
};
#[cfg(feature = "heapless")]
pub use amplify::ascii::{HeaplessAscii, HeaplessAsciiError};
pub use amplify::confined::{
    ConfinedAscii, ConfinedAsciiError, LargeAscii, MediumAscii, NonEmptyAscii, SmallAscii,
    TinyAscii,
};
#[cfg(feature = "heapless")]
pub use amplify::confined::{ConfinedHeaplessAscii, NonEmptyHeaplessAscii};
use amplify::num::{u1, u2, u3, u4, u5, u6, u7};

use crate::layout::MemoryLayout;
use crate::{
    CompileError, FieldName, Ident, IoError, LIB_NAME_STD, LibBuilder, LibName, STRICT_TYPES_LIB,
    StrictEnum, StrictSum, StrictType, SymbolRef, SymbolicLib, SymbolicSys, TranspileError,
    TypeLib, TypeName, TypeSymbol, TypeSysId, TypedWrite, VariantName,
};

/// Canonical Baid64 [`TypeLibId`](crate::TypeLibId) string of the `Std` standard library.
pub const LIB_ID_STD: &str =
    "stl:nHpjvt~5-d1OjSeE-JHjMs_3-fDP5oss-r0v5Tin-hiReMJk#giraffe-robert-snake";
/// Canonical Baid64 [`TypeLibId`](crate::TypeLibId) string of the `StrictTypes` self-describing
/// schema library.
pub const LIB_ID_STRICT_TYPES: &str =
    "stl:T0C9bE~G-BSN3LQa-N7k0In7-XJB6p3k-iteVCg9-8EPzRjM#caviar-fortune-wedding";

/// Strict `Std.Bool` two-variant enum (`false = 0`, `true = 1`).
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Default)]
#[derive(StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = LIB_NAME_STD, tags = repr, into_u8, try_from_u8, crate)]
#[repr(u8)]
pub enum Bool {
    /// Logical `false` (`0`).
    #[default]
    False = 0,
    /// Logical `true` (`1`).
    True = 1,
}

impl From<&bool> for Bool {
    #[inline]
    fn from(value: &bool) -> Self { Bool::from(*value) }
}
impl From<bool> for Bool {
    #[inline]
    fn from(value: bool) -> Self {
        match value {
            true => Bool::True,
            false => Bool::False,
        }
    }
}
impl From<&Bool> for bool {
    #[inline]
    fn from(value: &Bool) -> Self { bool::from(*value) }
}
impl From<Bool> for bool {
    #[inline]
    fn from(value: Bool) -> Self {
        match value {
            Bool::False => false,
            Bool::True => true,
        }
    }
}

impl StrictType for bool {
    const STRICT_LIB_NAME: &'static str = LIB_NAME_STD;
    #[inline]
    fn strict_name() -> Option<TypeName> { Some(tn!("Bool")) }
    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        writer.write_enum::<Bool>(Bool::from(*self))
    }
}

macro_rules! impl_u {
    ($(#[$meta:meta])* $ty:ident, $inner:ty, $first:ident $( $no:ident )+) => {
        $(#[$meta])*
        #[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Default)]
        #[derive(StrictType, StrictEncode, StrictDecode)]
        #[strict_type(lib = LIB_NAME_STD, tags = repr, into_u8, try_from_u8, crate)]
        #[repr(u8)]
        pub enum $ty {
            #[doc = concat!("Unsigned sub-byte value `", stringify!($first), "` (default zero).")]
            #[default]
            $first,
            $(
                #[doc = concat!("Unsigned sub-byte value `", stringify!($no), "`.")]
                $no
            ),+
        }

        impl StrictType for $inner {
            const STRICT_LIB_NAME: &'static str = LIB_NAME_STD;
            #[inline]
            fn strict_name() -> Option<TypeName> { Some(tn!(stringify!($ty))) }
            #[inline]
            fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
                writer.write_enum::<$ty>($ty::try_from(self.to_u8())
                    .expect(concat!("broken ", stringify!($inner), " type guarantees")))
            }
        }
    }
}

impl_u!(
    /// 1-bit unsigned integer enum (`0..=1`) in the `Std` library.
    U1, u1, _0 _1
);
impl_u!(
    /// 2-bit unsigned integer enum (`0..=3`) in the `Std` library.
    U2, u2, _0 _1 _2 _3
);
impl_u!(
    /// 3-bit unsigned integer enum (`0..=7`) in the `Std` library.
    U3, u3, _0 _1 _2 _3 _4 _5 _6 _7
);
impl_u!(
    /// 4-bit unsigned integer enum (`0..=15`) in the `Std` library.
    U4, u4, _0 _1 _2 _3 _4 _5 _6 _7 _8 _9 _10 _11 _12 _13 _14 _15
);
impl_u!(
    /// 5-bit unsigned integer enum (`0..=31`) in the `Std` library.
    U5, u5, _0 _1 _2 _3 _4 _5 _6 _7 _8 _9
            _10 _11 _12 _13 _14 _15 _16 _17 _18 _19
            _20 _21 _22 _23 _24 _25 _26 _27 _28 _29
            _30 _31
);
impl_u!(
    /// 6-bit unsigned integer enum (`0..=63`) in the `Std` library.
    U6, u6, _0 _1 _2 _3 _4 _5 _6 _7 _8 _9
            _10 _11 _12 _13 _14 _15 _16 _17 _18 _19
            _20 _21 _22 _23 _24 _25 _26 _27 _28 _29
            _30 _31 _32 _33 _34 _35 _36 _37 _38 _39
            _40 _41 _42 _43 _44 _45 _46 _47 _48 _49
            _50 _51 _52 _53 _54 _55 _56 _57 _58 _59
            _60 _61 _62 _63
);
impl_u!(
    /// 7-bit unsigned integer enum (`0..=127`) in the `Std` library.
    U7, u7, _0 _1 _2 _3 _4 _5 _6 _7 _8 _9
            _10 _11 _12 _13 _14 _15 _16 _17 _18 _19
            _20 _21 _22 _23 _24 _25 _26 _27 _28 _29
            _30 _31 _32 _33 _34 _35 _36 _37 _38 _39
            _40 _41 _42 _43 _44 _45 _46 _47 _48 _49
            _50 _51 _52 _53 _54 _55 _56 _57 _58 _59
            _60 _61 _62 _63 _64 _65 _66 _67 _68 _69
            _70 _71 _72 _73 _74 _75 _76 _77 _78 _79
            _80 _81 _82 _83 _84 _85 _86 _87 _88 _89
            _90 _91 _92 _93 _94 _95 _96 _97 _98 _99
            _100 _101 _102 _103 _104 _105 _106 _107 _108 _109
            _110 _111 _112 _113 _114 _115 _116 _117 _118 _119
            _120 _121 _122 _123 _124 _125 _126 _127
);

impl StrictType for AsciiChar {
    const STRICT_LIB_NAME: &'static str = LIB_NAME_STD;
    #[inline]
    fn strict_name() -> Option<TypeName> { Some(tn!("Ascii")) }
    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        writer.write_enum(*self)
    }
}
impl StrictSum for AsciiChar {
    const ALL_VARIANTS: &'static [(u8, &'static str)] = &[
        (b'\0', "nul"),
        (0x01, "soh"),
        (0x02, "stx"),
        (0x03, "etx"),
        (0x04, "eot"),
        (0x05, "enq"),
        (0x06, "ack"),
        (0x07, "bel"),
        (0x08, "bs"),
        (b'\t', "ht"),
        (b'\n', "lf"),
        (0x0b, "vt"),
        (0x0c, "ff"),
        (b'\r', "cr"),
        (0x0e, "so"),
        (0x0f, "si"),
        (0x10, "dle"),
        (0x11, "dc1"),
        (0x12, "dc2"),
        (0x13, "dc3"),
        (0x14, "dc4"),
        (0x15, "nack"),
        (0x16, "syn"),
        (0x17, "etb"),
        (0x18, "can"),
        (0x19, "em"),
        (0x1a, "sub"),
        (0x1b, "esc"),
        (0x1c, "fs"),
        (0x1d, "gs"),
        (0x1e, "rs"),
        (0x1f, "us"),
        (b' ', "space"),
        (b'!', "excl"),
        (b'"', "quotes"),
        (b'#', "hash"),
        (b'$', "dollar"),
        (b'%', "percent"),
        (b'&', "ampersand"),
        (b'\'', "apostrophe"),
        (b'(', "bracketL"),
        (b')', "bracketR"),
        (b'*', "asterisk"),
        (b'+', "plus"),
        (b',', "comma"),
        (b'-', "minus"),
        (b'.', "dot"),
        (b'/', "slash"),
        (b'0', "zero"),
        (b'1', "one"),
        (b'2', "two"),
        (b'3', "three"),
        (b'4', "four"),
        (b'5', "five"),
        (b'6', "six"),
        (b'7', "seven"),
        (b'8', "eight"),
        (b'9', "nine"),
        (b':', "colon"),
        (b';', "semiColon"),
        (b'<', "less"),
        (b'=', "equal"),
        (b'>', "greater"),
        (b'?', "question"),
        (b'@', "at"),
        (b'A', "_A"),
        (b'B', "_B"),
        (b'C', "_C"),
        (b'D', "_D"),
        (b'E', "_E"),
        (b'F', "_F"),
        (b'G', "_G"),
        (b'H', "_H"),
        (b'I', "_I"),
        (b'J', "_J"),
        (b'K', "_K"),
        (b'L', "_L"),
        (b'M', "_M"),
        (b'N', "_N"),
        (b'O', "_O"),
        (b'P', "_P"),
        (b'Q', "_Q"),
        (b'R', "_R"),
        (b'S', "_S"),
        (b'T', "_T"),
        (b'U', "_U"),
        (b'V', "_V"),
        (b'W', "_W"),
        (b'X', "_X"),
        (b'Y', "_Y"),
        (b'Z', "_Z"),
        (b'[', "sqBracketL"),
        (b'\\', "backSlash"),
        (b']', "sqBracketR"),
        (b'^', "caret"),
        (b'_', "underscore"),
        (b'`', "backtick"),
        (b'a', "a"),
        (b'b', "b"),
        (b'c', "c"),
        (b'd', "d"),
        (b'e', "e"),
        (b'f', "f"),
        (b'g', "g"),
        (b'h', "h"),
        (b'i', "i"),
        (b'j', "j"),
        (b'k', "k"),
        (b'l', "l"),
        (b'm', "m"),
        (b'n', "n"),
        (b'o', "o"),
        (b'p', "p"),
        (b'q', "q"),
        (b'r', "r"),
        (b's', "s"),
        (b't', "t"),
        (b'u', "u"),
        (b'v', "v"),
        (b'w', "w"),
        (b'x', "x"),
        (b'y', "y"),
        (b'z', "z"),
        (b'{', "cBracketL"),
        (b'|', "pipe"),
        (b'}', "cBracketR"),
        (b'~', "tilde"),
        (0x7f, "del"),
    ];
    #[inline]
    fn variant_name(&self) -> &'static str { Self::ALL_VARIANTS[self.as_byte() as usize].1 }
}
impl StrictEnum for AsciiChar {}

impl StrictType for AsciiPrintable {
    const STRICT_LIB_NAME: &'static str = LIB_NAME_STD;
    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        writer.write_enum(*self)
    }
}

impl StrictSum for AsciiPrintable {
    const ALL_VARIANTS: &'static [(u8, &'static str)] = AsciiChar::ALL_VARIANTS
        .split_at(0x20)
        .1
        .split_at(0x7F - 0x20)
        .0;

    #[inline]
    fn variant_name(&self) -> &'static str {
        Self::ALL_VARIANTS[(self.as_byte() - b' ') as usize].1
    }
}
impl StrictEnum for AsciiPrintable {}

macro_rules! charset_enum {
    ($name:ident; $($group:ident),+ $(,)?) => {
        charset_enum!(@acc $name, [ $($group),+ ] -> []);
    };
    (@acc $name:ident, [] -> [ $( ($variant:ident, $vname:literal) ),+ $(,)? ]) => {
        impl StrictType for $name {
            const STRICT_LIB_NAME: &'static str = LIB_NAME_STD;
            #[inline]
            fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
                writer.write_enum(*self)
            }
        }
        impl StrictSum for $name {
            const ALL_VARIANTS: &'static [(u8, &'static str)] = &[
                $( (Self::$variant as u8, $vname) ),+
            ];
            fn variant_name(&self) -> &'static str {
                match self {
                    $( Self::$variant => $vname, )+
                }
            }
        }
        impl StrictEnum for $name {}
    };
    (@acc $name:ident, [ dot $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, [ $($rest),* ] -> [ $($acc)* (Dot, "dot"), ]);
    };
    (@acc $name:ident, [ dash $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, [ $($rest),* ] -> [ $($acc)* (Dash, "dash"), ]);
    };
    (@acc $name:ident, [ underscore $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, [ $($rest),* ] -> [ $($acc)* (Underscore, "underscore"), ]);
    };
    (@acc $name:ident, [ digits $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, [ $($rest),* ] -> [
            $($acc)*
            (Zero, "zero"),
            (One, "one"),
            (Two, "two"),
            (Three, "three"),
            (Four, "four"),
            (Five, "five"),
            (Six, "six"),
            (Seven, "seven"),
            (Eight, "eight"),
            (Nine, "nine"),
        ]);
    };
    (@acc $name:ident, [ hex_upper $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, [ $($rest),* ] -> [
            $($acc)*
            (A, "_A"),
            (B, "_B"),
            (C, "_C"),
            (D, "_D"),
            (E, "_E"),
            (F, "_F"),
        ]);
    };
    (@acc $name:ident, [ hex_lower $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, [ $($rest),* ] -> [
            $($acc)*
            (a, "a"),
            (b, "b"),
            (c, "c"),
            (d, "d"),
            (e, "e"),
            (f, "f"),
        ]);
    };
    (@acc $name:ident, [ upper $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, [ $($rest),* ] -> [
            $($acc)*
            (A, "_A"), (B, "_B"), (C, "_C"), (D, "_D"), (E, "_E"), (F, "_F"), (G, "_G"),
            (H, "_H"), (I, "_I"), (J, "_J"), (K, "_K"), (L, "_L"), (M, "_M"), (N, "_N"),
            (O, "_O"), (P, "_P"), (Q, "_Q"), (R, "_R"), (S, "_S"), (T, "_T"), (U, "_U"),
            (V, "_V"), (W, "_W"), (X, "_X"), (Y, "_Y"), (Z, "_Z"),
        ]);
    };
    (@acc $name:ident, [ lower $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, [ $($rest),* ] -> [
            $($acc)*
            (a, "a"), (b, "b"), (c, "c"), (d, "d"), (e, "e"), (f, "f"), (g, "g"),
            (h, "h"), (i, "i"), (j, "j"), (k, "k"), (l, "l"), (m, "m"), (n, "n"),
            (o, "o"), (p, "p"), (q, "q"), (r, "r"), (s, "s"), (t, "t"), (u, "u"),
            (v, "v"), (w, "w"), (x, "x"), (y, "y"), (z, "z"),
        ]);
    };
}

charset_enum!(AlphaUpper; upper);
charset_enum!(AlphaUpperDot; dot, upper);
charset_enum!(AlphaUpperDash; dash, upper);
charset_enum!(AlphaUpperUnderscore; upper, underscore);

charset_enum!(AlphaLower; lower);
charset_enum!(AlphaLowerDot; dot, lower);
charset_enum!(AlphaLowerDash; dash, lower);
charset_enum!(AlphaLowerUnderscore; underscore, lower);

charset_enum!(Alpha; upper, lower);
charset_enum!(AlphaDot; dot, upper, lower);
charset_enum!(AlphaDash; dash, upper, lower);
charset_enum!(AlphaUnderscore; upper, underscore, lower);

charset_enum!(Dec; digits);
charset_enum!(DecDot; dot, digits);
charset_enum!(Hex; digits, hex_upper, hex_lower);
charset_enum!(HexUpper; digits, hex_upper);
charset_enum!(HexLower; digits, hex_lower);

charset_enum!(AlphaUpperNum; digits, upper);
charset_enum!(AlphaLowerNum; digits, lower);
charset_enum!(AlphaNum; digits, upper, lower);
charset_enum!(AlphaNumDot; dot, digits, upper, lower);
charset_enum!(AlphaNumDash; dash, digits, upper, lower);
charset_enum!(AlphaNumUnderscore; digits, upper, underscore, lower);

fn _std_sym() -> Result<SymbolicLib, TranspileError> {
    LibBuilder::with(libname!(LIB_NAME_STD), None)
        .transpile::<Bool>()
        .transpile::<U1>()
        .transpile::<U2>()
        .transpile::<U3>()
        .transpile::<U4>()
        .transpile::<U5>()
        .transpile::<U6>()
        .transpile::<U7>()
        .transpile::<AsciiChar>()
        .transpile::<AsciiPrintable>()
        .transpile::<Alpha>()
        .transpile::<AlphaDot>()
        .transpile::<AlphaDash>()
        .transpile::<AlphaUnderscore>()
        .transpile::<AlphaUpper>()
        .transpile::<AlphaUpperDot>()
        .transpile::<AlphaUpperDash>()
        .transpile::<AlphaUpperUnderscore>()
        .transpile::<AlphaLower>()
        .transpile::<AlphaLowerDot>()
        .transpile::<AlphaLowerDash>()
        .transpile::<AlphaLowerUnderscore>()
        .transpile::<Dec>()
        .transpile::<DecDot>()
        .transpile::<Hex>()
        .transpile::<HexUpper>()
        .transpile::<HexLower>()
        .transpile::<AlphaNum>()
        .transpile::<AlphaUpperNum>()
        .transpile::<AlphaLowerNum>()
        .transpile::<AlphaNumDot>()
        .transpile::<AlphaNumDash>()
        .transpile::<AlphaNumUnderscore>()
        .compile_symbols()
}

fn _std_stl() -> Result<TypeLib, CompileError> { _std_sym()?.compile() }

/// Builds and returns the symbolic [`SymbolicLib`] representation of the `Std` standard library.
pub fn std_sym() -> SymbolicLib { _std_sym().expect("invalid strict type Std library") }

/// Builds and compiles the [`TypeLib`] representation of the `Std` standard library.
pub fn std_stl() -> TypeLib { _std_stl().expect("invalid strict type Std library") }

fn _strict_types_sym() -> Result<SymbolicLib, TranspileError> {
    LibBuilder::with(
        libname!(STRICT_TYPES_LIB),
        [std_stl().to_dependency_types()],
    )
    .transpile::<Ident>()
    .transpile::<TypeName>()
    .transpile::<FieldName>()
    .transpile::<VariantName>()
    .transpile::<LibName>()
    .transpile::<SymbolRef>()
    .transpile::<TypeLib>()
    .transpile::<TypeSysId>()
    .transpile::<TypeSymbol>()
    .transpile::<SymbolicSys>()
    .transpile::<MemoryLayout>()
    .compile_symbols()
}
fn _strict_types_stl() -> Result<TypeLib, CompileError> { _strict_types_sym()?.compile() }

/// Builds and returns the symbolic [`SymbolicLib`] representation of the `StrictTypes` schema
/// library.
pub fn strict_types_sym() -> SymbolicLib {
    _strict_types_sym().expect("invalid strict type StrictTypes library")
}

/// Builds and compiles the [`TypeLib`] representation of the `StrictTypes` schema library.
pub fn strict_types_stl() -> TypeLib {
    _strict_types_stl().expect("invalid strict type StrictTypes library")
}

#[cfg(test)]
mod test {
    use alloc::string::ToString as _;
    use core::str::FromStr;

    use strict_encoding_test::test_object_encoding_roundtrip;

    use super::*;
    use crate::StrictDumb;

    #[test]
    fn std_lib_id() {
        let lib = std_stl();
        assert_eq!(lib.id().to_string(), LIB_ID_STD);

        // Exercise Bool <-> bool conversions and StrictType on bool and sub-byte u1..=u7
        assert_eq!(Bool::from(true), Bool::True);
        assert_eq!(Bool::from(false), Bool::False);
        assert_eq!(Bool::from(&true), Bool::True);
        assert_eq!(Bool::from(&false), Bool::False);
        assert!(bool::from(Bool::True));
        assert!(!bool::from(Bool::False));
        assert!(bool::from(&Bool::True));
        assert!(!bool::from(&Bool::False));
        assert_eq!(<bool as StrictType>::strict_name(), Some(tn!("Bool")));
        assert_eq!(<u1 as StrictType>::strict_name(), Some(tn!("U1")));
        assert_eq!(<u7 as StrictType>::strict_name(), Some(tn!("U7")));

        #[derive(Default, StrictType)]
        #[strict_type(lib = "TestSubByte", crate)]
        struct SubBytePrimitives {
            flag: bool,
            b1: u1,
            b2: u2,
            b3: u3,
            b4: u4,
            b5: u5,
            b6: u6,
            b7: u7,
        }

        let sub = LibBuilder::with("TestSubByte", [lib.to_dependency_types()])
            .transpile::<SubBytePrimitives>()
            .compile()
            .unwrap();
        assert!(sub.types.contains_key(&tn!("SubBytePrimitives")));
    }

    #[test]
    fn strict_types_lib_id() {
        let lib = strict_types_stl();
        assert_eq!(lib.id().to_string(), LIB_ID_STRICT_TYPES);
    }

    #[test]
    fn confined_ascii_utf8() {
        let s = "Юникод";
        assert_eq!(
            ConfinedAscii::<1, 16, AlphaUpper, Alpha>::from_str(s).unwrap_err(),
            ConfinedAsciiError::Ascii(AsciiError {
                pos: 0,
                cause: InvalidAsciiChar::NonAsciiChar('Ю'),
            })
        );

        let s = "Uникод";
        assert_eq!(
            ConfinedAscii::<1, 16, AlphaUpper, Alpha>::from_str(s).unwrap_err(),
            ConfinedAsciiError::Ascii(AsciiError {
                pos: 1,
                cause: InvalidAsciiChar::NonAsciiChar('н'),
            })
        );

        let const_hex = crate::astr!("deadbeef", HexLower);
        assert_eq!(const_hex.as_str(), "deadbeef");
    }

    #[test]
    fn ascii_printable_rejects_control_chars_and_roundtrips() {
        for b in 0u8..=0x1F {
            assert!(AsciiPrintable::try_from(b).is_err());
        }
        assert!(AsciiPrintable::try_from(0x7F).is_err());
        assert!(AsciiPrintable::try_from(0x80).is_err());
        assert!(TinyAscii::<AsciiPrintable>::try_from_bytes(b"hello\n").is_err());
        assert!(TinyAscii::<AsciiPrintable>::try_from_bytes(b"\0").is_err());

        for b in b' '..=b'~' {
            let ch = AsciiPrintable::try_from(b).unwrap();
            let vname = VariantName::from_static(ch.variant_name());
            assert_eq!(AsciiPrintable::from_variant_name(&vname).unwrap(), ch);
            let rs = ConfinedAscii::<1, 4, AsciiPrintable>::try_from_bytes(&[b]).unwrap();
            test_object_encoding_roundtrip::<_, 1024>(&rs).unwrap();
        }
    }

    #[test]
    fn confined_ascii_zero_min_len() {
        type OptIdent = ConfinedAscii<0, 8, AlphaUpper, AlphaNum>;
        let empty = OptIdent::strict_dumb();
        assert!(empty.is_empty());
        test_object_encoding_roundtrip::<_, 1024>(&empty).unwrap();

        let val = ConfinedAscii::<1, 8, AlphaUpper, AlphaNum>::from_str("Ab1").unwrap();
        test_object_encoding_roundtrip::<_, 1024>(&val).unwrap();
        let same = ConfinedAscii::<1, 8, AlphaNum>::from_str("Ab1").unwrap();
        test_object_encoding_roundtrip::<_, 1024>(&same).unwrap();

        // Verify homogeneous vs heterogeneous ConfinedAscii transpilation layout
        #[derive(Clone, Eq, PartialEq, Debug, StrictDumb, StrictType)]
        #[strict_type(
            lib = "TestAsciiLayout",
            dumb = Self {
                any_ascii: TinyAscii::new(),
                homog_nonempty: ConfinedAscii::try_from_str("ff").unwrap(),
                heterog: ConfinedAscii::try_from_str("A1").unwrap(),
            },
            crate
        )]
        struct AsciiHolder {
            any_ascii: TinyAscii,
            homog_nonempty: ConfinedAscii<1, 64, HexLower>,
            heterog: ConfinedAscii<1, 64, AlphaUpper, AlphaNum>,
        }

        let std = std_stl();
        let sym = LibBuilder::with("TestAsciiLayout", [std.to_dependency_types()])
            .transpile::<AsciiHolder>()
            .compile_symbols()
            .unwrap();
        let holder = sym.types().get(&tn!("AsciiHolder")).unwrap();
        assert_eq!(
            holder.to_string(),
            "anyAscii [Std.Ascii ^ ..0xff]\n                       , homogNonempty [Std.HexLower \
             ^ 1..0x40]\n                       , heterog Std.AlphaUpper, [Std.AlphaNum ^ ..0x3f]"
        );
    }

    #[test]
    fn all_charsets_valid() {
        macro_rules! check_charset {
            ($($ty:ty),+ $(,)?) => {{
                $(
                    <$ty as StrictSum>::strict_check_variants();
                    let dumb = <$ty>::strict_dumb();
                    let raw = [u8::from(dumb)];
                    assert_eq!(dumb.to_string().as_bytes(), &raw);
                    let empty = ConfinedAscii::<0, 4, $ty, $ty>::strict_dumb();
                    test_object_encoding_roundtrip::<_, 1024>(&empty).unwrap();
                    let non_empty = ConfinedAscii::<1, 4, $ty, $ty>::try_from_bytes(&raw).unwrap();
                    test_object_encoding_roundtrip::<_, 1024>(&non_empty).unwrap();
                )+
            }};
        }
        check_charset!(
            AsciiChar,
            AsciiPrintable,
            AlphaUpper,
            AlphaUpperDot,
            AlphaUpperDash,
            AlphaUpperUnderscore,
            AlphaLower,
            AlphaLowerDot,
            AlphaLowerDash,
            AlphaLowerUnderscore,
            Alpha,
            AlphaDot,
            AlphaDash,
            AlphaUnderscore,
            Dec,
            DecDot,
            Hex,
            HexUpper,
            HexLower,
            AlphaUpperNum,
            AlphaLowerNum,
            AlphaNum,
            AlphaNumDot,
            AlphaNumDash,
            AlphaNumUnderscore,
        );
    }

    #[test]
    fn stl_binary_roundtrips() {
        use amplify::confined::U24MAX;

        let std = std_stl();
        let st = strict_types_stl();
        test_object_encoding_roundtrip::<_, U24MAX>(&std).unwrap();
        test_object_encoding_roundtrip::<_, U24MAX>(&st).unwrap();
        test_object_encoding_roundtrip::<_, U24MAX>(&std_sym()).unwrap();
        test_object_encoding_roundtrip::<_, U24MAX>(&strict_types_sym()).unwrap();
    }

    #[cfg(feature = "serde")]
    #[test]
    fn stl_serde_roundtrips() {
        use crate::{SystemBuilder, Variant};

        fn assert_json_and_cbor<
            T: serde::Serialize + for<'de> serde::Deserialize<'de> + PartialEq + core::fmt::Debug,
        >(
            val: &T,
        ) {
            let json = serde_json::to_string(val).unwrap();
            let from_json: T = serde_json::from_str(&json).unwrap();
            assert_eq!(&from_json, val);

            let mut cbor = Vec::new();
            ciborium::into_writer(val, &mut cbor).unwrap();
            let from_cbor: T = ciborium::from_reader(&cbor[..]).unwrap();
            assert_eq!(&from_cbor, val);
        }

        let std = std_stl();
        let st = strict_types_stl();
        assert_json_and_cbor(&std);
        assert_json_and_cbor(&st);
        assert_json_and_cbor(&std_sym());
        assert_json_and_cbor(&strict_types_sym());

        let std_yaml = serde_yaml::to_string(&std).unwrap();
        let std_from_yaml: TypeLib = serde_yaml::from_str(&std_yaml).unwrap();
        assert_eq!(std_from_yaml, std);

        let sys = SystemBuilder::new()
            .import(st)
            .unwrap()
            .import(std)
            .unwrap()
            .finalize()
            .unwrap();
        assert_json_and_cbor(&sys);

        assert!(serde_json::from_str::<Variant>("\"missing_colon\"").is_err());
        assert!(serde_json::from_str::<Variant>("\"a:1:2\"").is_err());
        assert!(serde_json::from_str::<Variant>("\"BadCaps:1\"").is_err());
        assert!(serde_json::from_str::<Variant>("\"ok:999\"").is_err());
    }

    #[cfg(feature = "heapless")]
    #[test]
    fn heapless_collections_and_ascii_transpile_and_roundtrip() {
        use amplify::confined::{Confined, heapless};

        #[derive(
            Clone,
            Eq,
            PartialEq,
            Debug,
            StrictDumb,
            StrictType,
            StrictEncode,
            StrictDecode
        )]
        #[strict_type(
            lib = "TestHeapless",
            dumb = Self {
                bytes: Confined::default(),
                text: Confined::default(),
                ascii_opt: HeaplessAscii::new(),
                ident_str: NonEmptyHeaplessAscii::try_from_str("Ab1").unwrap(),
            },
            crate
        )]
        struct HeaplessRecord {
            bytes: Confined<heapless::Vec<u8, 16>, 0, 16>,
            text: Confined<heapless::String<32>, 0, 32>,
            ascii_opt: HeaplessAscii<8, HexLower, HexLower>,
            ident_str: NonEmptyHeaplessAscii<16, AlphaUpper, AlphaNum>,
        }

        let std = std_stl();
        let sym = LibBuilder::with("TestHeapless", [std.to_dependency_types()])
            .transpile::<HeaplessRecord>()
            .compile_symbols()
            .unwrap();
        let rec_ty = sym.types().get(&tn!("HeaplessRecord")).unwrap();
        assert_eq!(
            rec_ty.to_string(),
            "bytes [Byte ^ ..0x10]\n                       , text [Unicode ^ ..0x20]\n            \
             \x20          , asciiOpt [Std.HexLower ^ ..0x8]\n                       , identStr \
             Std.AlphaUpper, [Std.AlphaNum ^ ..0xf]"
        );

        let rec = HeaplessRecord::strict_dumb();
        test_object_encoding_roundtrip::<_, 1024>(&rec).unwrap();
    }
}
