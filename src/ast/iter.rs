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

//! Iterators over direct child subtype references of a [`Ty`] node.

use crate::ast::{ItemCase, Path};
use crate::{Cls, Ty, TypeRef};

/// Error reported when structural subtype checking against an AST [`Ty`] fails.
#[derive(Clone, Eq, PartialEq, Debug, Display, Error)]
#[display(doc_comments)]
pub enum CheckError {
    /// the type {0} at the current path {1} doesn't have subtypes
    NoSubtypes(Cls, Path),

    /// type {found} found when {expected} was expected at path {path}
    TypeMismatch {
        /// Expected [`Cls`] at `path`.
        expected: Cls,
        /// Actual [`Cls`] encountered at `path`.
        found: Cls,
        /// Structural [`Path`] where the mismatch occurred.
        path: Path,
    },

    /// only {checked} fields were checked out of {total} fields in total
    UncheckedFields {
        /// Number of child fields verified before completion.
        checked: u8,
        /// Total number of child fields defined on the type.
        total: u8,
    },
}

/// Owning iterator yielding direct child `Ref` items of a [`Ty`] in ordinal position order.
pub struct IntoIter<Ref: TypeRef> {
    ty: Ty<Ref>,
    pos: u8,
}

impl<Ref: TypeRef> From<Ty<Ref>> for IntoIter<Ref> {
    fn from(ty: Ty<Ref>) -> Self { IntoIter { ty, pos: 0 } }
}

impl<Ref: TypeRef> IntoIterator for Ty<Ref> {
    type Item = Ref;
    type IntoIter = IntoIter<Ref>;

    fn into_iter(self) -> Self::IntoIter { IntoIter::from(self) }
}

impl<Ref: TypeRef> Iterator for IntoIter<Ref> {
    type Item = Ref;

    fn next(&mut self) -> Option<Self::Item> {
        let ret = self.ty.ty_at(self.pos);
        self.pos += 1;
        ret.cloned()
    }
}

/// Borrowing iterator yielding `(&Ref, Option<ItemCase>)` pairs for each direct child subtype of a
/// [`Ty`].
pub struct Iter<'ty, Ref: TypeRef> {
    ty: &'ty Ty<Ref>,
    pos: u8,
}

impl<Ref: TypeRef> Ty<Ref> {
    /// Returns an [`Iter`] over direct child subtype references and their [`ItemCase`] roles.
    pub fn type_refs(&self) -> Iter<'_, Ref> { Iter::from(self) }
}

impl<Ref: TypeRef> Ty<Ref> {
    /// Returns an [`Iter`] over direct child subtype references and their [`ItemCase`] roles.
    pub fn iter(&self) -> Iter<'_, Ref> { self.into_iter() }
}

impl<'ty, Ref: TypeRef> From<&'ty Ty<Ref>> for Iter<'ty, Ref> {
    fn from(ty: &'ty Ty<Ref>) -> Self { Iter { ty, pos: 0 } }
}

impl<'ty, Ref: TypeRef> From<&'ty Ref> for Iter<'ty, Ref> {
    fn from(ty: &'ty Ref) -> Self { Self::from(ty.as_ty().unwrap_or(&Ty::UNIT)) }
}

impl<'ty, Ref: TypeRef> IntoIterator for &'ty Ty<Ref> {
    type Item = (&'ty Ref, Option<ItemCase>);
    type IntoIter = Iter<'ty, Ref>;

    fn into_iter(self) -> Self::IntoIter { Iter::from(self) }
}

impl<'ty, Ref: TypeRef + 'ty> Iterator for Iter<'ty, Ref> {
    type Item = (&'ty Ref, Option<ItemCase>);

    fn next(&mut self) -> Option<Self::Item> {
        let r = self.ty.ty_at(self.pos);
        let item = self.ty.case_at(self.pos);
        self.pos += 1;
        r.map(|r| (r, item))
    }
}

#[cfg(test)]
mod test {
    use alloc::string::ToString as _;
    use alloc::vec::Vec;

    use super::*;
    use crate::{SemId, Sizing, TranspileRef};

    #[test]
    fn into_iter_ref_iter_and_check_error_display() {
        let map_ty = Ty::<SemId>::Map(SemId::U8, SemId::BYTE, Sizing::U8);
        let borrowed: Vec<_> = map_ty.iter().collect();
        assert_eq!(borrowed, alloc::vec![
            (&SemId::U8, Some(ItemCase::MapKey)),
            (&SemId::BYTE, Some(ItemCase::MapValue)),
        ]);

        let owned: Vec<SemId> = map_ty.into_iter().collect();
        assert_eq!(owned, alloc::vec![SemId::U8, SemId::BYTE]);

        let embedded: TranspileRef = Ty::<TranspileRef>::Array(Ty::U8.into(), 4).into();
        assert_eq!(embedded.type_refs().count(), 1);
        let named = TranspileRef::Named(tn!("SomeType"));
        assert_eq!(named.type_refs().count(), 0);

        let e1 = CheckError::NoSubtypes(Cls::Primitive, Path::new());
        let e2 = CheckError::TypeMismatch {
            expected: Cls::Struct,
            found: Cls::Tuple,
            path: Path::new(),
        };
        let e3 = CheckError::UncheckedFields {
            checked: 1,
            total: 3,
        };
        assert!(e1.to_string().contains("doesn't have subtypes"));
        assert!(e2.to_string().contains("expected"));
        assert!(e3.to_string().contains("1 fields were checked out of 3"));
    }
}
