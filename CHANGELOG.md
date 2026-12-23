Changelog
=========

Release v3.0.0-beta.1
---------------------
- Upgrade workspace to Rust 2024 edition with MSRV `1.85.0`
- Modularize the v3.0 stack across three crates: extract `no_std` + `no_alloc` confined binary wire
  encoding into `strict_encoding` v3.0 and extract dynamic `StrictVal` reflection, STON text
  notation, value paths, schema-driven `typify`/reification, and JSON/YAML/TOML bridging into
  `strict_value` v3.0, keeping the GADT schema AST, type libraries, semantic commitments, type
  systems, Vesper memory layouts, and unified procedural derives in `strict_types` v3.0
- Support `#![no_std]` + `alloc` (`std` feature enabled by default, optional) and add the `heapless`
  feature for fixed-capacity stack collections and ASCII strings (`HeaplessAscii`,
  `ConfinedHeaplessAscii`, `NonEmptyHeaplessAscii`, and `Confined<heapless::{Vec, Deque, String}>`)
- Adopt `amplify` v5.0 (`amplify_str` / `amplify_ascii` 25-charset `AsciiCharset` hierarchy,
  `AsciiStr`, `AsciiString`, `astr!`, `ConfinedAscii`, `NonEmptyAscii`, `DeserBorrowStr`, and
  `amplify::stringly` conversions)
- Replace `TypedWrite::register_rstring` with `TypedWrite::register_ascii` supporting both
  homogeneous list and heterogeneous leading/continuation charset layouts
- Make `SymbolicLib::compile`, `SymbolicLib::type_ids`, and `TypeTreeIter` cycle-safe (`CyclicType`
  detection and ancestor cycle guards) and validate nested `Embedded` unknown type references
- Emit exact `@mnemonic(...)` semantic type commitments in `SymbolicLib` `.sty` source output
- Fix Vesper structural layout generation for sparse union variant tags (`ItemCase::UnionVariant`),
  unnamed multi-field tuple elements (`_0`, `_1`, ...), and >255 combined enum attributes
- Add full SemVer 2.0.0 support (`SemVer`, `PreFragment`, `BuildFragment`, `SemVerIdent`,
  `SemVerError`, and §11 `precedence_cmp` ordering)
- Generate deterministic `StrictType::strict_name` implementations via `const` `TypeName::from_static`
  and `TypeNameBuilder` (eliminating `core::any::type_name` non-determinism), infer minimal generic
  `where` bounds across `StrictDumb`, `StrictType`, `StrictEncode`, `StrictDecode`,
  `StrictSerialize`, and `StrictDeserialize` derives, support container-level `max_len` (`MaxLen`)
  with compile-time serialization/deserialization bound agreement, and emit deterministic static
  type names in decode errors
- Use precomputed SHA-256 tag midstates (`SEM_ID_TAG_MID`, `LIB_ID_TAG_MID`, `TYPESYS_ID_TAG_MID`)
  for `SemId`, `TypeLibId`, and `TypeSysId` Merkle commitments
- Complete `#![deny(missing_docs)]` crate documentation, add `doc/architecture.md`,
  `doc/workflow.md`, and `doc/derive.md` developer guides, and regenerate `Std@0.1.0` and
  `StrictTypes@0.1.0` STL and Vesper artifacts


Release v0.4.0
--------------
- ASCII character primitive type
- TypeRef convenience methods


Release v0.2.0
--------------
- Serde for type system
- Static library


Release v0.1.0
--------------

- Schema data types
- Collection data types
- Strict encoding and decoding of type system
- Display representation of data types in Parseltongue