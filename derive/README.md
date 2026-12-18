# Strict types derivation macros

![Build](https://github.com/strict-types/strict-types/workflows/Build/badge.svg)
![Tests](https://github.com/strict-types/strict-types/workflows/Tests/badge.svg)
![Lints](https://github.com/strict-types/strict-types/workflows/Lints/badge.svg)
[![codecov](https://codecov.io/gh/strict-types/strict-types/branch/master/graph/badge.svg)](https://codecov.io/gh/strict-types/strict-types)

[![crates.io](https://img.shields.io/crates/v/strict_types_derive)](https://crates.io/crates/strict_types_derive)
[![Docs](https://docs.rs/strict_types_derive/badge.svg)](https://docs.rs/strict_types_derive)
[![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-success.svg)](https://github.com/rust-secure-code/safety-dance/)
[![Apache-2 licensed](https://img.shields.io/crates/l/strict_types_derive)](../LICENSE)

Procedural derivation macros for type-system schema introspection and dummy-value construction in
[`strict_types`].

The development of the library is supported by
[UBIDECO Labs](https://ubideco.org).

## Documentation

Detailed developer & API documentation for the library can be accessed
at <https://docs.rs/strict_types_derive/>

## Usage

To use the library, reference [`strict_types`] in the `[dependencies]` section of your
`Cargo.toml`:

```toml
strict_types = "3.0"
```

This crate exports `StrictDumb`, `StrictType`, `StrictEncode`, `StrictDecode`, `StrictSerialize`,
and `StrictDeserialize` derivation macros (all defaulting the target crate path to `strict_types`
when `crate` is omitted, so downstream crates depending only on [`strict_types`] can derive all six
traits with `#[strict_type(lib = ..., max_len = ...)]` and no `strict_encoding` dependency).
Standalone binary-only crates using `strict_encoding` directly use [`strict_encoding_derive`],
which defaults `crate` to `strict_encoding`.

### Attributes

`#[strict_type(...)]` (and optionally `#[strict_encoding(...)]` on `StrictEncode` / `StrictDecode` /
`StrictSerialize` / `StrictDeserialize`) customizes derivation at container, variant, and field
levels:

- **Container level**: `lib = ...` (required for `StrictType` / `StrictDumb`, optional for
  `StrictEncode` / `StrictDecode` / `StrictSerialize` / `StrictDeserialize`), `max_len = ...`
  (required for `StrictSerialize` / `StrictDeserialize`; sets `type MaxLen = MaxLen<...>` and
  verifies compile-time serialization/deserialization bound agreement), `crate` / `crate = ...`
  (defaults to `strict_types` when omitted, or `crate` when passed without `= ...`),
  `rename = "..."`, `dumb = ...`, `tags = repr | order | custom` (required for enums), `into_u8`,
  and `try_from_u8` (for primitive enums).
- **Variant level**: `tag = ...` (`u8` integer literal), `rename = "..."`, `dumb`.
- **Field level**: `rename = "..."` (named fields), `dumb = ...`, `skip`.

## Contributing

Contribution guidelines can be found in [CONTRIBUTING](../CONTRIBUTING.md).

## Licensing

The libraries are distributed on the terms of the Apache 2.0 open-source license.
See [LICENSE](../LICENSE) for details.

[`strict_types`]: https://crates.io/crates/strict_types
[`strict_encoding_derive`]: https://crates.io/crates/strict_encoding_derive
