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

//! Path accessors into strict values.

use core::fmt::{self, Display, Formatter};
use core::slice;

use amplify::confined::{SmallVec, TinyBlob, TinyString};
use amplify::num::u1024;

use crate::value::{EnumTag, StrictNum};
use crate::{FieldName, STRICT_TYPES_LIB, StrictVal};

// TODO: Convert into `StrictKey` and use in `StrictVal::Map` for key value repr.
#[derive(Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, From)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = order, dumb = Self::Number(strict_dumb!()), crate)]
#[cfg_attr(
    feature = "serde",
    derive(Serialize, Deserialize),
    serde(rename_all = "camelCase")
)]
#[non_exhaustive]
pub enum KeyStep {
    #[from]
    Number(u128),

    #[from]
    TinyBlob(TinyBlob),

    #[from]
    TinyString(TinyString),
}

impl KeyStep {
    pub fn has_match(&self, val: &StrictVal) -> bool {
        match (self, val) {
            (KeyStep::Number(no), StrictVal::Enum(EnumTag::Ord(tag))) if *tag as u128 == *no => {
                true
            }
            (KeyStep::Number(num1), StrictVal::Number(StrictNum::Uint(num2)))
                if *num1 == *num2 as u128 =>
            {
                true
            }
            (KeyStep::Number(num1), StrictVal::Number(StrictNum::BigUint(num2)))
                if u1024::from(*num1) == *num2 =>
            {
                true
            }
            (KeyStep::Number(num1), StrictVal::Number(StrictNum::Int(num2)))
                if *num2 >= 0 && *num1 == *num2 as u128 =>
            {
                true
            }
            (KeyStep::TinyBlob(blob1), StrictVal::Bytes(blob2))
                if blob1.as_slice() == blob2.as_slice() =>
            {
                true
            }
            (KeyStep::TinyString(s1), StrictVal::String(s2)) if s1.as_str() == s2.as_str() => true,
            _ => false,
        }
    }
}

impl Display for KeyStep {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            KeyStep::Number(num) => Display::fmt(num, f),
            KeyStep::TinyBlob(data) => {
                f.write_str("0h")?;
                for byte in data {
                    write!(f, "{byte:02X}")?;
                }
                Ok(())
            }
            KeyStep::TinyString(s) => {
                let s = s.replace('"', "\\\"");
                f.write_str(&s)
            }
        }
    }
}

#[derive(Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Display, From)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = order, dumb = Self::UnnamedField(strict_dumb!()), crate)]
#[cfg_attr(
    feature = "serde",
    derive(Serialize, Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum Step {
    #[display(".{0}")]
    #[from]
    NamedField(FieldName),

    #[display(".{0}")]
    #[from]
    UnnamedField(u8),

    #[display("[{0}]")]
    Index(u32),

    #[display("{{{0}}}")]
    #[from]
    Key(KeyStep),
}

#[derive(
    Wrapper, WrapperMut, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Default, From
)]
#[wrapper(Deref)]
#[wrapper_mut(DerefMut)]
#[derive(StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(transparent))]
pub struct Path(SmallVec<Step>);

impl Path {
    pub fn new() -> Path { Path::default() }

    pub fn with(step: Step) -> Path { Path(small_vec!(step)) }

    pub fn iter(&self) -> slice::Iter<'_, Step> { self.0.iter() }
}

impl<'path> IntoIterator for &'path Path {
    type Item = &'path Step;
    type IntoIter = slice::Iter<'path, Step>;

    fn into_iter(self) -> Self::IntoIter { self.0.iter() }
}

impl Display for Path {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        for step in self {
            Display::fmt(step, f)?;
        }
        Ok(())
    }
}

// TODO: Implement FromStr for value Path expressions

#[derive(Clone, PartialEq, Eq, Debug, Display, Error)]
#[display(doc_comments)]
pub enum PathError {
    /// collection has less items than requested in the path ({0} vs {1}).
    CollectionIndexOutOfBounds(u32, usize),
    /// tuple has less fields than requested in the path ({0} vs {1}).
    FieldNoOutOfBounds(u8, usize),
    /// struct doesn't have field named `{0}`.
    UnknownFieldName(FieldName),
    /// map doesn't have key named `{0}`.
    UnknownKey(KeyStep),
    /// path doesn't match value at step {0}.
    TypeMismatch(Step, StrictVal),
}

impl StrictVal {
    pub fn at_path<'p>(
        &self,
        path: impl IntoIterator<Item = &'p Step>,
    ) -> Result<&StrictVal, PathError> {
        let mut cur = self;
        for step in path {
            cur = match (cur, step) {
                (StrictVal::Tuple(fields), Step::UnnamedField(no))
                    if *no as usize >= fields.len() =>
                {
                    return Err(PathError::FieldNoOutOfBounds(*no, fields.len()));
                }
                (StrictVal::Tuple(fields), Step::UnnamedField(no)) => &fields[*no as usize],
                (StrictVal::Struct(fields), Step::NamedField(name)) => fields
                    .get(name)
                    .ok_or_else(|| PathError::UnknownFieldName(name.clone()))?,
                (StrictVal::Struct(fields), Step::UnnamedField(no)) => fields
                    .get_index(*no as usize)
                    .map(|(_, v)| v)
                    .ok_or(PathError::FieldNoOutOfBounds(*no, fields.len()))?,
                (StrictVal::Union(EnumTag::Ord(tag), content), Step::UnnamedField(no))
                    if tag == no =>
                {
                    content.as_ref()
                }
                (StrictVal::Union(EnumTag::Name(vname), content), Step::NamedField(name))
                    if vname.as_str() == name.as_str() =>
                {
                    content.as_ref()
                }
                (StrictVal::List(items) | StrictVal::Set(items), Step::Index(idx))
                    if *idx as usize >= items.len() =>
                {
                    return Err(PathError::CollectionIndexOutOfBounds(*idx, items.len()));
                }
                (StrictVal::List(items) | StrictVal::Set(items), Step::Index(idx)) => {
                    &items[*idx as usize]
                }
                (StrictVal::Map(items), Step::Key(idx)) => items
                    .iter()
                    .find(|(key, _)| idx.has_match(key))
                    .map(|(_, val)| val)
                    .ok_or_else(|| PathError::UnknownKey(idx.clone()))?,
                (val, step) => return Err(PathError::TypeMismatch(step.clone(), val.clone())),
            };
        }
        Ok(cur)
    }
}

#[cfg(test)]
mod test {
    use alloc::string::ToString as _;

    use super::*;

    #[test]
    fn multi_step_value_path_traversal() {
        let nested = ston!(
            outer StrictVal::tuple([
                StrictVal::list([sv!(10u8), StrictVal::map([(7u64, "target")])]),
                sv!("sibling")
            ])
        );

        let mut path = Path::new();
        path.push(Step::NamedField(fname!("outer"))).unwrap();
        path.push(Step::UnnamedField(0)).unwrap();
        path.push(Step::Index(1)).unwrap();
        path.push(Step::Key(KeyStep::Number(7))).unwrap();

        assert_eq!(nested.at_path(&path).unwrap(), &sv!("target"));
        assert_eq!(path.to_string(), ".outer.0[1]{7}");

        let mut oob = Path::new();
        oob.push(Step::NamedField(fname!("outer"))).unwrap();
        oob.push(Step::UnnamedField(9)).unwrap();
        assert_eq!(
            nested.at_path(&oob),
            Err(PathError::FieldNoOutOfBounds(9, 2))
        );
    }
}
