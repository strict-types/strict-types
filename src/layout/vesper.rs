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

//! Vesper structural tree expressions ([`TExpr`], [`TypeVesper`], [`Pred`], [`Attr`]) for
//! human-auditable strict type layout inspection.

use alloc::boxed::Box;
use alloc::string::String;
use core::fmt::{self, Debug, Display, Formatter};
use core::hash::Hash;
use core::ops::Range;

use amplify::confined::{SmallVec, TinyVec};
use amplify::num::{u24, u40, u48, u56};

use crate::{Cls, Ident, Sizing};

/// Predicate classification of a Vesper [`TExpr`] node, defining its associated [`Attribute`] type.
pub trait Predicate: Clone + Eq {
    /// Attribute type attached to nodes with this predicate.
    type Attr: Attribute;
}

/// Value expression renderable inside a Vesper [`AttrVal::Expr`].
pub trait Expression: Clone + Eq + Display {}

/// Attribute attached to a Vesper [`TExpr`] node.
pub trait Attribute: Clone + Eq {
    /// Structured expression type used for non-identifier attribute values.
    type Expression: Expression;

    /// Returns `true` if this attribute has a key prefix (`name value`).
    fn is_named(&self) -> bool { self.name().is_some() }
    /// Returns the optional attribute key identifier.
    fn name(&self) -> Option<Ident>;
    /// Returns the rendered value of this attribute.
    fn value(&self) -> AttrVal<Self::Expression>;
}

/// Value of a Vesper [`Attribute`]: either a bare [`Ident`] or a typed [`Expression`].
#[derive(Clone, Eq, PartialEq, Hash, Debug, Display)]
#[display(inner)]
pub enum AttrVal<E: Expression> {
    /// Symbolic identifier value.
    Ident(Ident),
    /// Structured expression value.
    Expr(E),
}

/// Hierarchical Vesper tree expression (`predicate subject: attrs...`) with nested child nodes.
#[derive(Clone, Eq, PartialEq, Debug)]
pub struct TExpr<P: Predicate> {
    /// Subject identifier (type, field, or variant name).
    pub subject: Ident,
    /// Structural predicate classifying the node.
    pub predicate: P,
    /// Ordered attributes qualifying `subject`.
    pub attributes: SmallVec<P::Attr>,
    /// Nested child [`TExpr`] nodes (fields, variants, or collection items).
    pub content: TinyVec<Box<TExpr<P>>>,
    /// Optional trailing `-- comment` annotation.
    pub comment: Option<String>,
}

impl<P: Predicate> TExpr<P> {
    /// Returns a [`Display`] wrapper rendering this [`TExpr`] tree with 2-space indentation.
    pub fn display(&self) -> TExprDisplay<'_, P>
    where P: Display {
        TExprDisplay {
            expr: self,
            indent: 0,
            tab: s!("  "),
        }
    }
}

/// Indented [`Display`] formatter for a Vesper [`TExpr`] tree.
pub struct TExprDisplay<'expr, P: Predicate>
where P: Display
{
    expr: &'expr TExpr<P>,
    indent: usize,
    tab: String,
}

impl<'expr, P: Predicate> TExprDisplay<'expr, P>
where P: Display
{
    /// Constructs a child [`TExprDisplay`] indented one level deeper than `parent`.
    pub fn indented(parent: &Self, expr: &'expr TExpr<P>) -> TExprDisplay<'expr, P> {
        TExprDisplay {
            expr,
            indent: parent.indent + 1,
            tab: parent.tab.clone(),
        }
    }
}

impl<P: Predicate> Display for TExprDisplay<'_, P>
where P: Display
{
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        const MAX_LINE_VARS: usize = 8;

        let expr = self.expr;
        let attrs = &expr.attributes;

        let indent = self.tab.repeat(self.indent);
        write!(f, "{indent}{} {}", expr.predicate, expr.subject)?;

        if !attrs.is_empty() {
            f.write_str(": ")?;
        }

        let mut iter = expr.attributes.iter().enumerate().peekable();
        while let Some((pos, attr)) = iter.next() {
            if let Some(name) = attr.name() {
                write!(f, "{name} ")?;
            }
            write!(f, "{}", attr.value())?;

            if iter.peek().is_some() {
                f.write_str(",")?;
            }
            if pos > 0 && pos % MAX_LINE_VARS == 0 {
                write!(f, "\n{indent}{}", self.tab)?;
            } else {
                f.write_str(" ")?;
            }
        }

        if let Some(comment) = &expr.comment {
            write!(f, " -- {comment}")?;
        }
        writeln!(f)?;

        for expr in &expr.content {
            let display = TExprDisplay::indented(self, expr.as_ref());
            Display::fmt(&display, f)?;
        }
        Ok(())
    }
}

/// Vesper [`TExpr`] specialized to strict type [`Pred`]icates and [`Attr`]ibutes.
pub type TypeVesper = TExpr<Pred>;

/// Vesper predicate keyword classifying a strict type layout node.
#[derive(Clone, Eq, PartialEq, Hash, Debug, Display)]
#[display(lowercase)]
pub enum Pred {
    /// Scalar primitive field or type alias.
    Field,
    /// Unnamed positional product (`tuple`).
    Tuple,
    /// Named-field product (`struct`).
    Struct,
    /// Unit-only tag enumeration (`enum`).
    Enum,
    /// Tagged union (`union`).
    Union,
    /// Single ASCII character enum (`char`).
    Char,
    /// UTF-8 Unicode string (`str`).
    Str,
    /// Restricted-charset ASCII string (`ascii`).
    Ascii,
    /// Fixed-size byte array or variable-length byte string (`bytes`).
    Bytes,
    /// Fixed-size homogeneous array (`array`).
    Array,
    /// Confined variable-length list (`list`).
    List,
    /// Confined ordered set (`set`).
    Set,
    /// Confined ordered key-value map (`map`).
    Map,
}

impl Predicate for Pred {
    type Attr = Attr;
}

impl From<Cls> for Pred {
    fn from(cls: Cls) -> Self {
        match cls {
            Cls::Primitive => Pred::Field,
            Cls::Unicode => Pred::Str,
            Cls::AsciiStr => Pred::Ascii,
            Cls::Enum => Pred::Enum,
            Cls::Union => Pred::Union,
            Cls::Struct => Pred::Struct,
            Cls::Tuple => Pred::Tuple,
            Cls::Array => Pred::Array,
            Cls::List => Pred::List,
            Cls::Set => Pred::Set,
            Cls::Map => Pred::Map,
        }
    }
}

/// Numeric or range value expression used inside a Vesper [`Attr`].
#[derive(Clone, Eq, PartialEq, Hash, Debug, Display)]
#[display(inner)]
pub enum AttrExpr {
    /// Union or enum `u8` tag literal.
    Tag(u8),
    /// Enum variant tag literal.
    EnumVariant(u8),
    /// Fixed array length (`u16`).
    Len(u16),
    /// Confined collection or string length range (`min..max`).
    LenRange(LenRange),
}

impl Expression for AttrExpr {}

/// Attribute attached to a [`TypeVesper`] node.
#[derive(Clone, Eq, PartialEq, Hash, Debug)]
pub enum Attr {
    /// Underlying primitive or named type identifier.
    TypeName(Ident),
    /// Newtype wrapper marker (`wrapped` if anonymous, or `alias <Name>` if named).
    Wrapped(Option<Ident>),
    /// Marks a field/item as wrapped in `Option` (`option`).
    Option,
    /// Union variant discriminant (`tag <n>`).
    Tag(u8),
    /// Homogeneous ASCII character-set enum (`charset <Name>`).
    AsciiEnum(Ident),
    /// First-character ASCII charset enum (`first <Name>`).
    AsciiFirst(Ident),
    /// Remaining-characters ASCII charset enum (`rest <Name>`).
    AsciiRest(Ident),
    /// Declared enum variant (`<variantName> <tag>`).
    EnumVariant(u8, Ident),
    /// Fixed array element count (`len <n>`).
    Len(u16),
    /// Confined collection/string element count range (`len <min>..<max>`).
    LenRange(LenRange),
}

impl Attribute for Attr {
    type Expression = AttrExpr;

    fn name(&self) -> Option<Ident> {
        match self {
            Attr::TypeName(_) => None,
            Attr::Wrapped(name) if name.is_some() => Some(ident!("alias")),
            Attr::Wrapped(_) => None,
            Attr::Option => None,
            Attr::Tag(_) => Some(ident!("tag")),
            Attr::Len(_) => Some(ident!("len")),
            Attr::LenRange(_) => Some(ident!("len")),
            Attr::AsciiEnum(_) => Some(ident!("charset")),
            Attr::AsciiFirst(_) => Some(ident!("first")),
            Attr::AsciiRest(_) => Some(ident!("rest")),
            Attr::EnumVariant(_, name) => Some(name.clone()),
        }
    }

    fn value(&self) -> AttrVal<Self::Expression> {
        match self {
            Attr::TypeName(tn) => AttrVal::Ident(tn.clone()),
            Attr::Wrapped(name) => AttrVal::Ident(name.clone().unwrap_or(ident!("wrapped"))),
            Attr::Option => AttrVal::Ident(ident!("option")),
            Attr::Tag(tag) => AttrVal::Expr(AttrExpr::Tag(*tag)),
            Attr::Len(len) => AttrVal::Expr(AttrExpr::Len(*len)),
            Attr::LenRange(range) => AttrVal::Expr(AttrExpr::LenRange(range.clone())),
            Attr::AsciiEnum(name) => AttrVal::Ident(name.clone()),
            Attr::AsciiFirst(name) => AttrVal::Ident(name.clone()),
            Attr::AsciiRest(name) => AttrVal::Ident(name.clone()),
            Attr::EnumVariant(pos, _) => AttrVal::Expr(AttrExpr::Tag(*pos)),
        }
    }
}

/// Vesper-formatted length bounds (`min..max`) derived from a [`Sizing`].
#[derive(Clone, Eq, PartialEq, Hash, Debug)]
pub struct LenRange(Range<u64>);

impl From<Sizing> for LenRange {
    #[inline]
    fn from(sizing: Sizing) -> Self { Self(sizing.min..sizing.max) }
}

impl Display for LenRange {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.0.start {
            min if min < 16 => write!(f, "{min}")?,
            min => write!(f, "{min:X}.h")?,
        }
        f.write_str("..")?;
        match self.0.end {
            max if max == u16::MAX as u64 => f.write_str("<2^16"),
            max if max == u24::MAX.to_u32() as u64 => f.write_str("<2^24"),
            max if max == u32::MAX as u64 => f.write_str("<2^32"),
            max if max == u40::MAX.to_u64() => f.write_str("<2^40"),
            max if max == u48::MAX.to_u64() => f.write_str("<2^48"),
            max if max == u56::MAX.to_u64() => f.write_str("<2^56"),
            u64::MAX => f.write_str("<2^64"),
            max if max < 16 => write!(f, "{max}"),
            max => write!(f, "={max:X}.h"),
        }
    }
}

#[cfg(test)]
mod tests {
    use amplify::confined::Confined;

    use super::*;
    use crate::{LibBuilder, StrictEnum, StrictSum, StrictType, SystemBuilder, TypedWrite};

    #[test]
    fn texpr_display_and_len_range() {
        let child = TExpr {
            subject: ident!("id"),
            predicate: Pred::Bytes,
            attributes: small_vec![Attr::Len(32), Attr::Wrapped(Some(ident!("SemId")))],
            content: Default::default(),
            comment: Some(s!("identifier")),
        };
        let root = TExpr {
            subject: ident!("Sample"),
            predicate: Pred::Struct,
            attributes: Default::default(),
            content: tiny_vec![Box::new(child)],
            comment: None,
        };
        assert_eq!(
            root.display().to_string(),
            "struct Sample\n  bytes id: len 32, alias SemId  -- identifier\n"
        );

        assert_eq!(LenRange::from(Sizing::U8).to_string(), "0..=FF.h");
        assert_eq!(LenRange::from(Sizing::U16).to_string(), "0..<2^16");
        assert_eq!(
            LenRange::from(Sizing::new(16, u32::MAX as u64)).to_string(),
            "10.h..<2^32"
        );
        assert_eq!(LenRange::from(Sizing::new(1, 8)).to_string(), "1..8");
        assert_eq!(
            LenRange::from(Sizing::new(0, u64::MAX)).to_string(),
            "0..<2^64"
        );
        assert_eq!(
            LenRange::from(Sizing::new(0, u24::MAX.to_u32() as u64)).to_string(),
            "0..<2^24"
        );
        assert_eq!(
            LenRange::from(Sizing::new(0, u40::MAX.to_u64())).to_string(),
            "0..<2^40"
        );
        assert_eq!(
            LenRange::from(Sizing::new(0, u48::MAX.to_u64())).to_string(),
            "0..<2^48"
        );
        assert_eq!(
            LenRange::from(Sizing::new(0, u56::MAX.to_u64())).to_string(),
            "0..<2^56"
        );

        // Pred::from(Cls::ALL) and Attribute::is_named / Wrapped(None) / AsciiEnum
        for cls in Cls::ALL {
            let _ = Pred::from(cls);
        }
        assert!(Attr::Tag(1).is_named());
        assert!(!Attr::Option.is_named());
        assert_eq!(Attr::Wrapped(None).name(), None);
        assert_eq!(
            Attr::Wrapped(None).value(),
            AttrVal::Ident(ident!("wrapped"))
        );
        assert_eq!(
            Attr::AsciiEnum(ident!("Hex")).name(),
            Some(ident!("charset"))
        );
        assert_eq!(
            Attr::AsciiEnum(ident!("Hex")).value(),
            AttrVal::Ident(ident!("Hex"))
        );
    }

    #[test]
    fn vesper_handles_full_256_variant_enum() {
        #[derive(Copy, Clone, Eq, PartialEq, Debug, Default)]
        struct FullByte(u8);
        impl From<FullByte> for u8 {
            fn from(v: FullByte) -> u8 { v.0 }
        }
        impl TryFrom<u8> for FullByte {
            type Error = crate::VariantError<u8>;
            fn try_from(v: u8) -> Result<Self, Self::Error> { Ok(FullByte(v)) }
        }
        assert_eq!(u8::from(FullByte::try_from(7u8).unwrap()), 7);
        impl StrictType for FullByte {
            const STRICT_LIB_NAME: &'static str = "TestLib";
            fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, crate::IoError> {
                writer.write_enum(*self)
            }
        }
        const VARIANTS: [(u8, &str); 255] = {
            let mut arr = [(0u8, ""); 255];
            // Static table of 255 distinct variant names via macro-free lookup
            let names: [&str; 16] = [
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "a", "b", "c", "d", "e", "f",
            ];
            let _ = names;
            let mut i = 0;
            while i < 255 {
                arr[i] = (i as u8, FULL_NAMES[i]);
                i += 1;
            }
            arr
        };
        const FULL_NAMES: [&str; 255] = [
            "_0", "_1", "_2", "_3", "_4", "_5", "_6", "_7", "_8", "_9", "_10", "_11", "_12", "_13",
            "_14", "_15", "_16", "_17", "_18", "_19", "_20", "_21", "_22", "_23", "_24", "_25",
            "_26", "_27", "_28", "_29", "_30", "_31", "_32", "_33", "_34", "_35", "_36", "_37",
            "_38", "_39", "_40", "_41", "_42", "_43", "_44", "_45", "_46", "_47", "_48", "_49",
            "_50", "_51", "_52", "_53", "_54", "_55", "_56", "_57", "_58", "_59", "_60", "_61",
            "_62", "_63", "_64", "_65", "_66", "_67", "_68", "_69", "_70", "_71", "_72", "_73",
            "_74", "_75", "_76", "_77", "_78", "_79", "_80", "_81", "_82", "_83", "_84", "_85",
            "_86", "_87", "_88", "_89", "_90", "_91", "_92", "_93", "_94", "_95", "_96", "_97",
            "_98", "_99", "_100", "_101", "_102", "_103", "_104", "_105", "_106", "_107", "_108",
            "_109", "_110", "_111", "_112", "_113", "_114", "_115", "_116", "_117", "_118", "_119",
            "_120", "_121", "_122", "_123", "_124", "_125", "_126", "_127", "_128", "_129", "_130",
            "_131", "_132", "_133", "_134", "_135", "_136", "_137", "_138", "_139", "_140", "_141",
            "_142", "_143", "_144", "_145", "_146", "_147", "_148", "_149", "_150", "_151", "_152",
            "_153", "_154", "_155", "_156", "_157", "_158", "_159", "_160", "_161", "_162", "_163",
            "_164", "_165", "_166", "_167", "_168", "_169", "_170", "_171", "_172", "_173", "_174",
            "_175", "_176", "_177", "_178", "_179", "_180", "_181", "_182", "_183", "_184", "_185",
            "_186", "_187", "_188", "_189", "_190", "_191", "_192", "_193", "_194", "_195", "_196",
            "_197", "_198", "_199", "_200", "_201", "_202", "_203", "_204", "_205", "_206", "_207",
            "_208", "_209", "_210", "_211", "_212", "_213", "_214", "_215", "_216", "_217", "_218",
            "_219", "_220", "_221", "_222", "_223", "_224", "_225", "_226", "_227", "_228", "_229",
            "_230", "_231", "_232", "_233", "_234", "_235", "_236", "_237", "_238", "_239", "_240",
            "_241", "_242", "_243", "_244", "_245", "_246", "_247", "_248", "_249", "_250", "_251",
            "_252", "_253", "_254",
        ];
        impl StrictSum for FullByte {
            const ALL_VARIANTS: &'static [(u8, &'static str)] = &VARIANTS;
            fn variant_name(&self) -> &'static str { FULL_NAMES[self.0 as usize] }
        }
        impl StrictEnum for FullByte {}

        #[derive(Default, StrictType)]
        #[strict_type(lib = "TestLib", crate)]
        struct WrappedFull(FullByte);

        #[derive(Default, StrictType)]
        #[strict_type(lib = "TestLib", crate)]
        struct Container {
            inner: Option<WrappedFull>,
        }

        let lib = LibBuilder::with("TestLib", None)
            .transpile::<Container>()
            .compile()
            .unwrap();
        let sys = SystemBuilder::new()
            .import(lib)
            .unwrap()
            .finalize()
            .unwrap();
        let vesper = sys
            .type_tree("TestLib.Container")
            .unwrap()
            .to_layout()
            .to_vesper();
        // `inner` accumulates 5 wrapper/option/tag attributes + 255 `EnumVariant` attributes = 260
        // > 255
        let child = &vesper.content[0];
        assert_eq!(child.attributes.len(), 260);
        let rendered = Confined::<String, 1, 8192>::try_from(vesper.display().to_string()).unwrap();
        assert!(rendered.contains("_254 254"));
    }
}
