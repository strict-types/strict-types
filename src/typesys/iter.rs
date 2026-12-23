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

//! Depth-first structural traversal ([`TypeTree`], [`TypeTreeIter`], [`TypeInfo`]) of types within
//! a [`SymbolicSys`].

use alloc::vec::Vec;
use core::mem::{swap, take};

use amplify::confined::{Confined, TinyVec};

use crate::ast::ItemCase;
use crate::layout::MemoryLayout;
use crate::typesys::TypeFqn;
use crate::{STRICT_TYPES_LIB, SemId, Sizing, SymbolicSys, Ty, ast};

/// Rooted view of a single type and its transitive subtypes inside a [`SymbolicSys`].
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub struct TypeTree<'sys> {
    sem_id: SemId,
    sys: &'sys SymbolicSys,
}

impl<'sys> TypeTree<'sys> {
    pub(super) fn new(sem_id: SemId, sys: &'sys SymbolicSys) -> Self { Self { sem_id, sys } }

    /// Returns the root [`Ty<SemId>`] node of this type tree.
    pub fn get(&self) -> &Ty<SemId> { self.sys.get(self.sem_id).expect("inconsistent type tree") }

    /// Returns a depth-first [`TypeTreeIter`] yielding [`TypeInfo`] nodes for the root type and
    /// its descendants.
    pub fn iter(&'sys self) -> TypeTreeIter<'sys> {
        TypeTreeIter {
            sem_id: self.sem_id,
            ty: Some(self.get()),
            item: None,
            depth: 0,
            path: vec![],
            sys: self.sys,
            nested: vec![],
        }
    }

    /// Materializes this type tree into a serializable [`MemoryLayout`].
    #[inline]
    pub fn to_layout(&self) -> MemoryLayout { MemoryLayout::from(self) }
}

/*
impl<'sys> IntoIterator for TypeTree<'sys> {
    type Item = (usize, &'sys Ty<SemId>, Option<&'sys TypeFqn>);
    type IntoIter = TypeTreeIter<'sys>;

    fn into_iter(self) -> Self::IntoIter { self.iter() }
}
 */

impl<'tree, 'sys> IntoIterator for &'tree TypeTree<'sys>
where 'tree: 'sys
{
    type Item = TypeInfo;
    type IntoIter = TypeTreeIter<'sys>;

    fn into_iter(self) -> Self::IntoIter { self.iter() }
}

#[cfg(feature = "vesper")]
impl core::fmt::Display for TypeTree<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(&self.to_layout(), f)
    }
}

/// Recognized wrapper or string-encoding pattern folded onto a [`TypeInfo`] node during
/// [`TypeTreeIter`] traversal.
#[derive(Clone, Eq, PartialEq, Debug)]
#[derive(StrictType, StrictDumb, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, tags = custom, crate)]
pub enum NestedCase {
    /// Single-field tuple (newtype) wrapper with optional [`TypeFqn`] alias name.
    #[strict_type(tag = 0x0)]
    NewType(Option<TypeFqn>),

    /// `Option<T>` (`none | some T`) wrapper.
    #[strict_type(tag = 0x1, dumb)]
    Option,

    /// Variable-length byte list (`[Byte]` or `[U8]`).
    #[strict_type(tag = 0x10)]
    ByteStr,

    /// Homogeneous restricted-ASCII string (`[CharsetEnum]`).
    #[strict_type(tag = 0x11)]
    AsciiStr(Option<TypeFqn>),

    /// UTF-8 Unicode string (`[Unicode]`).
    #[strict_type(tag = 0x12)]
    UniStr,

    /// Heterogeneous restricted-ASCII string (`(FirstCharset, [RestCharset])`) with combined
    /// [`Sizing`].
    #[strict_type(tag = 0x13)]
    RStr(Option<TypeFqn>, Option<TypeFqn>, Sizing),
}

/*
pub struct NestedInfo<'sys> {
    pub inner: Option<&'sys TypeFqn>,
    pub case: NestedCase,
}
 */

/// Flattened node emitted by [`TypeTreeIter`] describing a type at a given structural depth.
#[derive(Clone, Eq, PartialEq, Debug)]
#[derive(StrictType, StrictDumb, StrictEncode, StrictDecode)]
#[strict_type(lib = STRICT_TYPES_LIB, crate)]
pub struct TypeInfo {
    /// Zero-based structural nesting depth from the root of the [`TypeTree`].
    pub depth: u32,
    /// Underlying [`Ty<SemId>`] AST definition at this node.
    pub ty: Ty<SemId>,
    /// Fully qualified symbolic name of the type, if named in [`SymbolicSys`].
    pub fqn: Option<TypeFqn>,
    /// Structural role ([`ItemCase`]) of this node within its parent type, or `None` at the root.
    pub item: Option<ItemCase>,
    /// Sequence of folded wrapper/string [`NestedCase`] annotations accumulated onto this node.
    pub nested: TinyVec<NestedCase>,
}

/*
impl<'sys> TypeInfo<'sys> {
    pub fn with(depth: usize, ty: &'sys Ty<SemId>, fqn: Option<&'sys TypeFqn>) -> Self {
        Self {
            depth,
            ty,
            fqn,
            wrapped: false,
            optional: false,
        }
    }
}
 */

/// Depth-first cycle-safe iterator over [`TypeInfo`] nodes of a [`TypeTree`].
pub struct TypeTreeIter<'sys> {
    sem_id: SemId,
    ty: Option<&'sys Ty<SemId>>,
    item: Option<ItemCase>,
    depth: u32,
    path: Vec<(u32, SemId, ast::Iter<'sys, SemId>)>,
    sys: &'sys SymbolicSys,
    nested: Vec<NestedCase>,
}

impl Iterator for TypeTreeIter<'_> {
    type Item = TypeInfo;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(ty) = self.ty {
            let fqn = self.sys.symbols.lookup(self.sem_id);
            self.ty = None;
            let is_cycle = self
                .path
                .iter()
                .any(|(_, ancestor, _)| *ancestor == self.sem_id);

            let mut nested = vec![];
            let mut dive = !is_cycle;
            let mut push = !is_cycle;
            let mut ret = true;
            let mut iter = ty.iter();

            if is_cycle {
                // Stop recursive expansion at repeated ancestor SemId to prevent infinite loops on
                // untrusted cyclic TypeSystem graphs while still emitting the leaf TypeInfo node.
            } else if ty.is_newtype() {
                nested.push(NestedCase::NewType(fqn.cloned()));
                dive = false;
                ret = false;
            } else if ty.is_option() {
                nested.push(NestedCase::Option);
                let _ = iter.next(); // skipping none
                ret = false;
            } else if let Ty::Tuple(fields) = ty {
                if fields.len() == 2 {
                    let first = self.sys.get(fields[0]);
                    let rest = self.sys.get(fields[1]);
                    if let Some((first, Ty::List(rest, sizing))) = first.zip(rest) {
                        let other = self.sys.get(*rest);
                        if first.is_char_enum() && other.map(Ty::is_char_enum).unwrap_or_default() {
                            let first = self.sys.symbols.lookup(fields[0]);
                            let rest = self.sys.symbols.lookup(*rest);
                            let mut sizing = *sizing;
                            sizing.min += 1;
                            sizing.max += 1;
                            let _ = iter.next(); // skipping first char
                            let _ = iter.next(); // skipping nested list
                            nested.push(NestedCase::RStr(first.cloned(), rest.cloned(), sizing))
                        }
                    }
                }
            } else if let Ty::List(inner_id, _) = ty {
                let inner_ty = self.sys.get(*inner_id).expect("incomplete type system");
                if inner_ty.is_char_enum() {
                    let fqn = self.sys.symbols.lookup(*inner_id);
                    nested.push(NestedCase::AsciiStr(fqn.cloned()));
                } else if inner_ty.is_byte() {
                    nested.push(NestedCase::ByteStr);
                } else if inner_ty.is_unicode_char() {
                    nested.push(NestedCase::UniStr);
                }
                if !nested.is_empty() {
                    push = false;
                    dive = false;
                }
            } else if ty.is_byte_array() {
                push = false;
            }

            let depth = self.depth;
            if dive {
                self.depth += 1;
            }
            if push {
                self.path.push((self.depth, self.sem_id, iter));
            }
            self.nested.extend(nested);
            if ret {
                let mut item = None;
                swap(&mut item, &mut self.item);
                let info = TypeInfo {
                    depth,
                    ty: ty.clone(),
                    fqn: fqn.cloned(),
                    item,
                    nested: Confined::from_checked(take(&mut self.nested)),
                };
                return Some(info);
            }
        }
        loop {
            let (depth, _, iter) = self.path.last_mut()?;
            self.depth = *depth;
            match iter.next() {
                None => {
                    self.path.pop();
                    self.nested = vec![];
                    continue;
                }
                Some((id, item)) => {
                    self.sem_id = *id;
                    if !matches!(self.nested.last(), Some(NestedCase::NewType(_))) {
                        self.item = item;
                    }
                    self.ty = self.sys.get(*id);
                    return self.next();
                }
            }
        }
    }
}

#[cfg(test)]
mod test {
    use alloc::string::String;

    use super::*;
    use crate::SystemBuilder;
    use crate::stl::{std_stl, strict_types_stl};

    #[test]
    fn sparse_union_tags_tuple_fields_and_cycle_guard() {
        let mut sys = SystemBuilder::new()
            .import(strict_types_stl())
            .unwrap()
            .import(std_stl())
            .unwrap()
            .finalize()
            .unwrap();
        #[cfg(feature = "vesper")]
        {
            // Verify sparse union tags and unnamed tuple fields in Vesper layout
            let item_case_tree = sys.type_tree("StrictTypes.ItemCase").unwrap();
            let vesper = item_case_tree.to_layout().to_vesper().display().to_string();
            assert!(vesper.contains("field arrayItem: Unit, tag 16"), "{vesper}");
            assert!(vesper.contains("tuple namedField: tag 1"), "{vesper}");
            assert!(vesper.contains("field _0: U8"), "{vesper}");
            assert!(vesper.contains("ascii _1: alias FieldName"), "{vesper}");
        }

        // Inject a direct cycle into an untrusted SymbolicSys and verify TypeTreeIter terminates
        let cyc_id = SemId::from_byte_array([0xEE; 32]);
        let cyc_ty = Ty::struc(fields!("selfRef" => cyc_id));
        sys.types.insert_unchecked(cyc_id, cyc_ty).unwrap();
        let tree = TypeTree::new(cyc_id, &sys);
        let items: Vec<_> = tree.iter().collect();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].depth, 0);
        assert_eq!(items[1].depth, 1);
        assert_eq!(
            items[1].item,
            Some(ItemCase::NamedField(0, fname!("selfRef")))
        );

        // Also check Ty::case_at directly on sparse union tags and multi-field tuples
        let sparse_union = Ty::<SemId>::union(variants!(
            "zero" => 0 => SemId::unit(),
            "answer" => 42 => SemId::unit()
        ));
        assert_eq!(
            sparse_union.case_at(1),
            Some(ItemCase::UnionVariant(42, vname!("answer")))
        );
        let pair = Ty::<SemId>::tuple(fields!(SemId::unit(), SemId::unit()));
        assert_eq!(pair.case_at(0), Some(ItemCase::UnnamedField(0)));
        assert_eq!(pair.case_at(1), Some(ItemCase::UnnamedField(1)));
        assert_eq!(pair.case_at(2), None);

        // Exercise NestedCase::AsciiStr, ByteStr, UniStr, RStr directly on TypeTreeIter
        #[derive(StrictDumb, StrictType)]
        #[strict_type(
            lib = "TestIterStrings",
            dumb = Self {
                ascii: crate::stl::TinyAscii::new(),
                rstr: crate::stl::ConfinedAscii::try_from_str("Ab").unwrap(),
                bytes: Confined::default(),
                uni: Confined::default(),
            },
            crate
        )]
        struct StringKinds {
            ascii: crate::stl::TinyAscii<crate::stl::HexLower>,
            rstr: crate::stl::ConfinedAscii<1, 8, crate::stl::AlphaUpper, crate::stl::AlphaNum>,
            bytes: Confined<Vec<u8>, 0, 8>,
            uni: Confined<String, 0, 8>,
        }

        let str_lib = crate::LibBuilder::with("TestIterStrings", [std_stl().to_dependency_types()])
            .transpile::<StringKinds>()
            .compile()
            .unwrap();
        let str_sys = SystemBuilder::new()
            .import(str_lib)
            .unwrap()
            .import(std_stl())
            .unwrap()
            .finalize()
            .unwrap();
        let str_items: Vec<_> = str_sys
            .type_tree("TestIterStrings.StringKinds")
            .unwrap()
            .iter()
            .collect();
        assert!(str_items.iter().any(|i| {
            i.nested
                .iter()
                .any(|c| matches!(c, NestedCase::AsciiStr(_)))
        }));
        assert!(
            str_items
                .iter()
                .any(|i| i.nested.iter().any(|c| matches!(c, NestedCase::RStr(..))))
        );
        assert!(
            str_items
                .iter()
                .any(|i| i.nested.contains(&NestedCase::ByteStr))
        );
        assert!(
            str_items
                .iter()
                .any(|i| i.nested.contains(&NestedCase::UniStr))
        );
    }
}
