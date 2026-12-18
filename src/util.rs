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

use core::cmp::Ordering;
use core::fmt::{self, Display, Formatter};
use core::str::FromStr;
use std::env;

use amplify::confined::TinyVec;
use amplify::stringly::{impl_into_stringly_standard, impl_try_from_stringly_standard};

use crate::typelib::TypeLibId;
use crate::{Ident, STRICT_TYPES_LIB, SemId, VariantName};

#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Sizing {
    pub min: u64,
    pub max: u64,
}
impl_strict_struct!(Sizing, STRICT_TYPES_LIB; min, max);

impl Sizing {
    pub const U8: Sizing = Sizing {
        min: 0,
        max: u8::MAX as u64,
    };

    pub const U16: Sizing = Sizing {
        min: 0,
        max: u16::MAX as u64,
    };

    pub const U8_NONEMPTY: Sizing = Sizing {
        min: 1,
        max: u8::MAX as u64,
    };

    pub const U16_NONEMPTY: Sizing = Sizing {
        min: 1,
        max: u16::MAX as u64,
    };

    #[inline]
    pub const fn new(min: u64, max: u64) -> Self {
        assert!(min <= max, "Sizing min must be less than or equal to max");
        Sizing { min, max }
    }

    #[inline]
    pub const fn fixed(len: u64) -> Self { Sizing { min: len, max: len } }

    #[inline]
    pub const fn is_fixed(&self) -> bool { self.min == self.max }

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

#[derive(Clone, Eq, PartialEq, Hash, Debug)]
pub struct Variant {
    pub name: VariantName,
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
    #[inline]
    pub const fn named(tag: u8, name: VariantName) -> Variant { Variant { name, tag } }

    #[inline]
    pub const fn none() -> Variant {
        Variant {
            name: VariantName::from_static("none"),
            tag: 0,
        }
    }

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

#[derive(Clone, Eq, PartialEq, Debug, Display, Error)]
#[display("unknown name for the file format '{0}'")]
pub struct UnknownFormat(String);

#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Display)]
pub enum StlFormat {
    #[display("sty")]
    Source,
    #[display("stl")]
    Binary,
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

pub fn parse_args() -> (StlFormat, Option<String>) {
    let args: Vec<String> = env::args().collect();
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

#[derive(Clone, Eq, PartialEq, Hash, Debug, Display, From)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = order, dumb = { PreFragment::Digits(1) }, crate)]
#[display(inner)]
pub enum PreFragment {
    #[from]
    Ident(Ident),
    #[from]
    Digits(u128),
}

#[derive(Clone, Eq, PartialEq, Hash, Debug, Display)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = order, dumb = { BuildFragment::Ident(Ident::from("alpha")) }, crate)]
#[display(inner)]
pub enum BuildFragment {
    Ident(Ident),
    Digits(Ident),
}

// TODO: Manually implement Ord, PartialOrd
#[derive(Clone, Eq, PartialEq, Hash, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
pub struct SemVer {
    pub major: u16,
    pub minor: u16,
    pub patch: u16,
    pub pre: TinyVec<PreFragment>,
    pub build: TinyVec<BuildFragment>,
}

impl SemVer {
    pub fn new(major: u16, minor: u16, patch: u16) -> Self {
        SemVer {
            major,
            minor,
            patch,
            pre: empty!(),
            build: empty!(),
        }
    }
}

impl Display for SemVer {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;

        if !self.build.is_empty() {
            f.write_str("-")?;
        }
        let mut len = self.build.len();
        for item in &self.build {
            Display::fmt(item, f)?;
            len -= 1;
            if len > 0 {
                f.write_str(".")?;
            }
        }

        if !self.pre.is_empty() {
            f.write_str("+")?;
        }
        let mut len = self.pre.len();
        for item in &self.pre {
            Display::fmt(item, f)?;
            len -= 1;
            if len > 0 {
                f.write_str(".")?;
            }
        }
        Ok(())
    }
}

#[derive(
    Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Display, From
)]
pub enum Urn {
    #[from]
    #[display("urn:sten:lib:{0}", alt = "urn:sten:lib:{0:#}")]
    Lib(TypeLibId),

    #[from]
    #[display("urn:sten:id:{0}", alt = "urn:sten:id:{0:#}")]
    Type(SemId),
}

#[cfg(feature = "armor")]
pub mod strict_armor {
    use core::fmt::{Debug, Display};
    use core::str::FromStr;

    use amplify::confined;
    use armor::{ArmorHeader, ArmorParseError};

    use crate::{DeserializeError, StrictDeserialize, StrictSerialize};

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
        MismatchedId { actual: String, expected: String },

        /// unable to decode the provided ASCII armor. Details: {0}
        #[from]
        Deserialize(DeserializeError),

        /// ASCII armor contains more than 16MB of data.
        #[from(confined::Error)]
        TooLarge,

        #[from]
        #[display(inner)]
        Armor(ArmorParseError),
    }

    pub trait StrictArmor: StrictSerialize + StrictDeserialize {
        type Id: Copy + Eq + Debug + Display + FromStr<Err = baid64::Baid64ParseError>;

        const PLATE_TITLE: &'static str;

        fn armor_id(&self) -> Self::Id;
        fn checksum_armor(&self) -> bool { false }
        fn armor_headers(&self) -> Vec<ArmorHeader> { Vec::new() }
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

                fn ascii_armored_headers(&self) -> Vec<::armor::ArmorHeader> {
                    let mut headers = vec![::armor::ArmorHeader::new(
                        ::armor::ASCII_ARMOR_ID,
                        <$ty as $crate::StrictArmor>::armor_id(self).to_string(),
                    )];
                    headers.extend(<$ty as $crate::StrictArmor>::armor_headers(self));
                    headers
                }

                fn to_ascii_armored_data(&self) -> Vec<u8> {
                    use $crate::StrictSerialize as _;
                    self.to_strict_serialized::<{ ::amplify::confined::U24MAX }>()
                        .expect("data too large for ASCII armoring")
                        .release()
                }

                fn with_headers_data(
                    headers: Vec<::armor::ArmorHeader>,
                    data: Vec<u8>,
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
                    let mut me =
                        Self::from_strict_serialized::<{ ::amplify::confined::U24MAX }>(data)
                            .map_err($crate::StrictArmorError::from)?;
                    <$ty as $crate::StrictArmor>::parse_armor_headers(&mut me, headers)?;
                    let actual = <$ty as $crate::StrictArmor>::armor_id(&me);
                    if expected != actual {
                        return Err($crate::StrictArmorError::MismatchedId {
                            expected: expected.to_string(),
                            actual: actual.to_string(),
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
