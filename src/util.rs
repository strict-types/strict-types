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

//! Supporting utility types: collection [`Sizing`] bounds, enum/union [`Variant`] descriptors,
//! [`StlFormat`] CLI helpers, Semantic Versioning ([`SemVer`]), [`Urn`] identifiers, and ASCII
//! armoring ([`strict_armor`]).

use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;
use core::fmt::{self, Display, Formatter};
use core::str::FromStr;

use amplify::confined::{ConfinedAsciiError, NonEmptyAscii, TinyVec};
use amplify::stringly::{impl_into_stringly_standard, impl_try_from_stringly_standard};

use crate::stl::AlphaNumDash;
use crate::typelib::TypeLibId;
use crate::{IDENT_MAX_LEN, STRICT_TYPES_LIB, SemId, VariantName};

/// Inclusive element-count bounds (`min..=max`) confining a variable-length strict collection or
/// string.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Sizing {
    /// Minimum required number of elements (inclusive).
    pub min: u64,
    /// Maximum allowed number of elements (inclusive).
    pub max: u64,
}
impl_strict_struct!(Sizing, STRICT_TYPES_LIB; min, max);

impl Sizing {
    /// Sizing for collections with `0..=255` (`u8::MAX`) elements.
    pub const U8: Sizing = Sizing {
        min: 0,
        max: u8::MAX as u64,
    };

    /// Sizing for collections with `0..=65_535` (`u16::MAX`) elements.
    pub const U16: Sizing = Sizing {
        min: 0,
        max: u16::MAX as u64,
    };

    /// Sizing for non-empty collections with `1..=255` (`u8::MAX`) elements.
    pub const U8_NONEMPTY: Sizing = Sizing {
        min: 1,
        max: u8::MAX as u64,
    };

    /// Sizing for non-empty collections with `1..=65_535` (`u16::MAX`) elements.
    pub const U16_NONEMPTY: Sizing = Sizing {
        min: 1,
        max: u16::MAX as u64,
    };

    /// Constructs a [`Sizing`] with inclusive `[min, max]` bounds.
    ///
    /// # Panics
    ///
    /// Panics if `min > max`.
    #[inline]
    pub const fn new(min: u64, max: u64) -> Self {
        assert!(min <= max, "Sizing min must be less than or equal to max");
        Sizing { min, max }
    }

    /// Constructs a fixed-length [`Sizing`] with `min == max == len`.
    #[inline]
    pub const fn fixed(len: u64) -> Self { Sizing { min: len, max: len } }

    /// Returns `true` if `min == max`.
    #[inline]
    pub const fn is_fixed(&self) -> bool { self.min == self.max }

    /// Returns `true` if `len` lies within `self.min..=self.max`.
    #[inline]
    pub const fn check(&self, len: usize) -> bool {
        let len = len as u64;
        len >= self.min && len <= self.max
    }
}

impl Display for Sizing {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match (self.min, self.max) {
            (0, 0xFFFF) => Ok(()),
            (min, max) if min == max => write!(f, " ^ {min}"),
            (0, max) => write!(f, " ^ ..{max:#x}"),
            (min, 0xFFFF) => write!(f, " ^ {min}.."),
            (min, max) => write!(f, " ^ {min}..{max:#x}"),
        }
    }
}

/// Variant descriptor pairing a [`VariantName`] with its `u8` tag discriminant in an enum or
/// union.
///
/// Ordered lexicographically by `(tag, name)`.
#[derive(Clone, Eq, PartialEq, Hash, Debug)]
pub struct Variant {
    /// Strict identifier of the variant.
    pub name: VariantName,
    /// Numeric 1-byte discriminant tag (`0..=255`).
    pub tag: u8,
}
impl_strict_struct!(Variant, STRICT_TYPES_LIB; name, tag);

#[cfg(feature = "serde")]
// The manual serde implementation is needed due to `Variant` being used as a key in maps (like enum
// or union fields), and serde text implementations such as JSON can't serialize map keys if they
// are not strings. This solves the issue, by putting string serialization of `Variant` for
// human-readable serializers
mod _serde {
    use alloc::format;
    use core::str::FromStr;

    use serde::ser::SerializeStruct;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::*;

    impl Serialize for Variant {
        fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
        where S: Serializer {
            if serializer.is_human_readable() {
                serializer.collect_str(&format_args!("{}:{}", self.name, self.tag))
            } else {
                let mut s = serializer.serialize_struct("Variant", 2)?;
                s.serialize_field("name", &self.name)?;
                s.serialize_field("tag", &self.tag)?;
                s.end()
            }
        }
    }

    impl<'de> Deserialize<'de> for Variant {
        fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
        where D: Deserializer<'de> {
            if deserializer.is_human_readable() {
                let s = amplify::serde::DeserBorrowStr::deserialize(deserializer)?;
                let mut split = s.split(':');
                let (name, tag) = (split.next(), split.next());
                if split.next().is_some() {
                    return Err(serde::de::Error::custom(format!(
                        "Invalid variant format: '{s}'. Expected 'name:tag'"
                    )));
                }
                match (name, tag) {
                    (Some(name), Some(tag)) => {
                        let name = VariantName::from_str(name).map_err(|e| {
                            serde::de::Error::custom(format!("Invalid variant name: {e}"))
                        })?;
                        let tag = tag.parse::<u8>().map_err(|e| {
                            serde::de::Error::custom(format!("Invalid variant tag: {e}"))
                        })?;
                        Ok(Variant { name, tag })
                    }
                    _ => Err(serde::de::Error::custom(format!(
                        "Invalid variant format: '{s}'. Expected 'name:tag'"
                    ))),
                }
            } else {
                #[cfg_attr(feature = "serde", derive(Deserialize), serde(rename = "Variant"))]
                struct VariantFields {
                    name: VariantName,
                    tag: u8,
                }
                let VariantFields { name, tag } = VariantFields::deserialize(deserializer)?;
                Ok(Variant { name, tag })
            }
        }
    }
}

impl Variant {
    /// Constructs a [`Variant`] with `tag` and `name`.
    #[inline]
    pub const fn named(tag: u8, name: VariantName) -> Variant { Variant { name, tag } }

    /// Returns the canonical `Option::None` variant (`none` with tag `0`).
    #[inline]
    pub const fn none() -> Variant {
        Variant {
            name: VariantName::from_static("none"),
            tag: 0,
        }
    }

    /// Returns the canonical `Option::Some` variant (`some` with tag `1`).
    #[inline]
    pub const fn some() -> Variant {
        Variant {
            name: VariantName::from_static("some"),
            tag: 1,
        }
    }
}

impl PartialOrd for Variant {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.cmp(other)) }
}

impl Ord for Variant {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        (self.tag, &self.name).cmp(&(other.tag, &other.name))
    }
}

impl Display for Variant {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)?;
        Ok(())
    }
}

/// Error returned when parsing an unrecognized strict type library serialization format extension.
#[derive(Clone, Eq, PartialEq, Debug, Display, Error)]
#[display("unknown name for the file format '{0}'")]
pub struct UnknownFormat(String);

/// Serialization format for strict type library (`.sty`, `.stl`, `.sta`) files.
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Display)]
pub enum StlFormat {
    /// Human-readable symbolic strict type source format (`.sty`).
    #[display("sty")]
    Source,
    /// Deterministic binary strict-encoded library format (`.stl`).
    #[display("stl")]
    Binary,
    /// Base64 ASCII-armored strict type library format (`.sta`).
    #[cfg(feature = "armor")]
    #[display("sta")]
    Armored,
}

impl FromStr for StlFormat {
    type Err = UnknownFormat;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "stl" => Ok(StlFormat::Binary),
            #[cfg(feature = "armor")]
            "sta" => Ok(StlFormat::Armored),
            "sty" => Ok(StlFormat::Source),
            invalid => Err(UnknownFormat(invalid.to_owned())),
        }
    }
}
impl_try_from_stringly_standard!(StlFormat);
impl_into_stringly_standard!(StlFormat);

/// Parses CLI arguments (`[--sty|--stl|--sta] [dir]`) used by strict type library generator
/// binaries.
#[cfg(feature = "std")]
pub fn parse_args() -> (StlFormat, Option<String>) {
    let args: Vec<String> = std::env::args().collect();
    let ext = args
        .get(1)
        .map(String::as_str)
        .map(|s| s.trim_start_matches("--"))
        .unwrap_or("sty");
    let format = StlFormat::from_str(ext).expect("unrecognized file format argument");
    let dir = match args.len() {
        1 => None,
        2 | 3 => Some(args.get(2).cloned().unwrap_or_else(|| s!("stl"))),
        _ => panic!("invalid argument count"),
    };
    (format, dir)
}

/// Validated non-empty ASCII identifier (`[0-9A-Za-z-]`, up to [`IDENT_MAX_LEN`] chars) used in
/// [`SemVer`] pre-release and build metadata segments.
#[derive(
    Wrapper, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Display, From
)]
#[wrapper(Deref, AsSlice)]
#[display(inner)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(
    lib = STRICT_TYPES_LIB,
    dumb = Self(NonEmptyAscii::try_from_str("alpha").unwrap()),
    crate
)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(transparent))]
pub struct SemVerIdent(NonEmptyAscii<IDENT_MAX_LEN, AlphaNumDash, AlphaNumDash>);

impl SemVerIdent {
    /// Returns the identifier as a `&str` slice.
    pub fn as_str(&self) -> &str { self.0.as_str() }
}

impl FromStr for SemVerIdent {
    type Err = ConfinedAsciiError;

    fn from_str(s: &str) -> Result<Self, Self::Err> { NonEmptyAscii::from_str(s).map(Self) }
}

/// Dot-separated identifier within a [`SemVer`] pre-release tag (`-alpha.1`).
#[derive(Clone, Eq, PartialEq, Hash, Debug, Display, From)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = order, dumb = { PreFragment::Digits(1) }, crate)]
#[display(inner)]
pub enum PreFragment {
    /// Alphanumeric or hyphenated pre-release identifier.
    #[from]
    Ident(SemVerIdent),
    /// Numeric pre-release identifier (without leading zeroes).
    #[from]
    Digits(u128),
}

impl PartialOrd for PreFragment {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.cmp(other)) }
}

impl Ord for PreFragment {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        // SemVer 2.0.0 §11.4.1: numeric identifiers always have lower precedence than non-numeric.
        match (self, other) {
            (PreFragment::Digits(a), PreFragment::Digits(b)) => a.cmp(b),
            (PreFragment::Digits(_), PreFragment::Ident(_)) => Ordering::Less,
            (PreFragment::Ident(_), PreFragment::Digits(_)) => Ordering::Greater,
            (PreFragment::Ident(a), PreFragment::Ident(b)) => a.as_str().cmp(b.as_str()),
        }
    }
}

impl FromStr for PreFragment {
    type Err = SemVerError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let ident = SemVerIdent::from_str(s)?;
        if s.bytes().all(|b| b.is_ascii_digit()) {
            if s.len() > 1 && s.starts_with('0') {
                return Err(SemVerError::InvalidNumber(s.to_owned()));
            }
            let n = s
                .parse::<u128>()
                .map_err(|_| SemVerError::InvalidNumber(s.to_owned()))?;
            return Ok(PreFragment::Digits(n));
        }
        Ok(PreFragment::Ident(ident))
    }
}

/// Dot-separated identifier within [`SemVer`] build metadata (`+20261223.sha-deadbeef`).
#[derive(Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Display, From)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = order, dumb = { BuildFragment::Digits(1) }, crate)]
#[display(inner)]
pub enum BuildFragment {
    /// Alphanumeric or hyphenated build metadata identifier (including zero-padded digit strings).
    #[from]
    Ident(SemVerIdent),
    /// Non-zero-padded numeric build metadata identifier.
    #[from]
    Digits(u128),
}

impl FromStr for BuildFragment {
    type Err = ConfinedAsciiError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let ident = SemVerIdent::from_str(s)?;
        if s.bytes().all(|b| b.is_ascii_digit())
            && !(s.len() > 1 && s.starts_with('0'))
            && let Ok(n) = s.parse::<u128>()
        {
            return Ok(BuildFragment::Digits(n));
        }
        Ok(BuildFragment::Ident(ident))
    }
}

/// Semantic Version 2.0.0 (`MAJOR.MINOR.PATCH[-pre][+build]`) with `u16` core version numbers.
#[derive(Clone, Eq, PartialEq, Hash, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
pub struct SemVer {
    /// Incompatible API major version number.
    pub major: u16,
    /// Backwards-compatible feature minor version number.
    pub minor: u16,
    /// Backwards-compatible bugfix patch version number.
    pub patch: u16,
    /// Optional dot-separated pre-release identifiers.
    pub pre: TinyVec<PreFragment>,
    /// Optional dot-separated build metadata identifiers.
    pub build: TinyVec<BuildFragment>,
}

impl SemVer {
    /// Constructs a release [`SemVer`] (`major.minor.patch`) with empty `pre` and `build`
    /// metadata.
    pub fn new(major: u16, minor: u16, patch: u16) -> Self {
        SemVer {
            major,
            minor,
            patch,
            pre: empty!(),
            build: empty!(),
        }
    }

    /// Compares two versions according to SemVer 2.0.0 §11 precedence rules (ignoring build
    /// metadata).
    pub fn precedence_cmp(&self, other: &Self) -> Ordering {
        match (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch)) {
            Ordering::Equal => {}
            ord => return ord,
        }
        match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => Ordering::Equal,
            // A normal version has higher precedence than a pre-release version.
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => self.pre.as_slice().cmp(other.pre.as_slice()),
        }
    }
}

impl PartialOrd for SemVer {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.cmp(other)) }
}

impl Ord for SemVer {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        self.precedence_cmp(other)
            .then_with(|| self.build.as_slice().cmp(other.build.as_slice()))
    }
}

/// Error returned when parsing a [`SemVer`] or [`PreFragment`] from a string.
#[derive(Clone, Eq, PartialEq, Debug, Display, Error, From)]
#[display(doc_comments)]
pub enum SemVerError {
    /// invalid SemVer version string `{0}`.
    InvalidSyntax(String),

    /// invalid SemVer numeric component `{0}`.
    InvalidNumber(String),

    /// Invalid ASCII character or length in a pre-release or build metadata fragment.
    #[from]
    #[display(inner)]
    InvalidFragment(ConfinedAsciiError),

    /// SemVer contains more than 255 pre-release or build fragments.
    TooManyFragments,
}

impl FromStr for SemVer {
    type Err = SemVerError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (ver_pre, build_str) = match s.split_once('+') {
            Some((lhs, rhs)) => {
                if rhs.is_empty() {
                    return Err(SemVerError::InvalidSyntax(s.to_owned()));
                }
                (lhs, Some(rhs))
            }
            None => (s, None),
        };
        let (core_str, pre_str) = match ver_pre.split_once('-') {
            Some((lhs, rhs)) => {
                if rhs.is_empty() {
                    return Err(SemVerError::InvalidSyntax(s.to_owned()));
                }
                (lhs, Some(rhs))
            }
            None => (ver_pre, None),
        };
        let mut parts = core_str.split('.');
        let parse_u16 = |part: Option<&str>| -> Result<u16, SemVerError> {
            let p = part.ok_or_else(|| SemVerError::InvalidSyntax(s.to_owned()))?;
            if p.is_empty() || (p.len() > 1 && p.starts_with('0')) {
                return Err(SemVerError::InvalidNumber(p.to_owned()));
            }
            p.parse::<u16>()
                .map_err(|_| SemVerError::InvalidNumber(p.to_owned()))
        };
        let major = parse_u16(parts.next())?;
        let minor = parse_u16(parts.next())?;
        let patch = parse_u16(parts.next())?;
        if parts.next().is_some() {
            return Err(SemVerError::InvalidSyntax(s.to_owned()));
        }

        let pre = match pre_str {
            None => empty!(),
            Some(pre_s) => {
                let items = pre_s
                    .split('.')
                    .map(PreFragment::from_str)
                    .collect::<Result<Vec<_>, _>>()?;
                TinyVec::try_from(items).map_err(|_| SemVerError::TooManyFragments)?
            }
        };
        let build = match build_str {
            None => empty!(),
            Some(build_s) => {
                let items = build_s
                    .split('.')
                    .map(BuildFragment::from_str)
                    .collect::<Result<Vec<_>, _>>()?;
                TinyVec::try_from(items).map_err(|_| SemVerError::TooManyFragments)?
            }
        };

        Ok(SemVer {
            major,
            minor,
            patch,
            pre,
            build,
        })
    }
}

impl Display for SemVer {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;

        if !self.pre.is_empty() {
            f.write_str("-")?;
            for (idx, item) in self.pre.iter().enumerate() {
                if idx > 0 {
                    f.write_str(".")?;
                }
                Display::fmt(item, f)?;
            }
        }

        if !self.build.is_empty() {
            f.write_str("+")?;
            for (idx, item) in self.build.iter().enumerate() {
                if idx > 0 {
                    f.write_str(".")?;
                }
                Display::fmt(item, f)?;
            }
        }
        Ok(())
    }
}

/// Uniform Resource Name (`urn:sten:...`) identifying a strict [`TypeLibId`] or [`SemId`].
#[derive(
    Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Display, From
)]
pub enum Urn {
    /// URN for a compiled strict type library (`urn:sten:lib:<id>`).
    #[from]
    #[display("urn:sten:lib:{0}", alt = "urn:sten:lib:{0:#}")]
    Lib(TypeLibId),

    /// URN for a strict semantic type commitment (`urn:sten:id:<id>`).
    #[from]
    #[display("urn:sten:id:{0}", alt = "urn:sten:id:{0:#}")]
    Type(SemId),
}

/// ASCII-armored serialization support for strict-serialized artifacts (`armor` feature).
#[cfg(feature = "armor")]
pub mod strict_armor {
    use alloc::string::String;
    use alloc::vec::Vec;
    use core::fmt::{Debug, Display};
    use core::str::FromStr;

    use amplify::confined;
    use armor::{ArmorHeader, ArmorParseError};

    use crate::{DeserializeError, StrictDeserialize, StrictSerialize};

    /// Error returned when decoding or verifying an ASCII-armored strict artifact.
    #[derive(Debug, Display, Error, From)]
    #[display(doc_comments)]
    pub enum StrictArmorError {
        /// ASCII armor misses required Id header.
        MissedId,

        /// multiple Id headers.
        MultipleIds,

        /// Id header of the ASCII armor contains unparsable information. Details: {0}
        #[from]
        InvalidId(baid64::Baid64ParseError),

        /// the actual ASCII armor doesn't match the provided id.
        ///
        /// Actual id: {actual}.
        ///
        /// Expected id: {expected}.
        MismatchedId {
            /// Cryptographic ID computed from the decoded payload.
            actual: String,
            /// Cryptographic ID declared in the ASCII armor `Id` header.
            expected: String,
        },

        /// unable to decode the provided ASCII armor. Details: {0}
        #[from]
        Deserialize(DeserializeError),

        /// ASCII armor contains more than 16MB of data.
        #[from(confined::Error)]
        TooLarge,

        /// Underlying ASCII-armor framing or Base64 parse failure.
        #[from]
        #[display(inner)]
        Armor(ArmorParseError),
    }

    /// Trait connecting a [`StrictSerialize`] + [`StrictDeserialize`] artifact with Base64 ASCII
    /// armoring and `Id`-header verification.
    pub trait StrictArmor: StrictSerialize + StrictDeserialize {
        /// Cryptographic identifier type verified against the `Id` armor header.
        type Id: Copy + Eq + Debug + Display + FromStr<Err = baid64::Baid64ParseError>;

        /// Title used in `-----BEGIN <PLATE_TITLE>-----` / `-----END <PLATE_TITLE>-----` banners.
        const PLATE_TITLE: &'static str;

        /// Computes the cryptographic identifier of `self`.
        fn armor_id(&self) -> Self::Id;
        /// Whether to embed an additional checksum header in the armor block.
        fn checksum_armor(&self) -> bool { false }
        /// Returns extra [`ArmorHeader`] entries to include after the `Id` header.
        fn armor_headers(&self) -> Vec<ArmorHeader> { Vec::new() }
        /// Validates or extracts metadata from parsed [`ArmorHeader`]s during decoding.
        fn parse_armor_headers(
            &mut self,
            _headers: Vec<ArmorHeader>,
        ) -> Result<(), StrictArmorError> {
            Ok(())
        }
    }

    macro_rules! impl_ascii_armor {
        ($ty:ty) => {
            impl ::armor::AsciiArmor for $ty {
                type Err = $crate::StrictArmorError;
                const PLATE_TITLE: &'static str = <$ty as $crate::StrictArmor>::PLATE_TITLE;

                fn ascii_armored_headers(&self) -> ::alloc::vec::Vec<::armor::ArmorHeader> {
                    let mut headers = $crate::__vec![::armor::ArmorHeader::new(
                        ::armor::ASCII_ARMOR_ID,
                        ::alloc::string::ToString::to_string(
                            &<$ty as $crate::StrictArmor>::armor_id(self)
                        ),
                    )];
                    headers.extend(<$ty as $crate::StrictArmor>::armor_headers(self));
                    headers
                }

                fn to_ascii_armored_data(&self) -> ::alloc::vec::Vec<u8> {
                    use $crate::StrictSerialize as _;
                    self.to_strict_serialized()
                        .expect("data too large for ASCII armoring")
                        .release()
                }

                fn with_headers_data(
                    headers: ::alloc::vec::Vec<::armor::ArmorHeader>,
                    data: ::alloc::vec::Vec<u8>,
                ) -> Result<Self, Self::Err> {
                    use core::str::FromStr as _;

                    use $crate::StrictDeserialize as _;

                    let id = headers
                        .iter()
                        .find(|h| h.title == ::armor::ASCII_ARMOR_ID)
                        .ok_or($crate::StrictArmorError::MissedId)?;
                    if id.values.is_empty() || id.values.len() > 1 {
                        return Err($crate::StrictArmorError::MultipleIds);
                    }
                    let expected = <<$ty as $crate::StrictArmor>::Id>::from_str(&id.values[0])
                        .map_err($crate::StrictArmorError::from)?;
                    let data = ::amplify::confined::Confined::try_from(data)
                        .map_err($crate::StrictArmorError::from)?;
                    let mut me = Self::from_strict_serialized(data)
                        .map_err($crate::StrictArmorError::from)?;
                    <$ty as $crate::StrictArmor>::parse_armor_headers(&mut me, headers)?;
                    let actual = <$ty as $crate::StrictArmor>::armor_id(&me);
                    if expected != actual {
                        return Err($crate::StrictArmorError::MismatchedId {
                            expected: ::alloc::string::ToString::to_string(&expected),
                            actual: ::alloc::string::ToString::to_string(&actual),
                        });
                    }
                    Ok(me)
                }
            }
        };
    }

    pub(crate) use impl_ascii_armor;
}

#[cfg(test)]
mod test {
    use alloc::collections::BTreeMap;
    use alloc::string::ToString as _;

    use strict_encoding_test::test_object_encoding_roundtrip;

    use crate::{Sizing, Variant};

    #[test]
    fn variant_eq_ord_invariants() {
        let a0 = Variant::named(0, vname!("a"));
        let b0 = Variant::named(0, vname!("b"));
        let b1 = Variant::named(1, vname!("b"));

        assert_ne!(a0, b0);
        assert_ne!(b0, b1);
        assert_ne!(a0, b1);
        assert!(a0 < b0);
        assert!(b0 < b1);
        assert!(a0 < b1);

        let mut map = BTreeMap::new();
        map.insert(a0.clone(), 1);
        map.insert(b0.clone(), 2);
        map.insert(b1.clone(), 3);
        assert_eq!(map.len(), 3);
        assert_eq!(map.get(&a0), Some(&1));
        assert_eq!(map.get(&b0), Some(&2));
        assert_eq!(map.get(&b1), Some(&3));

        test_object_encoding_roundtrip::<_, 1024>(&a0).unwrap();
        test_object_encoding_roundtrip::<_, 1024>(&Sizing::new(1, 255)).unwrap();
    }

    #[test]
    #[should_panic(expected = "Sizing min must be less than or equal to max")]
    fn sizing_invalid_bounds_panics() { let _ = Sizing::new(10, 5); }

    #[test]
    fn semver_format_parse_and_precedence() {
        use core::cmp::Ordering;

        use crate::SemVer;

        let v: SemVer = "3.0.0-beta.2+20261223.001.sha-deadbeef".parse().unwrap();
        assert_eq!(v.to_string(), "3.0.0-beta.2+20261223.001.sha-deadbeef");
        test_object_encoding_roundtrip::<_, 1024>(&v).unwrap();

        let alpha: SemVer = "1.0.0-alpha".parse().unwrap();
        let alpha1: SemVer = "1.0.0-alpha.1".parse().unwrap();
        let alpha_beta: SemVer = "1.0.0-alpha.beta".parse().unwrap();
        let beta: SemVer = "1.0.0-beta".parse().unwrap();
        let beta2: SemVer = "1.0.0-beta.2".parse().unwrap();
        let beta11: SemVer = "1.0.0-beta.11".parse().unwrap();
        let rc1: SemVer = "1.0.0-rc.1".parse().unwrap();
        let rel: SemVer = "1.0.0".parse().unwrap();
        let rel_b: SemVer = "1.0.0+build.1".parse().unwrap();
        assert!(alpha < alpha1);
        assert!(alpha1 < alpha_beta);
        assert!(alpha_beta < beta);
        assert!(beta < beta2);
        assert!(beta2 < beta11);
        assert!(beta11 < rc1);
        assert!(rc1 < rel);
        assert_eq!(rel.precedence_cmp(&rel_b), Ordering::Equal);

        assert!("01.0.0".parse::<SemVer>().is_err());
        assert!("1.0.0-01".parse::<SemVer>().is_err());
        assert!("1.0.0-".parse::<SemVer>().is_err());
        assert!("1.0.0+".parse::<SemVer>().is_err());
        assert!("1.0".parse::<SemVer>().is_err());
        assert!("1.0.0.0".parse::<SemVer>().is_err());
        assert!("1.0.70000".parse::<SemVer>().is_err());
        let huge_num = alloc::format!("1.0.0-{}", "9".repeat(45));
        assert!(huge_num.parse::<SemVer>().is_err());

        // Multi-fragment pre-release and build metadata formatting + total Ord
        let multi: SemVer = "2.1.3-rc.1.x+2026.01.sha".parse().unwrap();
        assert_eq!(multi.to_string(), "2.1.3-rc.1.x+2026.01.sha");
        let base = SemVer::new(2, 1, 3);
        assert_eq!(base.to_string(), "2.1.3");
        assert_eq!(base.precedence_cmp(&multi), Ordering::Greater);
        assert_eq!(
            base.precedence_cmp(&SemVer::new(1, 9, 9)),
            Ordering::Greater
        );
        assert!(rel < rel_b); // total Ord compares build metadata as tie-breaker
        assert!(alpha_beta > alpha1); // Ident > Digits branch in PreFragment::cmp
    }

    #[test]
    fn sizing_stl_format_variant_and_urn_helpers() {
        use alloc::string::String;
        use core::str::FromStr;

        use crate::{SemId, StlFormat, TypeLibId, Urn};

        let fixed = Sizing::fixed(8);
        assert!(fixed.is_fixed());
        assert!(!Sizing::U8.is_fixed());
        assert!(fixed.check(8));
        assert!(!fixed.check(7));
        assert!(!fixed.check(9));
        assert_eq!(Sizing::U16.to_string(), "");
        assert_eq!(fixed.to_string(), " ^ 8");
        assert_eq!(Sizing::U8.to_string(), " ^ ..0xff");
        assert_eq!(Sizing::U16_NONEMPTY.to_string(), " ^ 1..");
        assert_eq!(Sizing::U8_NONEMPTY.to_string(), " ^ 1..0xff");

        assert_eq!(Variant::none(), Variant::named(0, vname!("none")));
        assert_eq!(Variant::some(), Variant::named(1, vname!("some")));

        assert_eq!(StlFormat::from_str("stl").unwrap(), StlFormat::Binary);
        assert_eq!(StlFormat::from_str("sty").unwrap(), StlFormat::Source);
        assert_eq!(String::from(StlFormat::Binary), "stl");
        assert_eq!(StlFormat::try_from("sty").unwrap(), StlFormat::Source);
        let err = StlFormat::from_str("toml").unwrap_err();
        assert!(err.to_string().contains("toml"));
        #[cfg(feature = "armor")]
        assert_eq!(StlFormat::from_str("sta").unwrap(), StlFormat::Armored);

        let u_type = Urn::from(SemId::UNIT);
        assert!(u_type.to_string().starts_with("urn:sten:id:semid:"));
        assert!(alloc::format!("{u_type:#}").starts_with("urn:sten:id:"));

        let lib_id = TypeLibId::from_byte_array([0x11; 32]);
        let u_lib = Urn::from(lib_id);
        assert!(u_lib.to_string().starts_with("urn:sten:lib:stl:"));
        assert!(alloc::format!("{u_lib:#}").starts_with("urn:sten:lib:"));
    }

    #[cfg(feature = "armor")]
    #[test]
    fn strict_armor_default_methods_and_invalid_id() {
        use armor::AsciiArmor as _;

        use crate::StrictArmor as _;
        use crate::stl::std_stl;

        let std = std_stl();
        assert!(!std.checksum_armor());
        let armored = std.to_ascii_armored_string();
        let bad_id = armored.replacen(&alloc::format!("Id: {}", std.id()), "Id: not-a-baid64", 1);
        assert!(matches!(
            crate::TypeLib::from_ascii_armored_str(&bad_id),
            Err(crate::StrictArmorError::InvalidId(_))
        ));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn variant_serde_roundtrip() {
        use crate::StrictDumb;
        let variant_orig = Variant::strict_dumb();

        // CBOR
        let mut buf = Vec::new();
        ciborium::into_writer(&variant_orig, &mut buf).unwrap();
        let variant_post: Variant = ciborium::from_reader(&buf[..]).unwrap();
        assert_eq!(variant_orig, variant_post);

        // JSON
        let variant_str = serde_json::to_string(&variant_orig).unwrap();
        let variant_post: Variant = serde_json::from_str(&variant_str).unwrap();
        assert_eq!(variant_orig, variant_post);

        // YAML
        let variant_str = serde_yaml::to_string(&variant_orig).unwrap();
        let variant_post: Variant = serde_yaml::from_str(&variant_str).unwrap();
        assert_eq!(variant_orig, variant_post);
    }
}
