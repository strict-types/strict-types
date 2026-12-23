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

//! Declarative helper macros for implementing strict traits and constructing validated strict
//! identifiers, fields, and variants.

/// Constructs a placeholder value for a type via
/// [`StrictDumb::strict_dumb`](crate::StrictDumb::strict_dumb).
///
/// # Examples
///
/// ```
/// use strict_types::strict_dumb;
///
/// let x: u32 = strict_dumb!();
/// assert_eq!(x, 0);
/// ```
#[macro_export]
macro_rules! strict_dumb {
    () => {
        $crate::StrictDumb::strict_dumb()
    };
}

/// Implements [`StrictDumb`](crate::StrictDumb), [`StrictType`](crate::StrictType),
/// [`StrictProduct`](crate::StrictProduct), [`StrictTuple`](crate::StrictTuple) (`FIELD_COUNT =
/// 1`), [`StrictEncode`](crate::StrictEncode), and [`StrictDecode`](crate::StrictDecode) for a
/// single-field tuple (newtype) wrapper `$ty`.
///
/// Optionally accepts a third argument `$dumb` providing a custom placeholder expression converted
/// via `Self::from($dumb)`.
#[macro_export]
macro_rules! impl_strict_newtype {
    ($ty:ident, $lib:expr) => {
        impl_strict_newtype!($ty, $lib, Self($crate::StrictDumb::strict_dumb()));
    };
    ($ty:ident, $lib:expr, $dumb:expr) => {
        impl $crate::StrictDumb for $ty {
            fn strict_dumb() -> Self { Self::from($dumb) }
        }
        impl $crate::StrictType for $ty {
            const STRICT_LIB_NAME: &'static str = $lib;
            fn strict_build<W: $crate::TypedWrite>(
                &self,
                writer: W,
            ) -> ::core::result::Result<W, $crate::IoError> {
                writer.write_newtype::<Self>(&self.0)
            }
        }
        impl $crate::StrictProduct for $ty {}
        impl $crate::StrictTuple for $ty {
            const FIELD_COUNT: u8 = 1;
        }
        impl $crate::StrictEncode for $ty {
            fn strict_encode<W: $crate::WriteRaw>(
                &self,
                writer: W,
            ) -> ::core::result::Result<W, $crate::IoError> {
                $crate::StrictEncode::strict_encode(&self.0, writer)
            }
        }
        impl $crate::StrictDecode for $ty {
            fn strict_decode(
                reader: &mut impl $crate::ReadRaw,
            ) -> ::core::result::Result<Self, $crate::DecodeError> {
                ::core::result::Result::Ok(Self($crate::StrictDecode::strict_decode(reader)?))
            }
        }
    };
}

/// Implements [`StrictDumb`](crate::StrictDumb), [`StrictType`](crate::StrictType),
/// [`StrictProduct`](crate::StrictProduct), [`StrictStruct`](crate::StrictStruct),
/// [`StrictEncode`](crate::StrictEncode), and [`StrictDecode`](crate::StrictDecode) for a named
/// struct `$ty` in library `$lib`.
///
/// Field names are preserved verbatim (as `stringify!($field)`), and each field may optionally
/// specify a custom `=> $dumb` placeholder expression.
#[macro_export]
macro_rules! impl_strict_struct {
    ($ty:ty, $lib:expr; $($field:ident),+ $(,)?) => {
        impl_strict_struct!($ty, $lib; $($field => $crate::strict_dumb!()),+);
    };
    ($ty:ty, $lib:expr; $($field:ident => $dumb:expr),+ $(,)?) => {
        impl $crate::StrictDumb for $ty {
            fn strict_dumb() -> Self {
                Self {
                    $($field: $dumb),+
                }
            }
        }
        impl $crate::StrictType for $ty {
            const STRICT_LIB_NAME: &'static str = $lib;
            fn strict_build<W: $crate::TypedWrite>(
                &self,
                writer: W,
            ) -> ::core::result::Result<W, $crate::IoError> {
                use $crate::WriteStruct;
                writer.write_struct::<Self>(|w| {
                    ::core::result::Result::Ok(w
                        $(.write_field(const { $crate::FieldName::from_static(stringify!($field)) }, &self.$field)?)+
                        .complete())
                })
            }
        }
        impl $crate::StrictProduct for $ty {}
        impl $crate::StrictStruct for $ty {
            const ALL_FIELDS: &'static [&'static str] = &[$(stringify!($field)),+];
        }
        impl $crate::StrictEncode for $ty {
            fn strict_encode<W: $crate::WriteRaw>(
                &self,
                writer: W,
            ) -> ::core::result::Result<W, $crate::IoError> {
                $( let writer = $crate::StrictEncode::strict_encode(&self.$field, writer)?; )+
                ::core::result::Result::Ok(writer)
            }
        }
        impl $crate::StrictDecode for $ty {
            fn strict_decode(
                reader: &mut impl $crate::ReadRaw,
            ) -> ::core::result::Result<Self, $crate::DecodeError> {
                $( let $field = $crate::StrictDecode::strict_decode(reader)?; )+
                ::core::result::Result::Ok(Self { $($field),+ })
            }
        }
    };
}

/// Constructs a validated [`Ident`](crate::Ident) from a string literal (at compile time), an
/// expression, or `format!`-style arguments.
///
/// Panics if the resulting string is not a valid [`Ident`](crate::Ident).
///
/// # Examples
///
/// ```
/// use strict_types::{Ident, ident};
///
/// const ID: Ident = ident!("alpha_1");
/// assert_eq!(ID.as_str(), "alpha_1");
/// ```
#[macro_export]
macro_rules! ident {
    ($name:literal) => {
        const { $crate::Ident::from_static($name) }
    };
    ($name:expr) => {
        $crate::Ident::try_from($name)
            .expect("hardcoded parameter is not a valid identifier name")
    };
    ($fmt:literal, $($arg:expr),+) => {{
        $crate::Ident::try_from($crate::__format!($fmt, $($arg),+))
            .unwrap_or_else(|_| panic!("invalid identifier name from formatter"))
    }};
}

/// Constructs a validated [`TypeName`](crate::TypeName) from a string literal (at compile time),
/// an expression, or `format!`-style arguments.
///
/// Panics if the resulting string is not a valid [`TypeName`](crate::TypeName) (must start with an
/// uppercase ASCII letter or `_`).
///
/// # Examples
///
/// ```
/// use strict_types::{TypeName, tn};
///
/// const NAME: TypeName = tn!("AssetId");
/// assert_eq!(NAME.as_str(), "AssetId");
/// ```
#[macro_export]
macro_rules! tn {
    ($name:literal) => {
        const { $crate::TypeName::from_static($name) }
    };
    ($name:expr) => {
        $crate::TypeName::try_from($name).expect("hardcoded parameter is not a valid type name")
    };
    ($fmt:literal, $($arg:expr),+) => {{
        $crate::TypeName::try_from($crate::__format!($fmt, $($arg),+))
            .unwrap_or_else(|_| panic!("invalid type name from formatter"))
    }};
}

/// Constructs a validated [`VariantName`](crate::VariantName) from a string literal (at compile
/// time), an expression, or `format!`-style arguments.
///
/// Panics if the resulting string is not a valid [`VariantName`](crate::VariantName) (must start
/// with a lowercase ASCII letter or `_`).
///
/// # Examples
///
/// ```
/// use strict_types::{VariantName, vname};
///
/// const VAR: VariantName = vname!("someValue");
/// assert_eq!(VAR.as_str(), "someValue");
/// ```
#[macro_export]
macro_rules! vname {
    ($name:literal) => {
        const { $crate::VariantName::from_static($name) }
    };
    ($name:expr) => {
        $crate::VariantName::try_from($name)
            .expect("hardcoded parameter is not a valid variant name")
    };
    ($fmt:literal, $($arg:expr),+) => {{
        $crate::VariantName::try_from($crate::__format!($fmt, $($arg),+))
            .unwrap_or_else(|_| panic!("invalid variant name from formatter"))
    }};
}

/// Constructs a validated [`FieldName`](crate::FieldName) from a string literal (at compile time),
/// an expression, or `format!`-style arguments.
///
/// Panics if the resulting string is not a valid [`FieldName`](crate::FieldName) (must start with
/// a lowercase ASCII letter or `_`).
///
/// # Examples
///
/// ```
/// use strict_types::{FieldName, fname};
///
/// const FIELD: FieldName = fname!("txOut");
/// assert_eq!(FIELD.as_str(), "txOut");
/// ```
#[macro_export]
macro_rules! fname {
    ($name:literal) => {
        const { $crate::FieldName::from_static($name) }
    };
    ($name:expr) => {
        $crate::FieldName::try_from($name).expect("hardcoded parameter is not a valid field name")
    };
    ($fmt:literal, $($arg:expr),+) => {{
        $crate::FieldName::try_from($crate::__format!($fmt, $($arg),+))
            .unwrap_or_else(|_| panic!("invalid field name from formatter"))
    }};
}

/// Constructs a validated [`LibName`](crate::LibName) from a string literal (at compile time), an
/// expression, or `format!`-style arguments.
///
/// Panics if the resulting string is not a valid [`LibName`](crate::LibName) (must start with an
/// uppercase ASCII letter or `_`).
///
/// # Examples
///
/// ```
/// use strict_types::{LibName, libname};
///
/// const LIB: LibName = libname!("StrictTypes");
/// assert_eq!(LIB.as_str(), "StrictTypes");
/// ```
#[macro_export]
macro_rules! libname {
    ($name:literal) => {
        const { $crate::LibName::from_static($name) }
    };
    ($name:expr) => {
        $crate::LibName::try_from($name).expect("hardcoded parameter is not a valid library name")
    };
    ($fmt:literal, $($arg:expr),+) => {{
        $crate::LibName::try_from($crate::__format!($fmt, $($arg),+))
            .unwrap_or_else(|_| panic!("invalid library name from formatter"))
    }};
}

/// Constructs [`UnnamedFields`](crate::ast::UnnamedFields) (from comma-separated type references)
/// or [`NamedFields`](crate::ast::NamedFields) (from `name => ty` pairs) for a strict AST.
///
/// Panics if more than 255 fields are provided or if a literal field name is invalid.
#[macro_export]
macro_rules! fields {
    { $($value:expr),+ $(,)? } => {
        {
            let vec = $crate::__vec![
                $($value),+
            ];
            ::amplify::confined::Confined::try_from(vec).expect("too many fields").into()
        }
    };
    { $($key:literal => $value:expr),+ $(,)? } => {
        {
            let vec = $crate::__vec![
                $( $crate::ast::Field { name: const { $crate::FieldName::from_static($key) }, ty: $value } ),+
            ];
            ::amplify::confined::Confined::try_from(vec).expect("too many fields").into()
        }
    };
    { $($key:expr => $value:expr),+ $(,)? } => {
        {
            let vec = $crate::__vec![
                $( $crate::ast::Field { name: $key, ty: $value } ),+
            ];
            ::amplify::confined::Confined::try_from(vec).expect("too many fields").into()
        }
    }
}

/// Constructs [`EnumVariants`](crate::ast::EnumVariants) (from variant names or an inclusive tag
/// range `$from..=$to`) or [`UnionVariants`](crate::ast::UnionVariants) (from `name => ty` or
/// `name => tag => ty` entries) for a strict AST.
///
/// Panics if variant names are invalid, tags/variants are duplicated, or more than 255 variants
/// are provided.
#[macro_export]
macro_rules! variants {
    { $($key:expr => $tag:literal => $value:expr),+ $(,)? } => {
        {
            let mut m = $crate::__BTreeMap::new();
            $(
                assert!(m.insert($crate::Variant::named($tag, $crate::VariantName::try_from($key).expect("invalid variant name")), $value.into()).is_none(), "repeated field");
            )+
            ::amplify::confined::Confined::try_from(m).expect("too many variants").into()
        }
    };
    { $($key:expr => $value:expr),+ $(,)? } => {
        {
            let mut tag = 0u8;
            let mut m = $crate::__BTreeMap::new();
            $(
                assert!(m.insert($crate::Variant::named(tag, $crate::VariantName::try_from($key).expect("invalid variant name")), $value.into()).is_none(), "repeated field");
                #[allow(unused_assignments)] {
                    tag += 1;
                }
            )+
            ::amplify::confined::Confined::try_from(m).expect("too many fields").into()
        }
    };
    { $from:literal..=$to:literal } => {
        {
            let mut m = $crate::__BTreeSet::new();
            for tag in $from..=$to {
                assert!(m.insert($crate::Variant::named(tag, $crate::__format!("_{}", tag).try_into().unwrap())), "repeated enum variant");
            }
            ::amplify::confined::Confined::try_from(m).expect("too many enum variants").into()
        }
    };
    { $($key:expr),+ $(,)? } => {
        {
            let mut tag = 0u8;
            let mut m = $crate::__BTreeSet::new();
            $(
                assert!(m.insert($crate::Variant::named(tag, $crate::VariantName::try_from($key).expect("invalid variant name"))), "repeated enum variant");
                #[allow(unused_assignments)] {
                    tag += 1;
                }
            )+
            ::amplify::confined::Confined::try_from(m).expect("too many enum variants").into()
        }
    };
}

#[cfg(test)]
mod test {
    use crate::ast::{EnumVariants, NamedFields, UnionVariants, UnnamedFields};
    use crate::{SemId, StrictDumb, StrictStruct, StrictTuple};

    #[derive(Copy, Clone, Eq, PartialEq, Debug, From)]
    struct MacroNewtype(u16);
    impl_strict_newtype!(MacroNewtype, "MacroTest");

    #[derive(Copy, Clone, Eq, PartialEq, Debug)]
    struct MacroCustomNewtype(u16);
    impl From<u16> for MacroCustomNewtype {
        fn from(v: u16) -> Self { Self(v) }
    }
    impl_strict_newtype!(MacroCustomNewtype, "MacroTest", 7u16);

    #[derive(Copy, Clone, Eq, PartialEq, Debug)]
    struct MacroStruct {
        alpha: u8,
        beta: u16,
    }
    impl_strict_struct!(MacroStruct, "MacroTest"; alpha, beta);

    #[test]
    fn formatter_and_ast_builder_macros() {
        assert_eq!(MacroNewtype::strict_dumb(), MacroNewtype(0));
        assert_eq!(MacroNewtype::FIELD_COUNT, 1);
        assert_eq!(MacroCustomNewtype::strict_dumb(), MacroCustomNewtype(7));
        assert_eq!(MacroStruct::strict_dumb(), MacroStruct {
            alpha: 0,
            beta: 0
        });
        assert_eq!(MacroStruct::ALL_FIELDS, &["alpha", "beta"]);
        strict_encoding_test::test_object_encoding_roundtrip::<_, 64>(&MacroNewtype(42)).unwrap();
        strict_encoding_test::test_object_encoding_roundtrip::<_, 64>(&MacroStruct {
            alpha: 3,
            beta: 9,
        })
        .unwrap();

        assert_eq!(ident!("id_{}", 1).as_str(), "id_1");
        assert_eq!(tn!("Type{}", 2).as_str(), "Type2");
        assert_eq!(vname!("var{}", 3).as_str(), "var3");
        assert_eq!(fname!("field{}", 4).as_str(), "field4");
        assert_eq!(libname!("Lib{}", 5).as_str(), "Lib5");

        let unnamed: UnnamedFields<SemId> = fields!(SemId::UNIT, SemId::BYTE);
        assert_eq!(unnamed.len(), 2);
        let named_lit: NamedFields<SemId> = fields!("first" => SemId::UNIT);
        let named_expr: NamedFields<SemId> = fields!(fname!("first") => SemId::UNIT);
        assert_eq!(named_lit, named_expr);

        let ev_range: EnumVariants = variants!(0..=3);
        assert_eq!(ev_range.len(), 4);
        let ev_list: EnumVariants = variants!("one", "two");
        assert_eq!(ev_list.len(), 2);

        let uv_auto: UnionVariants<SemId> = variants!("none" => SemId::UNIT, "some" => SemId::U8);
        assert_eq!(uv_auto.len(), 2);
        let uv_tagged: UnionVariants<SemId> =
            variants!("first" => 10 => SemId::UNIT, "second" => 20 => SemId::U8);
        assert_eq!(uv_tagged.tag_by_name(&vname!("second")), Some(20));
    }

    #[test]
    #[should_panic(expected = "invalid identifier name from formatter")]
    fn ident_formatter_invalid_panics() { let _ = ident!("{}", "1invalid"); }

    #[test]
    #[should_panic(expected = "invalid type name from formatter")]
    fn tn_formatter_invalid_panics() { let _ = tn!("{}", "lowercase"); }

    #[test]
    #[should_panic(expected = "invalid variant name from formatter")]
    fn vname_formatter_invalid_panics() { let _ = vname!("{}", "Uppercase"); }

    #[test]
    #[should_panic(expected = "invalid field name from formatter")]
    fn fname_formatter_invalid_panics() { let _ = fname!("{}", "Uppercase"); }

    #[test]
    #[should_panic(expected = "invalid library name from formatter")]
    fn libname_formatter_invalid_panics() { let _ = libname!("{}", "lowercase"); }
}
