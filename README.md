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

`strict_types` is a `#![no_std]` + `alloc`, `unsafe`-forbidden Rust implementation of the
[strict types] system &ndash; a category-theoretic schema AST, type library compiler, semantic
commitment engine, and memory layout analyzer for [generalized algebraic data types (GADT)][gadt]
developed with [type theory] in mind.

Strict Types are:

* __schema-based__ (using strict encoding notation as the canonical schema),
* __semantic__, defining types not only by memory layout, but also by domain meaning and names,
* __deterministic__, producing identical wire layouts and cryptographic commitments across targets,
* __portable__, running on any hardware architecture and OS, including `no_std` embedded and WASM
  environments,
* __confined__, enforcing static bounds on collection cardinalities and serialized byte lengths,
* __formally verifiable__.

To learn more about strict encoding and strict types, [read the specification](https://strict-types.org).

Strict types works with type definitions to support:

- static analysis of data types:
    * computing cryptographic semantic type identifiers (`SemId`);
    * specifying exact structural memory layouts in Vesper (`MemoryLayout`, `TypeVesper`);
    * proving semantic and structural type equivalence;
    * bounding maximum serialized data size (`Sizing`, `MaxLen`);
- composing types into dependency-tracked type libraries (`SymbolicLib`, `TypeLib`);
- linking libraries into self-contained type systems (`SymbolicSys`, `TypeSystem`) and extracting
  minimal type subsets.

## v3.0 Architecture

Starting with v3.0, the strict types stack is cleanly modularized across three sibling repositories:

- **[`strict_encoding`](https://github.com/strict-types/strict-encoding)**: pure `#![no_std]` and
  `no_alloc` by default, `unsafe`-forbidden deterministic and confined binary wire encoding
  (`StrictEncode`, `StrictDecode`, `StrictSerialize`, `StrictDeserialize`, `MaxLen`,
  `StrictMaxLen`, `SerializedBytes`, `StrictWriter`, `StrictReader`, `WriteRaw`, `ReadRaw`, and
  `strict_encoding_derive`).
- **`strict_types`** (this repository): `#![no_std]` + `alloc` GADT schema AST (`Ty<Ref>`, `Cls`),
  restricted-ASCII identifiers (`Ident`, `TypeName`, `FieldName`, `VariantName`, `LibName`),
  1-byte `Primitive` codes and `Sizing` confinement, `StrictDumb` and `StrictType` reflection
  traits, unified procedural derives in [`strict_types_derive`](./derive), `Std` (25-charset
  `AsciiCharset` hierarchy, `Bool`, `U1`..`U7`) and `StrictTypes` standard libraries,
  `LibBuilder -> SymbolicLib -> TypeLib` compilation, tagged-SHA256 Merkle commitments (`SemId`,
  `TypeLibId`, `TypeSysId`) with Baid64 mnemonics, `SystemBuilder -> SymbolicSys -> TypeSystem`
  linking, and Vesper structural memory layouts (`TypeTree`, `MemoryLayout`, `TypeVesper`).
  Re-exports `strict_encoding` traits and derives so downstream crates need only `strict_types`.
- **[`strict_value`](https://github.com/strict-types/strict-value)** (`../strict-value`): dynamic
  untyped/typed value representation (`StrictVal`), STON human-readable value notation, value
  paths, schema-driven `typify` verification against a `TypeSystem`, binary reification and
  serialization of dynamic values, and `serde` (`serde_json`, `serde_yaml`, `toml`) bridging.

Both `strict_types_derive` and `strict_encoding_derive` share the `#[strict_type(...)]` attribute
syntax, so types deriving all six traits
(`StrictDumb, StrictType, StrictEncode, StrictDecode, StrictSerialize, StrictDeserialize`) need
only a single attribute.

## Minimum Supported Rust Version (MSRV) & `no_std`

- **MSRV**: Rust **`1.85.0`** (Rust **2024 edition**).
- **`no_std` support**: the core crate compiles with `#![no_std]` + `alloc` when default features
  are disabled:
  ```toml
  [dependencies]
  strict_types = { version = "3.0", default-features = false }
  ```
  Enable `heapless` alongside `default-features = false` for fixed-capacity stack collections and
  ASCII strings (`HeaplessAscii`, `ConfinedHeaplessAscii`, `Confined<heapless::Vec<...>, ...>`).

## Quickstart

```rust
use strict_types::stl::{AlphaNumDash, NonEmptyAscii, std_stl};
use strict_types::{
    LibBuilder, StrictDecode, StrictDeserialize, StrictDumb, StrictEncode, StrictSerialize,
    StrictType, SystemBuilder,
};

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = "Payments", tags = repr, into_u8, try_from_u8)]
#[repr(u8)]
pub enum AssetKind {
    #[strict_type(dumb)]
    Spot = 0,
    Futures = 1,
}

#[derive(Clone, Eq, PartialEq, Debug)]
#[derive(
    StrictDumb,
    StrictType,
    StrictEncode,
    StrictDecode,
    StrictSerialize,
    StrictDeserialize
)]
#[strict_type(lib = "Payments", max_len = 256)]
pub struct Invoice {
    pub kind: AssetKind,
    pub amount: u64,
    #[strict_type(dumb = NonEmptyAscii::try_from_str("INV-001").unwrap())]
    pub ticker: NonEmptyAscii<16, AlphaNumDash, AlphaNumDash>,
}

fn main() -> Result<(), Box<dyn core::error::Error>> {
    // 1. Confined binary serialization roundtrip
    let invoice = Invoice::strict_dumb();
    let bytes = invoice.to_strict_serialized()?;
    assert_eq!(Invoice::from_strict_serialized(bytes)?, invoice);

    // 2. Transpile Rust types into a compiled TypeLib
    let std = std_stl();
    let lib = LibBuilder::with("Payments", [std.to_dependency_types()])
        .transpile::<Invoice>()
        .compile()?;

    // 3. Link libraries into a self-contained SymbolicSys / TypeSystem
    let sys = SystemBuilder::new()
        .import(lib)?
        .import(std)?
        .finalize()
        .expect("complete type system");
    let sem_id = *sys.resolve("Payments.Invoice").unwrap();
    let minimal = sys.into_type_system().extract([sem_id])?;
    assert!(minimal.get(sem_id).is_some());
    Ok(())
}
```

## Feature Flags

| Feature | Default | Implies | Description |
| :--- | :---: | :--- | :--- |
| `std` | **yes** | `amplify/std`, `strict_encoding/std`, `sha2/std`, `serde?/std` | Enables `std::io` file/stream library serialization (`TypeLib::serialize`, `SymbolicLib::serialize`) and CLI argument parsing (`parse_args`). |
| `armor` | no | `dep:ascii-armor` | Enables Base85 ASCII-armored serialization (`StrictArmor` / `armor::AsciiArmor`, `.sta` format) for `TypeLib`, `SymbolicSys`, and `TypeSystem`. |
| `vesper` | no | &mdash; | Enables declarative Vesper structural type layout AST and rendering (`MemoryLayout::to_vesper`, `TypeVesper`, `Display` for `TypeTree` and `MemoryLayout`). |
| `stl` | no | `std`, `armor`, `vesper` | Enables the `std-stl`, `strict-stl`, and `strict-vesper` CLI binaries for generating `.sty`, `.stl`, `.sta`, and `.vesper` artifacts. |
| `serde` | no | `dep:serde`, `amplify/serde` | Enables `serde::Serialize` and `serde::Deserialize` across AST types, identifiers, `SemVer`, `SymbolicLib`, `TypeLib`, `SymbolicSys`, and `TypeSystem` (compatible with `no_std` + `alloc`). |
| `heapless` | no | `amplify/heapless`, `strict_encoding/heapless` | Enables `StrictType` introspection and re-exports for `HeaplessAscii`, `ConfinedHeaplessAscii`, `NonEmptyHeaplessAscii`, and `Confined<heapless::{Vec, Deque, String}, ...>`. |
| `all` | no | `std`, `vesper`, `armor`, `stl`, `serde`, `heapless` | Enables all optional features. |

## Documentation Guides

- **[Architecture Reference](doc/architecture.md)**: deep dive into 1-byte `Primitive` encoding,
  `Sizing` confinement, the 25-charset restricted-ASCII & identifier hierarchy, `Ty<Ref>` compilation
  stages (`TranspileRef`, 3-level `LibRef`/`InlineRef`..`InlineRef2`, `SemId`, `TypeSymbol`),
  tagged-SHA256 Merkle commitments, and Vesper layouts.
- **[End-to-End Workflow Guide](doc/workflow.md)**: practical walkthroughs for transpiling libraries
  with dependencies, exporting `.stl`/`.sta`/`.sty`, linking a `TypeSystem`, extracting minimal
  type subsets, validating untrusted schemas, and rendering Vesper specs.
- **[Procedural Derive Reference](doc/derive.md)**: complete reference for
  `#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode, StrictSerialize, StrictDeserialize)]`,
  container/variant/field attributes, generic bound inference, deterministic `strict_name`
  composition, and compile-time invariant checks.

## CLI Tools

Building with `--features stl` provides three command-line utilities:

- **`std-stl`**: exports the `Std@0.1.0` standard library in human-readable `.sty` (`--sty`,
  printed to `stdout` when no arguments are passed), binary `.stl` (`--stl`), or Base85
  ASCII-armored `.sta` (`--sta`) format into a target directory (defaults to `stl/` when a format
  flag is given without a path):
  ```console
  cargo run --features stl --bin std-stl -- --sty stl
  cargo run --features stl --bin std-stl -- --stl stl
  cargo run --features stl --bin std-stl -- --sta stl
  ```
- **`strict-stl`**: exports the self-describing `StrictTypes@0.1.0` type library using the same
  `[--sty|--stl|--sta] [dir]` arguments:
  ```console
  cargo run --features stl --bin strict-stl -- --sty stl
  cargo run --features stl --bin strict-stl -- --stl stl
  cargo run --features stl --bin strict-stl -- --sta stl
  ```
- **`strict-vesper`** (requires `--features std,vesper` or `--features stl`): compiles
  `StrictTypes.TypeLib`, links it with `Std`, and writes its structural memory layout specification
  to [`stl/TypeLib.vesper`](stl/TypeLib.vesper):
  ```console
  cargo run --features std,vesper --bin strict-vesper
  ```

## Strict Types Libraries

The crate reflects on both the standard type set and its own schema AST, producing canonical strict
type libraries committed in [`stl/`](stl/):

- **`Std`** (`v0.1.0`) library id:
  `stl:nHpjvt~5-d1OjSeE-JHjMs_3-fDP5oss-r0v5Tin-hiReMJk#giraffe-robert-snake`
  ([`stl/Std@0.1.0.sty`](stl/Std@0.1.0.sty), [`stl/Std@0.1.0.stl`](stl/Std@0.1.0.stl),
  [`stl/Std@0.1.0.sta`](stl/Std@0.1.0.sta))
- **`StrictTypes`** (`v0.1.0`) library id:
  `stl:T0C9bE~G-BSN3LQa-N7k0In7-XJB6p3k-iteVCg9-8EPzRjM#caviar-fortune-wedding`
  ([`stl/StrictTypes@0.1.0.sty`](stl/StrictTypes@0.1.0.sty),
  [`stl/StrictTypes@0.1.0.stl`](stl/StrictTypes@0.1.0.stl),
  [`stl/StrictTypes@0.1.0.sta`](stl/StrictTypes@0.1.0.sta),
  [`stl/TypeLib.vesper`](stl/TypeLib.vesper))

## Contributing

See [CONTRIBUTING.md](./CONTRIBUTING.md) for contribution guidelines.

## License

The libraries are distributed on the terms of [Apache 2.0 license](LICENSE).

[strict types]: https://strict-types.org

[gadt]: https://en.wikipedia.org/wiki/Algebraic_data_type

[type theory]: https://en.wikipedia.org/wiki/Type_theory
