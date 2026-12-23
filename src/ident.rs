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

//! Validated ASCII identifier types for strict libraries, types, struct fields, and enum/union
//! variants.

use alloc::borrow::{Borrow, Cow, ToOwned};
use alloc::boxed::Box;
use alloc::string::String;
use core::fmt::{self, Debug, Display, Formatter};
use core::marker::PhantomData;
use core::ops::Deref;
use core::str::FromStr;

use amplify::ascii::{AsciiCharset, AsciiStr, AsciiString};
use amplify::confined::{self, Confined, ConfinedAsciiError, NonEmptyAscii};

use crate::stl::{AlphaLowerUnderscore, AlphaNumUnderscore, AlphaUnderscore, AlphaUpperUnderscore};
use crate::{
    DecodeError, IoError, LIB_EMBEDDED, ReadRaw, STRICT_TYPES_LIB, Sizing, StrictDecode,
    StrictDumb, StrictEncode, StrictProduct, StrictTuple, StrictType, TypedWrite, WriteRaw,
};

/// Maximum byte length (`100`) allowed for any strict identifier ([`Ident`], [`TypeName`],
/// [`FieldName`], [`VariantName`], and [`LibName`]).
pub const IDENT_MAX_LEN: usize = 100;

struct IdentStr<C1: AsciiCharset, C: AsciiCharset>(PhantomData<(C1, C)>);

impl<C1: AsciiCharset + StrictType + StrictDumb, C: AsciiCharset + StrictType + StrictDumb>
    StrictType for IdentStr<C1, C>
{
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }

    #[inline]
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        let sizing = Sizing::new(1, IDENT_MAX_LEN as u64);
        Ok(writer.register_ascii(&C1::strict_dumb(), &C::strict_dumb(), sizing))
    }
}

#[inline]
const fn check_ident<C1: AsciiCharset>(s: &str) -> Result<(), ConfinedAsciiError> {
    let len = s.len();
    if len == 0 {
        return Err(ConfinedAsciiError::Confinement(
            confined::Error::Undersize { len: 0, min_len: 1 },
        ));
    }
    if len > IDENT_MAX_LEN {
        return Err(ConfinedAsciiError::Confinement(confined::Error::Oversize {
            len,
            max_len: IDENT_MAX_LEN,
        }));
    }
    match AsciiStr::<C1, AlphaNumUnderscore>::try_from_str(s) {
        Ok(_) => Ok(()),
        Err(err) => Err(ConfinedAsciiError::Ascii(err)),
    }
}

macro_rules! define_ident {
    ($(#[$meta:meta])* $ty:ident, $c1:ty, $label:literal $(, $sub:ident)?) => {
        $(#[$meta])*
        #[derive(Clone, Ord, PartialOrd, Eq, PartialEq, Hash)]
        pub struct $ty(Cow<'static, str>);

        impl $ty {
            /// Constructs an identifier from a `'static` string slice, validating length
            /// (`1..=IDENT_MAX_LEN`) and ASCII character set invariants at `const` evaluation time.
            ///
            /// # Panics
            ///
            /// Panics if `s` is empty, exceeds [`IDENT_MAX_LEN`] bytes, or contains invalid
            /// characters for this identifier kind.
            #[inline]
            pub const fn from_static(s: &'static str) -> Self {
                if s.is_empty() || s.len() > IDENT_MAX_LEN {
                    panic!(concat!("invalid ", $label, " length"));
                }
                let _ = AsciiStr::<$c1, AlphaNumUnderscore>::from_static(s);
                Self(Cow::Borrowed(s))
            }

            /// Returns string reference.
            #[inline]
            pub fn as_str(&self) -> &str { self.0.as_ref() }

            /// Returns validated [`AsciiStr`] slice view.
            #[inline]
            pub fn as_ascii_str(&self) -> AsciiStr<'_, $c1, AlphaNumUnderscore> {
                AsciiStr::try_from_str(self.as_str()).expect("identifier charset invariant")
            }
        }

        impl Deref for $ty {
            type Target = str;
            #[inline]
            fn deref(&self) -> &Self::Target { self.as_str() }
        }

        impl AsRef<str> for $ty {
            #[inline]
            fn as_ref(&self) -> &str { self.as_str() }
        }

        impl AsRef<[u8]> for $ty {
            #[inline]
            fn as_ref(&self) -> &[u8] { self.as_str().as_bytes() }
        }

        impl Borrow<str> for $ty {
            #[inline]
            fn borrow(&self) -> &str { self.as_str() }
        }

        impl Display for $ty {
            #[inline]
            fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result { Display::fmt(self.as_str(), f) }
        }

        impl Debug for $ty {
            fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
                f.debug_tuple(stringify!($ty)).field(&self.as_str()).finish()
            }
        }

        impl From<&'static str> for $ty {
            #[inline]
            fn from(s: &'static str) -> Self { Self::from_static(s) }
        }

        impl From<NonEmptyAscii<IDENT_MAX_LEN, $c1, AlphaNumUnderscore>> for $ty {
            #[inline]
            fn from(r: NonEmptyAscii<IDENT_MAX_LEN, $c1, AlphaNumUnderscore>) -> Self {
                Self(Cow::Owned(String::from(r)))
            }
        }

        impl From<$ty> for NonEmptyAscii<IDENT_MAX_LEN, $c1, AlphaNumUnderscore> {
            #[inline]
            fn from(ident: $ty) -> Self {
                let ascii = AsciiString::from_string(ident.0.into_owned())
                    .expect("valid identifier");
                Confined::from_checked(ascii)
            }
        }

        impl From<$ty> for String {
            #[inline]
            fn from(ident: $ty) -> String { ident.0.into_owned() }
        }

        impl FromStr for $ty {
            type Err = ConfinedAsciiError;
            #[inline]
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                check_ident::<$c1>(s)?;
                Ok(Self(Cow::Owned(s.to_owned())))
            }
        }

        impl TryFrom<String> for $ty {
            type Error = ConfinedAsciiError;
            #[inline]
            fn try_from(s: String) -> Result<Self, Self::Error> {
                check_ident::<$c1>(&s)?;
                Ok(Self(Cow::Owned(s)))
            }
        }

        impl TryFrom<Box<str>> for $ty {
            type Error = ConfinedAsciiError;
            #[inline]
            fn try_from(s: Box<str>) -> Result<Self, Self::Error> {
                check_ident::<$c1>(&s)?;
                Ok(Self(Cow::Owned(String::from(s))))
            }
        }

        #[cfg(feature = "serde")]
        impl TryFrom<amplify::serde::DeserBorrowStr<'_>> for $ty {
            type Error = ConfinedAsciiError;
            #[inline]
            fn try_from(s: amplify::serde::DeserBorrowStr<'_>) -> Result<Self, Self::Error> {
                check_ident::<$c1>(&s)?;
                Ok(Self(Cow::Owned(String::from(s))))
            }
        }

        impl StrictDumb for $ty {
            #[inline]
            fn strict_dumb() -> Self { Self(Cow::Borrowed("_")) }
        }

        impl StrictType for $ty {
            const STRICT_LIB_NAME: &'static str = STRICT_TYPES_LIB;

            #[inline]
            fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
                writer.write_newtype::<Self>(&IdentStr::<$c1, AlphaNumUnderscore>(PhantomData))
            }
        }

        impl StrictProduct for $ty {}

        impl StrictTuple for $ty {
            const FIELD_COUNT: u8 = 1;
        }

        impl StrictEncode for $ty {
            #[inline]
            fn strict_encode<W: WriteRaw>(&self, mut writer: W) -> Result<W, IoError> {
                let bytes = self.as_str().as_bytes();
                writer.write_raw_len::<IDENT_MAX_LEN>(bytes.len())?;
                writer.write_raw::<IDENT_MAX_LEN>(bytes)?;
                Ok(writer)
            }
        }

        impl StrictDecode for $ty {
            #[inline]
            fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
                let len = reader.read_raw_len::<IDENT_MAX_LEN>()?;
                if len == 0 {
                    return Err(confined::Error::Undersize { len: 0, min_len: 1 }.into());
                }
                let mut buf = [0u8; IDENT_MAX_LEN];
                reader.read_raw_buf::<IDENT_MAX_LEN>(&mut buf[..len])?;
                let s = AsciiStr::<$c1, AlphaNumUnderscore>::try_from_bytes(&buf[..len])?;
                Ok(Self(Cow::Owned(s.as_str().to_owned())))
            }
        }

        #[cfg(feature = "serde")]
        impl serde::Serialize for $ty {
            #[inline]
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        #[cfg(feature = "serde")]
        impl<'de> serde::Deserialize<'de> for $ty {
            #[inline]
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let s = amplify::serde::DeserBorrowStr::deserialize(deserializer)?;
                Self::try_from(s).map_err(serde::de::Error::custom)
            }
        }

        $(
            define_ident!(@subtype $ty, $sub);
        )?
    };
    (@subtype $ty:ident, subtype) => {
        impl From<$ty> for Ident {
            #[inline]
            fn from(name: $ty) -> Self { Ident(name.0) }
        }

        impl $ty {
            /// Converts to identifier name.
            #[inline]
            pub fn to_ident(&self) -> Ident { Ident(self.0.clone()) }
            /// Converts into identifier name.
            #[inline]
            pub fn into_ident(self) -> Ident { Ident(self.0) }
        }
    };
}

define_ident!(
    /// General strict identifier (`1..=100` ASCII characters, starting with an ASCII letter or `_`
    /// and followed by ASCII alphanumerics or `_`).
    Ident,
    AlphaUnderscore,
    "identifier"
);
define_ident!(
    /// Strict type name (`1..=100` ASCII characters, starting with an uppercase ASCII letter or
    /// `_` and followed by ASCII alphanumerics or `_`).
    TypeName,
    AlphaUpperUnderscore,
    "type name",
    subtype
);
define_ident!(
    /// Strict struct field name (`1..=100` ASCII characters, starting with a lowercase ASCII
    /// letter or `_` and followed by ASCII alphanumerics or `_`).
    FieldName,
    AlphaLowerUnderscore,
    "field name",
    subtype
);
define_ident!(
    /// Strict enum or union variant name (`1..=100` ASCII characters, starting with a lowercase
    /// ASCII letter or `_` and followed by ASCII alphanumerics or `_`).
    VariantName,
    AlphaLowerUnderscore,
    "variant name",
    subtype
);
define_ident!(
    /// Strict type library name (`1..=100` ASCII characters, starting with an uppercase ASCII
    /// letter or `_` and followed by ASCII alphanumerics or `_`).
    LibName,
    AlphaUpperUnderscore,
    "library name",
    subtype
);

#[cfg(test)]
mod test {
    use alloc::boxed::Box;
    use alloc::collections::BTreeSet;
    use alloc::string::String;
    use core::str::FromStr;

    use strict_encoding_test::test_object_encoding_roundtrip;

    use crate::{FieldName, Ident, LibName, StrictMaxLen as _, TypeName, VariantName};

    const CONST_IDENT: Ident = ident!("valid_Ident_1");
    const CONST_TYPE: TypeName = tn!("ValidType");
    const CONST_FIELD: FieldName = fname!("validField");
    const CONST_VARIANT: VariantName = vname!("validVariant");
    const CONST_LIB: LibName = libname!("ValidLib");

    #[test]
    fn const_and_owned_ident_equivalence() {
        let owned = FieldName::from_str("validField").unwrap();
        assert_eq!(CONST_FIELD, owned);

        let mut set = BTreeSet::new();
        set.insert(CONST_FIELD);
        assert!(set.contains(&owned));

        test_object_encoding_roundtrip::<_, 1024>(&CONST_IDENT).unwrap();
        test_object_encoding_roundtrip::<_, 1024>(&CONST_TYPE).unwrap();
        test_object_encoding_roundtrip::<_, 1024>(&CONST_FIELD).unwrap();
        test_object_encoding_roundtrip::<_, 1024>(&CONST_VARIANT).unwrap();
        test_object_encoding_roundtrip::<_, 1024>(&CONST_LIB).unwrap();

        assert_eq!(String::from(CONST_TYPE.into_ident()), "ValidType");
        assert_eq!(CONST_IDENT.as_ascii_str().as_str(), "valid_Ident_1");

        let boxed: Ident = Box::<str>::from("valid_Ident_1").try_into().unwrap();
        assert_eq!(boxed, CONST_IDENT);

        let non_empty: crate::NonEmptyAscii<
            { crate::IDENT_MAX_LEN },
            crate::stl::AlphaUnderscore,
            crate::stl::AlphaNumUnderscore,
        > = CONST_IDENT.into();
        assert_eq!(non_empty.as_str(), "valid_Ident_1");
        assert_eq!(Ident::from(non_empty), CONST_IDENT);

        let sem_id = crate::SemId::unit();
        let sem_str = String::from(sem_id);
        assert_eq!(crate::SemId::try_from(sem_str.as_str()).unwrap(), sem_id);

        // AsRef, Borrow, Deref, From<&'static str>, to_ident, and Ident::from(subtype)
        let id_local = CONST_IDENT;
        let s_ref: &str = id_local.as_ref();
        assert_eq!(s_ref, "valid_Ident_1");
        let b_ref: &[u8] = id_local.as_ref();
        assert_eq!(b_ref, b"valid_Ident_1");
        let borrowed: &str = core::borrow::Borrow::borrow(&id_local);
        assert_eq!(borrowed, &*id_local);
        assert_eq!(Ident::from("valid_Ident_1"), CONST_IDENT);
        assert_eq!(CONST_TYPE.to_ident(), Ident::from(CONST_TYPE));
        assert_eq!(alloc::format!("{CONST_TYPE:?}"), "TypeName(\"ValidType\")");

        // Error branches: empty, oversize (> 100), invalid charset, and 0-length wire decode
        assert!(Ident::from_str("").is_err());
        let too_long = "a".repeat(crate::IDENT_MAX_LEN + 1);
        assert!(Ident::from_str(&too_long).is_err());
        assert!(Ident::try_from(too_long).is_err());
        assert!(TypeName::from_str("lowercase").is_err());
        assert!(
            crate::MaxLen::<16>::from_serialized_slice::<Ident>(&[0u8]).is_err(),
            "zero-length identifier must fail StrictDecode"
        );
    }

    #[test]
    #[should_panic(expected = "invalid identifier length")]
    fn ident_from_static_empty_panics() { let _ = Ident::from_static(""); }

    #[cfg(feature = "serde")]
    #[test]
    fn ident_serde_roundtrip() {
        let json = serde_json::to_string(&CONST_TYPE).unwrap();
        assert_eq!(json, "\"ValidType\"");
        let parsed: TypeName = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, CONST_TYPE);
        assert!(serde_json::from_str::<TypeName>("\"lowercaseStart\"").is_err());
    }
}
