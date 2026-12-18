Changelog
=========

Release v3.0.0-beta.1
---------------------
- Upgrade workspace to Rust 2024 edition and MSRV 1.100.0
- Separate binary serialization (`strict_encoding` v3.0) from AST, type libraries, and value
  reflection (`strict_types` v3.0)
- Adopt `amplify` v5.0 (`amplify_str` / `amplify_ascii` 25-charset `AsciiCharset` hierarchy,
  `AsciiStr`, `AsciiString`, `astr!`, `ConfinedAscii`, `NonEmptyAscii`, `DeserBorrowStr`, and
  `amplify::stringly` conversions)
- Replace `TypedWrite::register_rstring` with `TypedWrite::register_ascii` supporting both
  homogeneous list and heterogeneous leading/continuation charset layouts
- Infer minimal generic `where` bounds across `StrictDumb`, `StrictType`, `StrictEncode`,
  `StrictDecode`, `StrictSerialize`, and `StrictDeserialize` derives, support container-level
  `max_len` trait-bound serialization (`MaxLen`), and emit deterministic static type names in
  decode errors
- Regenerate `Std@0.1.0` and `StrictTypes@0.1.0` STL and Vesper artifacts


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