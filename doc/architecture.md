# `strict_types` Architecture Reference

This document provides a technical deep dive into the core data structures, bit-level encodings,
restricted-ASCII type system, parameterized GADT AST stages, cryptographic Merkle commitments, and
Vesper structural memory layouts implemented in `strict_types` v3.0.

For practical code walkthroughs, see [End-to-End Workflows](workflow.md). For procedural macro
syntax and codegen rules, see [Procedural Derive Reference](derive.md).

---

## 1. Design Philosophy & v3.0 Stack Topology

Strict types model data structures as **confined generalized algebraic data types (GADTs)** built
from finite product types (tuples, structs), finite sum types (primitive enums, tagged unions),
primitives, and cardinality-bounded collections. Unlike open wire formats:

- There are **no null pointers** (`Option<T>` is explicitly the 2-variant union
  `none#0 () | some#1 T`).
- There are **no unbounded collections** (every `List`, `Set`, `Map`, and ASCII/Unicode string
  carries an explicit `Sizing { min, max }` bound, and every `Array` carries a `u16` length in
  `1..=65535`).
- There are **no recursive infinite-size types** (cyclic value definitions are rejected during
  compilation).
- Types have **semantic identity** (`SemId`): two structs with identical wire bytes `(U64, U64)`
  but distinct type names (`PriceRange` vs `TimeSpan`) or distinct field names (`min, max` vs
  `start, end`) produce distinct cryptographic `SemId` commitments.

### Three-Crate Separation in v3.0

| Crate | Environment | Responsibility |
| :--- | :--- | :--- |
| **`strict_encoding`** | `#![no_std]`, `no_alloc` default, `forbid(unsafe_code)` | Confined little-endian binary wire encoding/decoding (`StrictEncode`, `StrictDecode`, `StrictSerialize`, `StrictDeserialize`, `MaxLen`, `WriteRaw`, `ReadRaw`, `StrictWriter`, `StrictReader`). |
| **`strict_types`** | `#![no_std]` + `alloc` (`std` optional), `forbid(unsafe_code)` | GADT schema AST (`Ty<Ref>`), `Primitive` & `Sizing`, 25-charset restricted ASCII & identifiers, `StrictType`/`StrictDumb`, unified `strict_types_derive`, `Std` & `StrictTypes` STLs, `LibBuilder -> SymbolicLib -> TypeLib`, `SemId`/`TypeLibId`/`TypeSysId` commitments, `SystemBuilder -> SymbolicSys -> TypeSystem`, and Vesper memory layouts. |
| **`strict_value`** | `std` / `serde` | Dynamic value AST (`StrictVal`), STON notation, value paths, schema-driven `typify` verification against a `TypeSystem`, binary reification, and JSON/YAML/TOML bridging. |

---

## 2. `Primitive` 1-Byte Encoding

Every scalar primitive in `strict_types` is represented by a single byte `Primitive(u8)`
(`src/primitives.rs`). That single byte encodes both the **numeric class** (`NumCls`) and the
**exact byte width** (`NumSize`), supporting integers and floats up to **528 bytes** (4,224 bits).

### Bit Layout of `Primitive(u8)`

```text
  Bit:    7     6     5     4     3     2     1     0
       +-----+-----+-----+-----+-----+-----+-----+-----+
       |  NumCls   | Mode|       Size / Factor         |
       +-----+-----+-----+-----+-----+-----+-----+-----+
         (0xC0)     (0x20)          (0x1F)
```

1. **Bits `7..=6` (`code & 0xC0`) — `NumCls`**:
   - `0x00` (`0b00xx_xxxx`): `NumCls::Unsigned` (`U8`..`U1024`, up to 528 bytes)
   - `0x40` (`0b01xx_xxxx`): `NumCls::Signed` (`I8`..`I1024`, two's complement, up to 528 bytes)
   - `0x80` (`0b10xx_xxxx`): `NumCls::NonZero` (`N8`..`N128`, non-zero unsigned integers)
   - `0xC0` (`0b11xx_xxxx`): `NumCls::Float` (IEEE-754 / tapered floating-point formats)

2. **Bit `5` (`code & 0x20`) and Bits `4..=0` (`code & 0x1F`) — `NumSize`**:
   - **Direct byte mode (`bit 5 == 0`, `size = 1..=31`)**:
     The low 5 bits store the exact byte size directly (`1..=31` bytes, covering `U8` through
     `U160` and all non-power-of-two widths like `U24`, `U40`, `U48`, `U56`, `F80`).
   - **Factored mode (`bit 5 == 1`, `factor = 0..=31`)**:
     For primitives of size `>= 32` bytes (which must be a multiple of 16 bytes), the byte size is:
     $$\text{bytes} = 16 \times (2 + \text{factor}), \quad \text{factor} \in [0, 31]$$
     yielding `32, 48, 64, ..., 528` bytes (`256`..`4224` bits).

3. **Zero-Mantissa Special Codes (`code & 0x3F == 0`)**:
   When both `bit 5` and the 5-bit size field are zero, the four class prefixes encode dedicated
   primitives:

| Code | Constant | Display | Byte Size | Meaning |
| :---: | :--- | :---: | :---: | :--- |
| `0x00` | `Primitive::UNIT` | `()` | `0` | Zero-sized unit type `()`. |
| `0x40` | `Primitive::BYTE` | `Byte` | `1` | Raw non-arithmetic byte (distinct from `U8`). |
| `0x80` | `Primitive::RESERVED` | `Reserved` | `0` | Reserved marker code. |
| `0xC0` | `Primitive::F16B` | `F16b` | `2` | Brain floating-point (`bfloat16`), distinct from IEEE-754 `F16` (`0xC2`). |

### Semantic Distinction: `Byte` (`0x40`) vs `U8` (`0x01`)

Although both `Byte` and `U8` occupy 1 byte on the wire, strict types distinguish raw octets from
8-bit unsigned quantities:
- `[u8; N]` and `Confined<Vec<u8>, MIN, MAX>` (and other array/list collections) automatically
  register element type `Byte` (via `LibBuilder::register_array` and `LibBuilder::register_list`
  normalizing `Primitive::U8` to `Primitive::BYTE`), producing `[Byte ^ N]` (e.g.,
  `SemId = [Byte ^ 32]`) and `[Byte ^ min..max]` rather than arrays of arithmetic `U8` numbers.
- `Byte` is explicitly **prohibited** as a `Map` key (`LibBuilder::register_map` panics if key is
  `Byte`), forcing map keys to carry explicit numeric (`u8` -> `U8`) or newtype semantics.

### Built-In `Primitive` Constants

| Class | Constants (`Display` -> Hex Code -> Bytes) |
| :--- | :--- |
| **Special** | `UNIT` (`()` -> `0x00`, 0 B), `BYTE` (`Byte` -> `0x40`, 1 B), `RESERVED` (`Reserved` -> `0x80`, 0 B) |
| **Unsigned** | `U8` (`0x01`, 1 B), `U16` (`0x02`, 2 B), `U24` (`0x03`, 3 B), `U32` (`0x04`, 4 B), `U40` (`0x05`, 5 B), `U48` (`0x06`, 6 B), `U56` (`0x07`, 7 B), `U64` (`0x08`, 8 B), `U128` (`0x10`, 16 B), `U160` (`0x14`, 20 B), `U256` (`0x20`, 32 B), `U512` (`0x22`, 64 B), `U1024` (`0x26`, 128 B) |
| **Signed** | `I8` (`0x41`, 1 B), `I16` (`0x42`, 2 B), `I24` (`0x43`, 3 B), `I32` (`0x44`, 4 B), `I40` (`0x45`, 5 B), `I48` (`0x46`, 6 B), `I56` (`0x47`, 7 B), `I64` (`0x48`, 8 B), `I128` (`0x50`, 16 B), `I256` (`0x60`, 32 B), `I512` (`0x62`, 64 B), `I1024` (`0x66`, 128 B) |
| **NonZero** | `N8` (`0x81`, 1 B), `N16` (`0x82`, 2 B), `N24` (`0x83`, 3 B), `N32` (`0x84`, 4 B), `N48` (`0x86`, 6 B), `N64` (`0x88`, 8 B), `N128` (`0x90`, 16 B) |
| **Float** | `F16B` (`F16b` -> `0xC0`, 2 B), `F16` (`0xC2`, 2 B), `F32` (`0xC4`, 4 B), `F64` (`0xC8`, 8 B), `F80` (`0xCA`, 10 B), `F128` (`0xD0`, 16 B), `F256` (`0xE0`, 32 B). All other codes in `0xC0..=0xFF` satisfy `Primitive::is_float_reserved() == true`. |

---

## 3. `Sizing` & Confinement Bounds

Every variable-length collection (`Ty::List`, `Ty::Set`, `Ty::Map`) and string carries a
`Sizing` descriptor (`src/util.rs`):

```rust
pub struct Sizing {
    pub min: u64,
    pub max: u64, // invariant: min <= max
}
```

### Standard `Sizing` Constants & Wire Length Prefixes

In `strict_encoding`, the byte width of a collection's little-endian length prefix is determined
statically by `MAX_LEN`:

| `MAX_LEN` Upper Bound | `amplify::confined` Alias | `Sizing` Constant | Wire Length Prefix | Parseltongue Suffix (`min = 0`) |
| :--- | :--- | :--- | :---: | :--- |
| `255` (`u8::MAX`) | `Tiny*` (`TinyVec`, `TinyOrdSet`, `TinyOrdMap`, `TinyAscii`) | `Sizing::U8` / `U8_NONEMPTY` | 1 byte (`u8`) | `^ ..0xff` (`^ 1..0xff` if non-empty) |
| `65,535` (`u16::MAX`) | `Small*` (`SmallVec`, `SmallOrdSet`, `SmallOrdMap`, `SmallAscii`) | `Sizing::U16` / `U16_NONEMPTY` | 2 bytes (`u16` LE) | *(omitted)* (`^ 1..` if `min = 1`) |
| `16,777,215` (`U24MAX`) | `Medium*` (`MediumVec`, `MediumOrdSet`, `MediumOrdMap`, `MediumAscii`) | `Sizing::new(0, 0xFF_FFFF)` | 3 bytes (`u24` LE) | `^ ..0xffffff` |
| `4,294,967,295` (`u32::MAX`) | `Large*` (`LargeVec`, `LargeOrdSet`, `LargeOrdMap`, `LargeAscii`) | `Sizing::new(0, 0xFFFF_FFFF)` | 4 bytes (`u32` LE) | `^ ..0xffffffff` |
| `<= u64::MAX` | `Confined<C, MIN, MAX>` | `Sizing::new(MIN, MAX)` | 8 bytes (`u64` LE) when `> u32::MAX` | `^ <min>..0x<max>` (or `^ <len>` if `min == max`) |

### AST Structural Confinement Limits

The strict type system itself is confined so every schema artifact has provable bounds:

- **Identifiers** (`Ident`, `TypeName`, `FieldName`, `VariantName`, `LibName`, `SemVerIdent`):
  `1..=100` ASCII characters (`IDENT_MAX_LEN = 100`).
- **Fixed arrays** (`Ty::Array(Ref, u16)`): `1..=65,535` elements.
- **Product fields** (`NamedFields<Ref>`, `UnnamedFields<Ref>`): `1..=255` fields (`NonEmptyVec`).
- **Sum variants** (`EnumVariants`, `UnionVariants<Ref>`): `1..=255` variants in `EnumVariants` /
  `UnionVariants` AST wrappers (tags `0..=255` `u8`; Rust primitive enums support up to 256
  variants `0..=255`).
- **Type library** (`TypeLib`): `0..=255` `dependencies` (`TinyOrdSet`), `1..=65,535` `types`
  (`NonEmptyOrdMap<..., 65535>`), maximum serialized size `U24MAX` (16 MiB).
- **Type system** (`TypeSystem`): `0..=16,777,215` (`U24MAX`) linked `SemId` entries
  (`MediumOrdMap`), maximum serialized size `U24MAX` (16 MiB).

---

## 4. 25-Charset Restricted ASCII & Identifier Hierarchy

Rather than treating strings as opaque UTF-8 byte blobs, `strict_types` models restricted ASCII
strings at the schema level using `amplify`'s 25-charset `AsciiCharset` hierarchy exported in the
canonical `Std` library (`src/stl.rs`).

### Complete `Std` Library Type Inventory (33 Types)

1. **Boolean & Sub-Byte Unsigned Enums (8 types)**:
   - `Bool` (`false#0 | true#1`)
   - `U1` (`0..=1`), `U2` (`0..=3`), `U3` (`0..=7`), `U4` (`0..=15`), `U5` (`0..=31`),
     `U6` (`0..=63`), `U7` (`0..=127`)
2. **25 Restricted-ASCII Character Enums** (each variant's `u8` tag equals its ASCII byte value!):

| Category | `Std` Type Name | Allowed ASCII Characters | Variant Count |
| :--- | :--- | :--- | :---: |
| **Full / Printable** | `Ascii` (`AsciiChar` in Rust) | `0x00..=0x7F` (`nul`..`del`) | 128 |
| | `AsciiPrintable` | `0x20..=0x7E` (`' '`..`'~'`, no control chars) | 95 |
| **Alphabetic** | `Alpha` | `A-Z`, `a-z` | 52 |
| | `AlphaDot` | `.`, `A-Z`, `a-z` | 53 |
| | `AlphaDash` | `-`, `A-Z`, `a-z` | 53 |
| | `AlphaUnderscore` | `A-Z`, `_`, `a-z` | 53 |
| **Uppercase** | `AlphaUpper` | `A-Z` | 26 |
| | `AlphaUpperDot` | `.`, `A-Z` | 27 |
| | `AlphaUpperDash` | `-`, `A-Z` | 27 |
| | `AlphaUpperUnderscore` | `A-Z`, `_` | 27 |
| **Lowercase** | `AlphaLower` | `a-z` | 26 |
| | `AlphaLowerDot` | `.`, `a-z` | 27 |
| | `AlphaLowerDash` | `-`, `a-z` | 27 |
| | `AlphaLowerUnderscore` | `_`, `a-z` | 27 |
| **Numeric & Hex** | `Dec` | `0-9` | 10 |
| | `DecDot` | `.`, `0-9` | 11 |
| | `Hex` | `0-9`, `A-F`, `a-f` | 22 |
| | `HexUpper` | `0-9`, `A-F` | 16 |
| | `HexLower` | `0-9`, `a-f` | 16 |
| **Alphanumeric** | `AlphaNum` | `0-9`, `A-Z`, `a-z` | 62 |
| | `AlphaUpperNum` | `0-9`, `A-Z` | 36 |
| | `AlphaLowerNum` | `0-9`, `a-z` | 36 |
| | `AlphaNumDot` | `.`, `0-9`, `A-Z`, `a-z` | 63 |
| | `AlphaNumDash` | `-`, `0-9`, `A-Z`, `a-z` | 63 |
| | `AlphaNumUnderscore` | `0-9`, `A-Z`, `_`, `a-z` | 63 |

### Homogeneous vs. Heterogeneous ASCII String Layout (`register_ascii`)

Both heap-backed `ConfinedAscii<MIN, MAX, C1, Rest>` (`Confined<AsciiString<C1, Rest>, MIN, MAX>`)
and stack-backed `HeaplessAscii<CAP, C1, Rest>` (under `feature = "heapless"`) transpile via
`TypedWrite::register_ascii(first, rest, sizing)`:

- **Homogeneous charset (`C1 == Rest`)**: transpiles directly to a single list:
  ```text
  ConfinedAscii<1, 64, HexLower, HexLower>  -->  [Std.HexLower ^ 1..0x40]
  TinyAscii  (ConfinedAscii<0, 255, Ascii>) -->  [Std.Ascii ^ ..0xff]
  ```
- **Heterogeneous leading/continuation charsets (`C1 != Rest`, requires `MIN >= 1`)**: transpiles to
  a 2-element anonymous tuple pairing the first character with a `(MIN - 1)..(MAX - 1)` list of
  continuation characters:
  ```text
  ConfinedAscii<1, 64, AlphaUpper, AlphaNum>  -->  (Std.AlphaUpper, [Std.AlphaNum ^ ..0x3f])
  ```
  Note that on the wire, `ConfinedAscii` / `Ident` still encodes compactly as a single
  length-prefixed ASCII byte slice, while its schema accurately commits to the distinct
  first-character constraint! `TypeSystem::is_rstring` / `rstring_sizing` and `NestedCase::RStr`
  recognize this exact 2-tuple pattern and reconstruct the full `MIN..=MAX` length range.

### Schema Identifier Types (`src/ident.rs`)

All five identifier types are `Cow<'static, str>` wrappers bounded to `1..=100` characters
(`IDENT_MAX_LEN = 100`), supporting zero-allocation `const` construction via declarative macros:

| Type | Macro | Leading Charset (`C1`) | Continuation Charset (`Rest`, `..0x63` = `0..=99`) | Parseltongue Schema in `StrictTypes` |
| :--- | :---: | :--- | :--- | :--- |
| **`Ident`** | `ident!(...)` | `AlphaUnderscore` (`A-Z`, `a-z`, `_`) | `AlphaNumUnderscore` (`A-Z`, `a-z`, `0-9`, `_`) | `Std.AlphaUnderscore, [Std.AlphaNumUnderscore ^ ..0x63]` |
| **`TypeName`** | `tn!(...)` | `AlphaUpperUnderscore` (`A-Z`, `_`) | `AlphaNumUnderscore` | `Std.AlphaUpperUnderscore, [Std.AlphaNumUnderscore ^ ..0x63]` |
| **`LibName`** | `libname!(...)` | `AlphaUpperUnderscore` (`A-Z`, `_`) | `AlphaNumUnderscore` | `Std.AlphaUpperUnderscore, [Std.AlphaNumUnderscore ^ ..0x63]` |
| **`FieldName`** | `fname!(...)` | `AlphaLowerUnderscore` (`a-z`, `_`) | `AlphaNumUnderscore` | `Std.AlphaLowerUnderscore, [Std.AlphaNumUnderscore ^ ..0x63]` |
| **`VariantName`** | `vname!(...)` | `AlphaLowerUnderscore` (`a-z`, `_`) | `AlphaNumUnderscore` | `Std.AlphaLowerUnderscore, [Std.AlphaNumUnderscore ^ ..0x63]` |

- `TypeName`, `LibName`, `FieldName`, and `VariantName` are subtypes of `Ident` implementing
  `Into<Ident>`, `.to_ident()`, and `.into_ident()`.
- The single-underscore library name `"_"` (`LIB_EMBEDDED`) is reserved for unnamed/embedded Rust
  types (primitives, `Option<T>`, tuples, arrays, `Confined` collections, `PhantomData<T>`).

---

## 5. Parameterized GADT AST `Ty<Ref>` & Compilation Stages

### `Ty<Ref>` Variants & Wire Tags

The core schema AST `Ty<Ref: TypeRef>` (`src/ast/ty.rs`) is parameterized over how child types are
referenced:

| Wire Tag | `Cls` Discriminant | `Ty<Ref>` Variant | Parseltongue Notation | Description |
| :---: | :---: | :--- | :--- | :--- |
| `0` | `Cls::Primitive = 0` | `Ty::Primitive(Primitive)` | `()`, `Byte`, `U8`..`U1024`, `I8`..`I1024`, `N8`..`N128`, `F16b`..`F256` | Fixed-width scalar primitive. |
| `1` | `Cls::Unicode = 1` | `Ty::UnicodeChar` | `Unicode` | Variable-length UTF-8 scalar (`char`); `Confined<String, MIN, MAX>` is `Ty::List(UnicodeChar, sizing)`. |
| *(reserved `2`)* | `Cls::AsciiStr = 2` | *(projected class)* | &mdash; | Reserved in `Cls` for restricted ASCII strings; `Ty<Ref>` intentionally skips tag `2` and uses `#[strict_type(tags = custom)]`. |
| `3` | `Cls::Enum = 3` | `Ty::Enum(EnumVariants)` | `a \| b \| c#5` | Tag-only sum type (`NonEmptyOrdSet<Variant, 255>`). |
| `4` | `Cls::Union = 4` | `Ty::Union(UnionVariants<Ref>)` | `none () \| some T` (or `T?` for `Option`) | Payload-carrying sum type (`NonEmptyOrdMap<Variant, Ref, 255>`). |
| `5` | `Cls::Tuple = 6`* | `Ty::Tuple(UnnamedFields<Ref>)` | `A, B, C` | Positional product type (`NonEmptyVec<Ref, 255>`); 1-element tuple is a **newtype** (`is_newtype()`). |
| `6` | `Cls::Struct = 5`* | `Ty::Struct(NamedFields<Ref>)` | `x U32, y U32` | Named-field product type (`NonEmptyVec<Field<Ref>, 255>`). |
| `7` | `Cls::Array = 7` | `Ty::Array(Ref, u16)` | `[T ^ 32]` | Fixed-length array (`1..=65535`). |
| `8` | `Cls::List = 8` | `Ty::List(Ref, Sizing)` | `[T ^ min..max]` | Variable-length sequence (`Vec`, `VecDeque`, `heapless::Vec`, `String`, homogeneous `ConfinedAscii`). |
| `9` | `Cls::Set = 9` | `Ty::Set(Ref, Sizing)` | `{T ^ min..max}` | Uniqueness-enforced ordered set (`BTreeSet`). |
| `10` | `Cls::Map = 10` | `Ty::Map(Ref, Ref, Sizing)` | `{K -> ^ min..max V}` | Ordered key-value map (`BTreeMap`). |

*\*Note: `Ty` custom wire tags assign `Tuple = 5` and `Struct = 6`, whereas `Cls` `#[repr(u8)]`
discriminants are `Struct = 5` and `Tuple = 6` — `SemCommit` commits to `self.cls() as u8`, while
`StrictEncode` on `Ty<Ref>` uses the custom variant tags above.*

### AST Path Navigation (`Path` & `Step`)

Any inline `Ty<Ref>` subtree (where `Ref::as_ty()` returns `Some(&Ty<Ref>)`, such as
`TranspileRef::Embedded`) can be queried structurally via `Ty::at_path(&Path)` using `Step`
elements:
- `.field` (`Step::NamedField(FieldName)`)
- `.0` (`Step::UnnamedField(u8)` — tuple index, struct positional index, or union variant tag)
- `.variant` (`Step::Variant(VariantName)`)
- `#` (`Step::Index` — array item), `[]` (`Step::List`), `{}` (`Step::Set`),
  `[key]` (`Step::MapKey`), `[value]` (`Step::MapValue`).

### `TypeRef` Parameter Stages & the 3-Level Inline Nesting Bound

`Translate` (`src/ast/translate.rs`) transforms `Ty<FromRef>` -> `Ty<ToRef>` across four distinct
`TypeRef` representations:

```text
  Stage 1: SymbolicLib                 Ty<TranspileRef>
                                         │
                        SymbolicLib::compile()  <──>  TypeLib::to_symbolic()
                                         ▼
  Stage 2: TypeLib                     Ty<LibRef>
                                         ├─ Named(SemId)
                                         ├─ Extern(ExternRef { lib_id, sem_id })
                                         └─ Inline(Ty<InlineRef>)          [depth 1]
                                              └─ Inline(Ty<InlineRef1>)    [depth 2]
                                                   └─ Inline(Ty<InlineRef2>) [depth 3]
                                                        ├─ Named(SemId)
                                                        └─ Extern(ExternRef) (NO Inline!)
                                         │
                        SystemBuilder::import() + finalize()
                                         ▼
  Stage 3: TypeSystem / SymbolicSys    Ty<SemId>
                                         │
                        Translate<TypeSymbol> with &SymbolicSys
                                         ▼
  Stage 4: Symbolic Rendering          Ty<TypeSymbol>  ({ id: SemId, fqn: Option<TypeFqn> })
```

#### Why `LibRef -> InlineRef -> InlineRef1 -> InlineRef2` Is Bounded to 3 Inline Levels

1. **Self-describability without recursive types**: Strict types forbid recursive data definitions,
   yet `StrictTypes` must describe `TypeLib` inside [`stl/StrictTypes@0.1.0.sty`](../stl/StrictTypes@0.1.0.sty)!
   Because `TranspileRef` uses heap-recursive `Box<Ty<TranspileRef>>`, `SymbolicLib` cannot appear
   inside a non-recursive strict schema, whereas `TypeLib` unrolls inline anonymous nesting into
   four non-recursive types (`TyLibRef`, `TyInlineRef`, `TyInlineRef1`, `TyInlineRef2`), allowing
   `StrictTypes` to reflect on `TypeLib` completely!
2. **Bounded stack & readability**: Anonymous inline nesting deeper than 3 levels (for example,
   `Option<Confined<Vec<Confined<BTreeMap<u8, [u8; 4]>, 0, 8>>, 0, 8>>` inside a struct field)
   returns `CompileError::NestedInline(top_type, path, inner_cls)`. Naming an intermediate type
   turns an `Inline` step into a `Named(SemId)` step, resetting the inline depth counter to 0.

---

## 6. Tagged-SHA256 Merkle Commitments & Baid64 Mnemonics

Every type, library, and type system is uniquely identified by a 256-bit domain-separated SHA-256
commitment formatted with [Baid64](https://crates.io/crates/baid64) (chunked Base64 URL-safe
alphabet with a human-verifiable 3-word mnemonic suffix).

### Tagged Hash Construction & Precomputed Midstates

Following BIP-340 / UBIDECO tagged hashing, each commitment domain uses a 32-byte ASCII URN tag
$T$ and initializes SHA-256 with the 64-byte single-block prefix $\text{SHA256}(T) \parallel
\text{SHA256}(T)$ (stored as a `const` precomputed midstate array so hashing starts after the first
compression block with zero runtime overhead):

$$\text{TaggedHash}_T(M) = \text{SHA256}\big(\text{SHA256}(T) \parallel \text{SHA256}(T) \parallel M\big)$$

| Identifier | Domain Tag (`[u8; 32]`) | Baid64 HRI | Example String Format | URN Wrapper (`Urn`) |
| :--- | :--- | :---: | :--- | :--- |
| **`SemId`** | `b"urn:ubideco:strict-types:typ:v01"` (`SEM_ID_TAG`) | `semid` | `semid:76lYcho9-M1QGs2j-DdfWoHk-CWDMrjn-~vyv4Ym-6mDnV2ng#logic-absorb-hilton` | `urn:sten:id:<semid>` |
| **`TypeLibId`** | `b"urn:ubideco:strict-types:lib:v01"` (`LIB_ID_TAG`) | `stl` | `stl:nHpjvt~5-d1OjSeE-JHjMs_3-fDP5oss-r0v5Tin-hiReMJk#giraffe-robert-snake` | `urn:sten:lib:<libid>` |
| **`TypeSysId`** | `b"urn:ubideco:strict-types:sys:v01"` (`TYPESYS_ID_TAG`) | `sts` | `sts:...#word1-word2-word3` | &mdash; |

### Exact `SemCommit` Byte Layouts

#### 1. Semantic Type ID (`SemId` — `src/ast/id.rs`)

- **Named type** (`ty.sem_id_named(name)`):
  1. `[name.len() as u8]` followed by `name.as_bytes()`.
  2. `[ty.cls() as u8]`.
  3. Type body payload (below).
- **Unnamed / inline type** (`ty.sem_id_unnamed()`):
  - **1-tuple unwrapping rule**: if `ty` is an unnamed 1-element `Ty::Tuple` whose single element
    is inline (`as_wrapped_ty()`), `sem_id_unnamed()` unwraps it recursively so anonymous 1-tuples
    do not alter the inner type's `SemId`.
  - Otherwise, omits the `TypeName` prefix and hashes `[ty.cls() as u8]` followed by the type body:
    - `Ty::Primitive(p)`: `[p.into_code()]` (1 byte). Note `SemId::UNIT`, `SemId::BYTE`,
      `SemId::U8`, and `SemId::UNICODE` are precomputed constants!
    - `Ty::UnicodeChar`: *(empty body — `Cls::Unicode` byte alone commits to it)*.
    - `Ty::Enum(variants)`: for each `v` in `Variant`-sorted order (`(v.tag, &v.name)`):
      `[v.name.len() as u8] || v.name.as_bytes() || [v.tag]`.
    - `Ty::Union(variants)`: for each `(v, sub_ref)` in `Variant`-sorted order:
      `[v.name.len() as u8] || v.name.as_bytes() || [v.tag] || sub_sem_id (32 B)`.
    - `Ty::Tuple(fields)`: for each positional `sub_ref`: `sub_sem_id (32 B)`.
    - `Ty::Struct(fields)`: for each positional `field`:
      `[field.name.len() as u8] || field.name.as_bytes() || field_sem_id (32 B)`.
    - `Ty::Array(sub_ref, len)`: `sub_sem_id (32 B) || len.to_le_bytes() (2 B)`.
    - `Ty::List(sub_ref, sizing)` / `Ty::Set(sub_ref, sizing)`:
      `sub_sem_id (32 B) || sizing.min.to_le_bytes() (8 B) || sizing.max.to_le_bytes() (8 B)`.
    - `Ty::Map(key_ref, val_ref, sizing)`:
      `key_sem_id (32 B) || val_sem_id (32 B) || sizing.min.to_le_bytes() (8 B) || sizing.max.to_le_bytes() (8 B)`.

Notice that **external library names and `TypeLibId`s do NOT enter `SemId`** (`ExternRef` and
`SymbolRef` commit solely to `self.sem_id`)! Moving an identical type definition between libraries
preserves its `SemId` if its `TypeName` and structure are unchanged, while changing any field name,
variant name, tag, `Sizing` bound, or `TypeName` changes the Merkle root.

#### 2. Type Library ID (`TypeLibId` — `src/typelib/id.rs`)

1. `[lib.name.len() as u8] || lib.name.as_bytes()`
2. `[lib.dependencies.len() as u8]` followed by `dep.id (32 B)` for each dependency in `BTreeSet`
   order (`(dep.id, dep.name)`).
3. `(lib.types.len() as u16).to_le_bytes() (2 B)` followed by `ty.sem_id_named(name) (32 B)` for
   each `(name, ty)` in lexicographical `TypeName` order.

#### 3. Type System ID (`TypeSysId` — `src/typesys/id.rs`)

1. `sys.len_u24().to_le_bytes() (3 B)`
2. Every `sem_id (32 B)` in ascending 32-byte `SemId` order across the `TypeSystem` map.

Because `TypeSystem` is a content-addressed set of `(SemId, Ty<SemId>)` pairs where each `SemId`
already commits to its `Ty<SemId>`, committing to the sorted list of `SemId` keys uniquely commits
to the entire `TypeSystem`!

---

## 7. Vesper Structural Memory Layout Representation

While `.sty` (Parseltongue) expresses modular library schemas with cross-references,
**Vesper** (`src/layout/vesper.rs`, behind `feature = "vesper"`) renders a single root type's
**unrolled structural wire/memory tree** for human auditing, hardware wallet displays, and formal
layout comparison.

### Projection Pipeline

1. **`TypeTree<'sys>` & `TypeTreeIter<'sys>` (`src/typesys/iter.rs`)**:
   Performs a pre-order depth-first traversal of `SymbolicSys` starting at a root `SemId`, emitting
   flat `TypeInfo` records:
   ```rust
   pub struct TypeInfo {
       pub depth: u32,
       pub ty: Ty<SemId>,
       pub fqn: Option<TypeFqn>,
       pub item: Option<ItemCase>,
       pub nested: TinyVec<NestedCase>,
   }
   ```
   During traversal, `TypeTreeIter` **folds** wrapper idioms into `nested: TinyVec<NestedCase>`
   instead of emitting noisy intermediate tree levels:
   - `NestedCase::NewType(Option<TypeFqn>)`: unwraps 1-element `Ty::Tuple` newtypes without
     incrementing `depth`, preserving the outer field/variant `ItemCase` and recording `alias <Name>`
     (or `wrapped` if unnamed).
   - `NestedCase::Option`: unwraps `none () | some T` unions directly onto `T` with the `option`
     attribute.
   - `NestedCase::ByteStr`: collapses `Ty::List(Byte, sizing)` into leaf predicate `bytes`.
   - `NestedCase::UniStr`: collapses `Ty::List(UnicodeChar, sizing)` into leaf predicate `str`.
   - `NestedCase::AsciiStr(Option<TypeFqn>)`: collapses homogeneous `Ty::List(CharEnum, sizing)`
     into leaf predicate `ascii` with `charset <CharEnum>`.
   - `NestedCase::RStr(Option<TypeFqn>, Option<TypeFqn>, Sizing)`: collapses heterogeneous
     2-tuples `(FirstCharEnum, [RestCharEnum ^ (min-1)..(max-1)])` into leaf predicate `ascii` with
     `first <First>, rest <Rest>, len <min>..<max>`.
   - **Cycle safety**: if an untrusted `SymbolicSys` contains a cycle (`ancestor == self.sem_id`),
     `TypeTreeIter` emits the leaf node at the current depth and halts recursion along that branch.

2. **`MemoryLayout` (`src/layout/memory.rs`)**:
   Stores the sequence of `TypeInfo` nodes in a `LargeVec<TypeInfo>` (`StrictEncode`-serializable
   and included in `StrictTypes` STL!). `MemoryLayout::to_vesper()` reconstructs the hierarchical
   tree from each item's `depth`.

3. **`TypeVesper` (`TExpr<Pred>` — `src/layout/vesper.rs`)**:
   Each node in Vesper is a `TExpr<Pred>` formatted as:
   ```text
   <indent><predicate> <subject>: <attr_1>, <attr_2>, ... -- <optional comment>
   ```
   - **Predicates (`Pred`)**: `field` (primitives), `tuple`, `struct`, `enum`, `union`, `char`
     (ASCII enum), `str` (UTF-8), `ascii` (restricted ASCII string), `bytes` (byte array or byte
     list), `array`, `list`, `set`, `map`.
   - **Subjects**:
     - Named struct field -> `<fieldName>` (with `<TypeName>` as first attribute if named).
     - Unnamed tuple element -> `_0`, `_1`, ... (when anonymous) or `<TypeName>` (when named).
     - Union variant -> `<variantName>` (with `tag <u8>` attribute preserving sparse tags).
     - Anonymous collection items -> `element` (for `list`/`set`), `key` and `value` (for `map`).
   - **`LenRange` Formatting**:
     - Bounds `< 16` format in decimal (`0..8`, `1..8`); bounds `>= 16` format in uppercase hex
       with `.h` suffix (`=FF.h`, `10.h..=64.h`).
     - Exact power-of-two maxima `2^16 - 1`, `2^24 - 1`, `2^32 - 1`, `2^40 - 1`, `2^48 - 1`,
       `2^56 - 1`, `2^64 - 1` format cleanly as `<2^16`, `<2^24`, `<2^32`, `<2^40`, `<2^48`,
       `<2^56`, `<2^64`.
