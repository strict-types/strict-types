# Procedural Derive Reference (`strict_types_derive`)

`strict_types` re-exports six procedural derive macros from `strict_types_derive` (both at the
crate root `strict_types::*` and under `strict_types::derive::*`):

- `#[derive(StrictDumb)]`
- `#[derive(StrictType)]`
- `#[derive(StrictEncode)]`
- `#[derive(StrictDecode)]`
- `#[derive(StrictSerialize)]`
- `#[derive(StrictDeserialize)]`

All six macros are configured through a single `#[strict_type(...)]` attribute and default the
target crate path to `strict_types`, so downstream crates need **only** `strict_types` in
`Cargo.toml` (with no direct `strict_encoding` dependency and no `crate = ...` boilerplate).

For pipeline usage see [End-to-End Workflows](workflow.md); for schema AST and wire invariants see
[Architecture Reference](architecture.md).

---

## 1. Overview of Derived Traits by Rust Shape

| Rust Type Shape | `StrictDumb` | `StrictType` (+ Marker Traits) | `StrictEncode` / `StrictDecode` | `StrictSerialize` / `StrictDeserialize` |
| :--- | :--- | :--- | :--- | :--- |
| **Named struct** (`struct S { a: T }`) | `StrictDumb` | `StrictType` + `StrictProduct` + `StrictStruct` (`ALL_FIELDS`) | Sequential field wire encode/decode | `type MaxLen = MaxLen<N>` + `const` agreement check |
| **Tuple / newtype struct** (`struct W(T)`) | `StrictDumb` | `StrictType` + `StrictProduct` + `StrictTuple` (`FIELD_COUNT`) | Positional field wire encode/decode | `type MaxLen = MaxLen<N>` + `const` agreement check |
| **Unit struct** (`struct Marker;`) | `StrictDumb` (`Self`) | `StrictType` (`write_unit::<Self>()`, `Ty::UNIT`) | **Compile error** *(use `()` inline instead)* | **Compile error** *(use `()` inline instead)* |
| **Primitive enum** *(all unit variants)* | `StrictDumb` | `StrictType` + `StrictSum` + `StrictEnum` *(+ `From`/`TryFrom<u8>` via `into_u8`, `try_from_u8`)* | 1-byte `u8` discriminant (`tags = repr`) | `type MaxLen = MaxLen<N>` + `const` agreement check |
| **Associated enum** *(>= 1 tuple/struct variant)* | `StrictDumb` | `StrictType` + `StrictSum` + `StrictUnion` | 1-byte `u8` tag (`tags = order \| custom`) + variant payload | `type MaxLen = MaxLen<N>` + `const` agreement check |
| **`union` / empty `enum E {}`** | **Compile error** | **Compile error** | **Compile error** | **Compile error** |

### Important Note: Blanket `StrictDumb` for `Default` Types

`strict_types` provides a blanket implementation:

```rust
impl<T: StrictType + Default> StrictDumb for T {
    fn strict_dumb() -> T { T::default() }
}
```

Therefore:
- If your type already derives or implements `Default` **and** `StrictType`, it **automatically**
  implements `StrictDumb` — do **not** also add `#[derive(StrictDumb)]` on that type, or Rust will
  report a conflicting trait implementation.
- Use `#[derive(StrictDumb)]` when a type cannot implement `Default` (for example, structs
  containing `NonZeroU*`, `NonEmptyVec`, `NonEmptyAscii`, or domain types without a sensible
  default, or enums where you prefer `#[strict_type(dumb)]` over `#[derive(Default)]`).

### Coexistence of `#[strict_type(...)]` and `#[strict_encoding(...)]`

- `StrictDumb` and `StrictType` read `#[strict_type(...)]`.
- `StrictEncode`, `StrictDecode`, `StrictSerialize`, and `StrictDeserialize` read **both**
  `#[strict_type(...)]` and `#[strict_encoding(...)]` seamlessly:
  - In standard `strict_types` crates, put everything in `#[strict_type(...)]`.
  - For binary-only helper types that do not derive `StrictType` / `StrictDumb`, `lib = ...` is
    optional, and you may use either `#[strict_type(...)]`, `#[strict_encoding(...)]`, or no
    attribute at all (for plain structs/tuples).
  - If you need `StrictType` to target one crate path and `StrictEncode`/`StrictDecode` to target
    another, `#[strict_encoding(crate = ...)]` overrides the crate path specifically for the four
    encoding/serialization traits while sharing `tags`, `tag`, `skip`, `rename`, and `max_len` from
    `#[strict_type(...)]` (duplicate `tags`, `tag`, or `max_len` across both attributes on the same
    item is rejected at compile time).

---

## 2. Container-Level Attributes

Placed on the `struct` or `enum` item: `#[strict_type(...)]`.

| Attribute | Syntax | Required? | Applies To | Description |
| :--- | :--- | :---: | :--- | :--- |
| **`lib`** | `lib = "MyLib"` or `lib = MY_LIB_CONST` | **Yes** for `StrictType`, `StrictDumb`; optional for encode/serialize | Structs & Enums | Sets `StrictType::STRICT_LIB_NAME` (`&'static str` literal or const expression). Must be a valid `LibName` (`1..=100` chars, starts with `A-Z` or `_`, rest `A-Za-z0-9_`). |
| **`max_len`** | `max_len = 1024` or `max_len = U24MAX` or `max_len = { A + B }` | **Yes** for `StrictSerialize`, `StrictDeserialize` | Non-unit Structs & Enums | Sets `type MaxLen = MaxLen<...>` bounding maximum serialized byte length (`usize` integer literal, constant path, or `const` expression in `0..=u64::MAX`). |
| **`rename`** | `rename = "WireFrame"` | Optional | Structs & Enums | Overrides the strict `TypeName` in `StrictType::strict_name()` and the static type name reported in `DecodeError::{EnumTagNotKnown, UnionTagNotKnown}`. Must start with uppercase ASCII `A-Z`. |
| **`dumb`** | `dumb = Self::new()` or `dumb = { Self { a: 1 } }` | Optional *(or variant `dumb` on enums)* | Structs & Enums | Custom expression returned by `StrictDumb::strict_dumb()`. Takes precedence over variant- and field-level `dumb` attributes. Wrap struct-literal expressions with `{ ... }`. |
| **`tags`** | `tags = repr` \| `tags = order` \| `tags = custom` | **Yes** on all Enums | Enums only | Selects how `u8` variant wire tags are assigned (see details below). |
| **`into_u8`** | `into_u8` *(flag)* | Optional | Primitive Enums (`StrictType`) | Generates `impl From<Enum> for u8 { fn from(v: Enum) -> u8 { v as u8 } }`, satisfying `StrictEnum`'s `u8: From<Self>` bound. |
| **`try_from_u8`** | `try_from_u8` *(flag)* | Optional | Primitive Enums (`StrictType`) | Generates `impl TryFrom<u8> for Enum` with `type Error = VariantError<u8>`, satisfying `StrictEnum`'s `TryFrom<u8>` bound. |
| **`crate`** | `crate` or `crate = my_reexport::strict_types` | Optional *(defaults to `strict_types`)* | Structs & Enums | Overrides the path prefix used for generated trait impls. Bare `#[strict_type(crate)]` resolves to `crate` (for internal `strict_types` types). |

### Enum Tagging Modes (`tags = repr | order | custom`)

1. **`tags = repr`** *(mandatory for **primitive enums** where all variants are unit variants;
   prohibited on associated enums)*:
   - Uses each variant's Rust discriminant (`Self::Variant as u8`).
   - Pair with `#[repr(u8)]` and `into_u8, try_from_u8` when deriving `StrictType`:
     ```rust
     #[derive(Copy, Clone, Eq, PartialEq, Debug)]
     #[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
     #[strict_type(lib = "Net", tags = repr, into_u8, try_from_u8)]
     #[repr(u8)]
     pub enum Protocol {
         #[strict_type(dumb)]
         Tcp = 6,
         Udp = 17,
     }
     ```
   - Per-variant `#[strict_type(tag = ...)]` is **prohibited** when `tags = repr`; write `= N`
     discriminants directly on the Rust enum variants instead.

2. **`tags = order`** *(allowed on **associated enums** only)*:
   - Assigns sequential 0-based `u8` tags (`0, 1, 2, ...`) according to variant declaration order.
   - Individual variants may override their tag with `#[strict_type(tag = N)]` (provided no two
     variants collide on the same `u8` tag).

3. **`tags = custom`** *(allowed on **associated enums** only)*:
   - Requires an explicit `#[strict_type(tag = N)]` (`0..=255`) on **every** variant — ideal for
     versioned wire protocols with sparse or grouped opcodes:
     ```rust
     #[derive(Clone, Eq, PartialEq, Debug)]
     #[derive(
         StrictDumb,
         StrictType,
         StrictEncode,
         StrictDecode,
         StrictSerialize,
         StrictDeserialize
     )]
     #[strict_type(lib = "Net", tags = custom, max_len = 1024)]
     pub enum Command {
         #[strict_type(tag = 0x00, dumb)]
         Nop,
         #[strict_type(tag = 0x10, rename = "sendData")]
         Send(u16, [u8; 32]),
         #[strict_type(tag = 0x20)]
         Close { reason_code: u8 },
     }
     ```

---

## 3. Variant-Level Attributes

Placed on individual `enum` variants: `#[strict_type(...)]` (or `#[strict_encoding(tag = ...)]`).

| Attribute | Syntax | Allowed When | Description |
| :--- | :--- | :--- | :--- |
| **`tag`** | `tag = 0x10` or `tag = 16` | Associated enums (`tags = custom` required; `tags = order` optional; prohibited on `tags = repr`) | Explicit `u8` (`0..=255`) wire tag for this variant. |
| **`rename`** | `rename = "customVariant"` | Any enum variant (`StrictType`) | Overrides automatic `lowerCamelCase` naming. Must be `1..=100` chars, starting with `a-z` or `_` and continuing with `A-Za-z0-9_`. |
| **`dumb`** | `dumb` *(flag)* | Any enum variant (`StrictDumb`) | Marks the variant constructed by `StrictDumb::strict_dumb()` (populating any variant fields using their field `dumb` / `Default` / `StrictDumb`). At most **one** variant may carry `dumb`. |

### Default Variant Naming Convention

When `rename` is omitted on a variant:
1. Raw identifier prefixes (`r#`) are stripped and the identifier is converted to `lowerCamelCase`
   via `heck::ToLowerCamelCase` (e.g., `MustCamelize` -> `"mustCamelize"`, `Ping` -> `"ping"`).
2. If the resulting string starts with a non-alphabetic character (such as a leading digit from `_0`
   -> `"0"`), a leading `'_'` is prepended (`"_0"`).
3. Note that single uppercase letters like `A` camelize to `"a"`; if an enum contains both `A` and
   `a` (such as ASCII character sets), rename uppercase variants explicitly (e.g.,
   `#[strict_type(rename = "_A")]`).

---

## 4. Field-Level Attributes

Placed on named struct fields, tuple struct fields, or associated enum variant fields:
`#[strict_type(...)]` (or `#[strict_encoding(skip)]`).

| Attribute | Syntax | Allowed On | Description |
| :--- | :--- | :--- | :--- |
| **`rename`** | `rename = "payloadLen"` | **Named** fields only *(prohibited on unnamed tuple fields)* | Overrides automatic `snake_case` -> `lowerCamelCase` conversion (e.g., `first_byte` -> `"firstByte"`). Must be `1..=100` chars, starting with `a-z` or `_`. |
| **`dumb`** | `dumb = NonZeroU16::MIN` | Named & unnamed fields | Custom expression used for this field in `StrictDumb::strict_dumb()`, bypassing any `StrictDumb` trait bound on the field's type. |
| **`skip`** | `skip` *(flag)* | Named & unnamed fields | Excludes the field from the strict type schema (`StrictType`, `ALL_FIELDS`, `FIELD_COUNT`) and binary wire encoding (`StrictEncode`). Reconstructs the field via `Default::default()` in `StrictDecode` (and in `StrictDumb` unless `dumb = ...` is also specified on the field). |

### Example: Combining `dumb`, `rename`, and `skip`

```rust
use core::num::NonZeroU32;
use strict_types::{
    StrictDecode, StrictDeserialize, StrictDumb, StrictEncode, StrictSerialize, StrictType,
};

#[derive(Clone, Eq, PartialEq, Debug)]
#[derive(
    StrictDumb,
    StrictType,
    StrictEncode,
    StrictDecode,
    StrictSerialize,
    StrictDeserialize
)]
#[strict_type(lib = "SessionLib", rename = "SessionFrame", max_len = 128)]
pub struct Frame<'cache> {
    #[strict_type(dumb = NonZeroU32::MIN)]
    pub session_id: NonZeroU32,

    #[strict_type(rename = "seqNo", dumb = 1)]
    pub sequence_number: u16,

    /// Transient in-memory borrow: omitted from schema & wire, initialized to `None` on decode!
    #[strict_type(skip)]
    pub cached_slice: Option<&'cache [u8]>,
}
```

In `SessionLib`, `Frame<'cache>` transpiles to:

```text
data SessionFrame : sessionId N32, seqNo U16
```

---

## 5. Minimal Generic `where`-Bound Inference

Instead of naively adding trait bounds to every generic type parameter declared on a `struct` or
`enum`, `strict_types_derive` inspects the actual field AST (`src/params.rs`) and infers **minimal**
`where` predicates per derived trait:

### Special Exemptions

1. **`PhantomData<T>`**: completely ignored during bound collection — `T` receives **zero** bounds
   across all six derives (allowing unencoded marker types!).
2. **Skipped fields (`#[strict_type(skip)]`)**:
   - **Zero bounds** in `StrictEncode`, `StrictSerialize`, and `StrictType` on unions.
   - Requires `::core::default::Default` in `StrictDecode`, `StrictDeserialize`, `StrictDumb` (when
     field `dumb` is absent), and `StrictType` on structs (when container/field `dumb` is absent,
     because `StrictProduct: StrictDumb`).
   - **Defaultable container optimization**: if a skipped field's type is `Option<T>`, `Vec<T>`,
     `VecDeque<T>`, `BTreeSet<T>`, `BTreeMap<K, V>`, or a reference `&'a T` (without mentioning `T`),
     `Default` holds unconditionally on the outer container (`Option<T>: Default`, `Vec<T>: Default`)
     — so `T: Default` is **not** required!
3. **Container- and field-level `dumb = ...`**:
   - Setting container `#[strict_type(dumb = ...)]` adds **zero** `StrictDumb` bounds in
     `StrictDumb`, and relaxes struct `StrictType` bounds from `T: StrictType + StrictDumb` down to
     `T: StrictType`!
   - On enums deriving `StrictDumb` without container `dumb`, bounds are collected **only** from
     the single variant marked `#[strict_type(dumb)]` — type parameters appearing exclusively in
     other variants receive no `StrictDumb` bound.
4. **Associated type projections (`T::Item`, `<T as Trait>::Item`)**: bounds are emitted directly
   on the associated type projection rather than over-constraining `T`.

### Summary of Inferred Bounds per Derive Macro

| Derive Macro | Non-Skipped Field Using `T` | `#[strict_type(skip)]` Field Using `T` | `PhantomData<T>` |
| :--- | :--- | :--- | :---: |
| **`StrictDumb`** | `T: StrictDumb` *(none if container/field `dumb = ...`, or non-dumb enum variant)* | `T: Default` *(unless container/field `dumb`, or `Option<T>`/`Vec<T>`/etc.)* | *none* |
| **`StrictType`** *(struct / tuple)* | `T: StrictType + StrictDumb` *(or `T: StrictType` if container/field `dumb` is set)* | `T: Default` *(unless container/field `dumb`, or `Option<T>`/`Vec<T>`/etc.)* | *none* |
| **`StrictType`** *(associated enum)* | `T: StrictType + StrictDumb` | `T: Default` *(only on the `dumb` variant when container `dumb` is absent)* | *none* |
| **`StrictType`** *(unit struct / prim enum)* | *none* | *n/a* | *none* |
| **`StrictEncode`** | `T: StrictEncode` | *none* | *none* |
| **`StrictDecode`** | `T: StrictDecode` | `T: Default` *(unless `Option<T>`/`Vec<T>`/etc.)* | *none* |
| **`StrictSerialize`** | `T: StrictEncode` | *none* | *none* |
| **`StrictDeserialize`** | `T: StrictEncode + StrictDecode` | `T: Default` *(unless `Option<T>`/`Vec<T>`/etc.)* | *none* |

---

## 6. Deterministic `StrictType::strict_name` Composition

Rust's `core::any::type_name::<Self>()` is compiler-version-dependent and not guaranteed to be
deterministic across toolchains or crate graph refactorings. `#[derive(StrictType)]` therefore
generates **fully deterministic** `strict_name()` implementations without calling
`any::type_name::<Self>()` on the container:

1. **Explicit `#[strict_type(rename = "CustomName")]`**:
   Emits a compile-time `const` validated `TypeName`:
   ```rust
   fn strict_name() -> Option<TypeName> {
       Some(const { TypeName::from_static("CustomName") })
   }
   ```
2. **Non-generic types and lifetime-only generic types** (e.g., `struct BorrowedView<'a>`):
   Lifetimes are erased completely, emitting a `const` `TypeName::from_static("BorrowedView")` with
   zero runtime allocation.
3. **Type-generic and const-generic types** (e.g., `struct FixedChunk<const N: usize>`,
   `struct Field<Ref: TypeRef>`):
   Composes the specialized strict `TypeName` deterministically via `TypeNameBuilder`:
   - Lifetime parameters (`'a`) are skipped.
   - Type parameters bounded by a strict trait (`StrictType`, `StrictProduct`, `StrictTuple`,
     `StrictStruct`, `StrictSum`, `StrictEnum`, `StrictUnion`, `TypeRef`, or `LibSubref`) call
     `.push_strict::<T>()`, appending `T::strict_name()` (or sanitized `type_name::<T>()` if `T` is
     an unnamed embedded type like `u16` or `[u8; 32]`).
     - Example: `Field<InlineRef1>` -> `"FieldInlineRef1"`.
   - Unbounded type parameters (e.g., phantom markers) call `.push_raw::<M>()`, stripping module
     paths, lifetimes, references, and punctuation.
   - Const generic parameters call `.push_const(N)` (`Display` formatting).
     - Example: `FixedChunk<16>` -> `"FixedChunk16"`.
   - `.finish()` truncates at `IDENT_MAX_LEN` (`100` chars) and validates `TypeName` invariants.

---

## 7. Compile-Time & Macro-Time Invariant Checks

`strict_types_derive` rejects invalid schemas at compile time rather than deferring failures to
runtime:

| Invariant Category | Compile-Time Check |
| :--- | :--- |
| **Unsupported shapes** | Rust `union`s and uninhabited enums (`enum Empty {}`) fail macro expansion on all six derives; unit structs (`struct Unit;`) fail on `StrictEncode`, `StrictDecode`, `StrictSerialize`, and `StrictDeserialize`. |
| **Field count bounds** | Named structs, tuple structs, and non-unit enum variants with **0 non-skipped fields** (e.g., all fields marked `#[strict_type(skip)]`) or **> 255 non-skipped fields** fail macro expansion. |
| **Enum variant bounds & `tags` mode** | Enums with **> 256 variants** or missing `tags = ...` fail; primitive enums using `tags = order \| custom` fail; associated enums using `tags = repr` fail; `tags = custom` variants missing `tag = N` or with `N > 255` fail. |
| **`tags = repr` discriminant safety** | Emits a `const` evaluation block casting every variant discriminant to `u128`, asserting `raw[i] <= u8::MAX as u128` (rejecting negative signed discriminants and `#[repr(u16)]` discriminants `>= 256`) and asserting `raw[i] != raw[j]` (rejecting truncated `as u8` collisions like `1` and `257`). |
| **Unique tags & camelCase names** | Duplicate `u8` variant tags (including `tags = order` index colliding with an explicit `tag = N`), duplicate camelized/renamed field names (e.g., `foo_bar` and `fooBar` both mapping to `"fooBar"`), and duplicate camelized/renamed variant names fail macro expansion with span-pointed diagnostics. |
| **Identifier syntax & length** | `TypeName` (`rename` or struct/enum ident) is checked for `1..=100` chars, `[A-Z]` start, `[A-Za-z0-9_]*` continuation; `FieldName` and `VariantName` are checked for `1..=100` chars, `[a-z_]` start, `[A-Za-z0-9_]*` continuation. |
| **`StrictDumb` enum selection** | Enums deriving `StrictDumb` without container `dumb = ...` fail if zero variants or more than one variant carries `#[strict_type(dumb)]`. |
| **`max_len` & `StrictDeserialize` agreement** | Negative `max_len`, non-`usize` integer suffixes, literals `> u64::MAX`, and duplicate `max_len` across `#[strict_type]`/`#[strict_encoding]` fail macro expansion. `#[derive(StrictDeserialize)]` emits a hidden `const` trait-bound assertion (`__AssertMaxLen`) verifying `<Self as StrictSerialize>::MaxLen` is identical to `MaxLen<max_len>`, catching mismatches against manual `StrictSerialize` impls at compile time. |
