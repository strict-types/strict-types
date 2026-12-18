# Strict types AST and typelib implementation

![Build](https://github.com/strict-types/strict-types/workflows/Build/badge.svg)
![Tests](https://github.com/strict-types/strict-types/workflows/Tests/badge.svg)
![Lints](https://github.com/strict-types/strict-types/workflows/Lints/badge.svg)
[![codecov](https://codecov.io/gh/strict-types/strict-types/branch/master/graph/badge.svg)](https://codecov.io/gh/strict-types/strict-types)

[![crates.io](https://img.shields.io/crates/v/strict_types)](https://crates.io/crates/strict_types)
[![Docs](https://docs.rs/strict_types/badge.svg)](https://docs.rs/strict_types)
[![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-success.svg)](https://github.com/rust-secure-code/safety-dance/)
[![Apache-2 licensed](https://img.shields.io/crates/l/strict_types)](./LICENSE)

#### Protobufs for functional programming

This is a set of libraries for working with abstract syntax trees and libraries
of [strict types] &ndash; type system made with category theory which ensures
provable properties and bounds for the in-memory and serialized type
representation.

Strict types is a formal notation for defining and serializing
[generalized algebraic data types (GADT)][gadt] in a deterministic
and confined way. It is developed with [type theory] in mind.

Strict Types are:

* __schema-based__ (with the schema being strict encoding notation),
* __semantic__, i.e. defines types not just as they are laid out in memory,
  but also depending on their meaning,
* __deterministic__, i.e. produces the same result for a given type,
* __portable__, i.e. can run on any hardware architecture and OS, including
  low-performant embedded systems,
* __confined__, i.e. provides guarantees and static analysis on a maximum size
  of the typed data,
* __formally verifiable__.

To learn more about strict encoding [read the spec](https://strict-types.org).

Strict types works with type definitions. It allows:

- static analysis of data types, like
    * defining semantic type ids;
    * specifying exact memory layout;
    * type equivalence in terms of semantics and memory layout;
    * size of serialized data
- composing types into type libraries;
- versioning type libraries basing on the semantic types;

### v3.0 Architecture

Starting with v3.0, type-system schema introspection and confined binary serialization are cleanly
separated:

- **`strict_types`** (this repository): owns `StrictType`, `StrictDumb`,
  `#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode, StrictSerialize, StrictDeserialize)]`
  (via [`strict_types_derive`](./derive), defaulting the target crate to `strict_types`), Strict
  Type System AST metadata (`Ident`, `TypeName`, `FieldName`, `VariantName`, `LibName`, `Primitive`,
  `Sizing`, `Variant`), `Std` and `StrictTypes` STL schema building (`LibBuilder`, `TypeLib`,
  `SymbolicLib`, `TypeSystem`, `SymbolicSys`), semantic type commitments (`SemId`), `StrictVal`
  value reflection, `ConfinedAscii` / `AsciiCharset` standard-library integration, and `serde`
  integration, while re-exporting `strict_encoding` binary serialization traits (`StrictEncode`,
  `StrictDecode`, `StrictSerialize`, `StrictDeserialize`, `MaxLen`, `StrictMaxLen`, and
  `SerializedBytes`). Requires Rust 1.100.0 (MSRV, Rust 2024 edition).
- **[`strict_encoding`](https://github.com/strict-types/strict-encoding)**: pure `no_std` and
  `no_alloc` by default, `unsafe`-forbidden deterministic and confined binary serialization
  (`StrictEncode`, `StrictDecode`, `StrictSerialize`, `StrictDeserialize`, `MaxLen`, `StrictWriter`,
  `StrictReader`, `WriteRaw`, `ReadRaw`, and
  `#[derive(StrictEncode, StrictDecode, StrictSerialize, StrictDeserialize)]`).

Both derive crates share the `#[strict_type(...)]` attribute syntax, so types deriving
`#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode, StrictSerialize, StrictDeserialize)]`
need only a single attribute.

### Feature flags

- `vesper` *(enabled by default)*: enables declarative Vesper structural type layout rendering.
- `armor`: enables Base85 ASCII-armored serialization (`StrictArmor` / `AsciiArmor`) for `TypeLib`,
  `SymbolicSys`, and `TypeSystem`.
- `stl`: enables both `armor` and `vesper` along with the `std-stl`, `strict-stl`, and
  `strict-vesper` CLI binaries.
- `serde`: enables `serde` (`Serialize` / `Deserialize`) across AST metadata, type libraries, type
  systems, and `StrictVal` conversions (`serde_json`, `serde_yaml`, `toml`).
- `all`: enables `vesper`, `armor`, `stl`, and `serde`.

## Strict Types Libraries

The library reflects on itself and the standard type set, producing replicas of its Rust data types
in the strict type system:

- **`Std`** library id:
  `stl:nHpjvt~5-d1OjSeE-JHjMs_3-fDP5oss-r0v5Tin-hiReMJk#giraffe-robert-snake`
  ([`stl/Std@0.1.0.sty`](stl/Std@0.1.0.sty))
- **`StrictTypes`** library id:
  `stl:T0C9bE~G-BSN3LQa-N7k0In7-XJB6p3k-iteVCg9-8EPzRjM#caviar-fortune-wedding`
  ([`stl/StrictTypes@0.1.0.sty`](stl/StrictTypes@0.1.0.sty))

## Contributing

[CONTRIBUTING.md](./CONTRIBUTING.md)

## License

The libraries are distributed on the terms of [Apache 2.0 license](LICENSE).

[strict types]: https://strict-types.org

[gadt]: https://en.wikipedia.org/wiki/Algebraic_data_type

[type theory]: https://en.wikipedia.org/wiki/Type_theory
