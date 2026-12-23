# End-to-End Workflows in `strict_types`

This guide walks through the complete lifecycle of strict type schemas in `strict_types` v3.0:
defining Rust data structures, transpiling and compiling dependency-tracked type libraries,
exporting `.sty` / `.stl` / `.sta` artifacts, linking self-contained type systems, extracting
minimal type subsets, validating untrusted schemas, and generating Vesper structural memory
layouts.

For bit-level encodings, AST invariants, and Merkle commitment formulas, see
[Architecture Reference](architecture.md). For all procedural macro attributes and generic bound
rules, see [Procedural Derive Reference](derive.md).

---

## 1. Compilation & Linking Pipeline

Every strict type progresses from Rust type introspection through symbolic resolution, library
compilation, cross-library linking, and structural layout projection:

```mermaid
flowchart TD
    Rust["Rust Types<br/>(StrictType + StrictDumb)"] -->|transpile| LB["LibBuilder"]
    LB -->|compile_symbols| SL["SymbolicLib<br/>Ty&lt;TranspileRef&gt;"]
    SL -->|serialize / Display| STY[".sty Source<br/>(@mnemonic)"]
    SL -->|compile| TL["TypeLib<br/>Ty&lt;LibRef&gt; + TypeLibId"]
    TL -->|to_symbolic| SL
    TL -->|StrictSerialize| STL[".stl Binary"]
    TL -->|AsciiArmor| STA[".sta Base85 Armor"]
    TL -->|import| SB["SystemBuilder"]
    Deps["Dependency TypeLibs<br/>(e.g. Std, StrictTypes)"] -->|to_dependency_types| LB
    Deps -->|import| SB
    SB -->|finalize| SS["SymbolicSys<br/>Symbols + TypeSystem"]
    SS -->|into_type_system / as_types| TS["TypeSystem<br/>Map&lt;SemId, Ty&lt;SemId&gt;&gt; + TypeSysId"]
    TS -->|extract| SubTS["Minimal TypeSystem<br/>(Transitive Closure)"]
    SS -->|type_tree| TT["TypeTree"]
    TT -->|to_layout| ML["MemoryLayout<br/>LargeVec&lt;TypeInfo&gt;"]
    ML -->|to_vesper| TV["TypeVesper<br/>(.vesper Spec)"]
    TS -.->|strict_value| SV["strict_value<br/>(typify / binary reification)"]
```

### Pipeline Stages at a Glance

| Stage | Primary Type | AST Reference (`Ref`) | Role |
| :--- | :--- | :--- | :--- |
| **1. Rust reflection** | `T: StrictType + StrictDumb` | &mdash; | Emits structural schema calls into a `TypedWrite` builder via a dummy instance. |
| **2. Library builder** | `LibBuilder` | `TranspileRef` | Collects local named types and verifies external dependency types against known libraries. |
| **3. Symbolic library** | `SymbolicLib` | `TranspileRef` | Human-readable library AST preserving local `TypeName`s and `SymbolRef`s; formats as `.sty` with `@mnemonic(...)`. |
| **4. Compiled library** | `TypeLib` | `LibRef` (`InlineRef`..`InlineRef2`) | Cycle-checked, 3-level inline-bounded library committed by `TypeLibId` (`stl:...`); serializes to `.stl` and `.sta`. |
| **5. System builder** | `SystemBuilder` | `SemId` | Links multiple `TypeLib`s, flattens inline anonymous types into content-addressed `SemId` entries, and checks completeness. |
| **6. Symbolic system** | `SymbolicSys` | `SemId` + `Symbols` | Self-contained `TypeSystem` paired with bidirectional `TypeFqn <-> SemId` symbol tables; committed by `TypeSysId` (`sts:...`). |
| **7. Compact system** | `TypeSystem` | `SemId` | Pure `MediumOrdMap<SemId, Ty<SemId>>` suitable for wire transmission, contract state commitments, and `extract` subsetting. |
| **8. Layout & Vesper** | `TypeTree -> MemoryLayout -> TypeVesper` | `SemId` -> `TExpr<Pred>` | Flattens a root type into depth-annotated `TypeInfo` records and renders declarative Vesper memory layout trees. |

---

## 2. Transpiling & Compiling a Library with Dependencies

Suppose we are building a `Ledger` type library whose types use restricted ASCII charsets from the
canonical `Std` library (`AlphaUpper`, `AlphaUpperNum`, `ConfinedAscii`) as well as confined
collections from `amplify::confined`.

### Defining the Rust Types

```rust
use amplify::confined::TinyVec;
use strict_types::stl::{AlphaUpper, AlphaUpperNum, ConfinedAscii, std_stl};
use strict_types::{
    CompileError, LibBuilder, StrictDecode, StrictDeserialize, StrictDumb, StrictEncode,
    StrictSerialize, StrictType, TranspileError, TypeLib, tn,
};

pub const LIB_NAME_LEDGER: &str = "Ledger";

/// Asset ticker: 3..=8 characters, starting with `A-Z` followed by `A-Z0-9`.
#[derive(Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(
    lib = LIB_NAME_LEDGER,
    dumb = Self(ConfinedAscii::try_from_str("BTC").unwrap())
)]
pub struct Ticker(pub ConfinedAscii<3, 8, AlphaUpper, AlphaUpperNum>);

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = LIB_NAME_LEDGER, tags = repr, into_u8, try_from_u8)]
#[repr(u8)]
pub enum Side {
    #[strict_type(dumb)]
    Bid = 0,
    Ask = 1,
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
#[strict_type(lib = LIB_NAME_LEDGER, tags = custom, max_len = 4096)]
pub enum OrderEvent {
    #[strict_type(tag = 0x01, dumb)]
    Heartbeat,

    #[strict_type(tag = 0x10)]
    Place {
        ticker: Ticker,
        side: Side,
        quantity: u64,
        /// Up to 255 note bytes (`[Byte ^ ..0xff]`).
        memo: TinyVec<u8>,
    },
}
```

### Building `SymbolicLib` and `TypeLib`

Pass every external `TypeLib` that your types reference into `LibBuilder::with` using
`TypeLib::to_dependency_types()`. Transpiling a root type (`OrderEvent`) automatically discovers
and registers all transitively referenced local types (`Ticker`, `Side`) and external types
(`Std.AlphaUpper`, `Std.AlphaUpperNum`):

```rust
pub fn ledger_stl() -> Result<TypeLib, CompileError> {
    let std = std_stl();

    // Step 1: Transpile Rust types into a SymbolicLib
    let sym = LibBuilder::with(LIB_NAME_LEDGER, [std.to_dependency_types()])
        .transpile::<OrderEvent>()
        .compile_symbols()?;

    // Optional: inspect pre-compilation semantic IDs or human-readable .sty source
    let ids = sym.type_ids();
    assert!(ids.contains_key(&tn!("OrderEvent")));
    assert!(ids.contains_key(&tn!("Ticker")));
    assert!(ids.contains_key(&tn!("Side")));

    // Step 2: Compile SymbolicLib -> TypeLib (cycle-checked, 3-level inline bounded)
    let lib = sym.compile()?;
    println!("Compiled {} with id {}", lib.name, lib.id());
    Ok(lib)
}
```

If you do not need the intermediate `SymbolicLib`, call `.compile()` directly on `LibBuilder`:

```rust
let lib = LibBuilder::with(LIB_NAME_LEDGER, [std_stl().to_dependency_types()])
    .transpile::<OrderEvent>()
    .compile()?;
```

Conversely, any compiled `TypeLib` can be disassembled back into a `SymbolicLib` via
`lib.to_symbolic()?`.

### Guarantees Enforced During Compilation

- **Dependency verification** (`TranspileError::UnknownLib`,
  `TranspileError::DependencyMissesType`): every external library referenced by `STRICT_LIB_NAME`
  must be registered in `LibBuilder::with`, and the exact `SemId` produced by the Rust type must
  exist in that dependency's exported type set. Unused dependencies passed to `LibBuilder::with`
  are automatically pruned.
- **Complete local references** (`CompileError::UnknownType`): every `TranspileRef::Named`
  reference (including references nested inside `TranspileRef::Embedded` collections/tuples) must
  resolve to a type in the library.
- **Cycle rejection** (`CompileError::CyclicType`): strict types have finite, bounded size; direct
  or mutual recursion (`A -> B -> A`) is deterministically rejected without hanging.
- **3-level inline nesting bound** (`CompileError::NestedInline`): anonymous inline types nested
  deeper than `LibRef -> InlineRef -> InlineRef1 -> InlineRef2` are rejected with the exact field
  path; promote deeply nested anonymous containers to named newtypes/structs to flatten them.

---

## 3. Exporting & Loading `.sty`, `.stl`, and `.sta` Artifacts

`strict_types` supports three standard library formats via `StlFormat`:

| Format | Variant | Extension | Feature | Description |
| :--- | :--- | :---: | :---: | :--- |
| **Parseltongue source** | `StlFormat::Source` | `.sty` | `std` | Human-readable schema with header block, `@context`, `import ... use ...#mnemonic`, and `@mnemonic(...)` annotations per type. |
| **Strict binary** | `StlFormat::Binary` | `.stl` | `std` *(file)* / core *(memory)* | Compact deterministic wire encoding of `TypeLib` (bounded by `U24MAX` = 16 MiB). |
| **ASCII armor** | `StlFormat::Armored` | `.sta` | `armor` | Base85-encoded `TypeLib` wrapped in `-----BEGIN STRICT TYPE LIB-----` headers with `Id:`, `Name:`, `Dependencies:`, and `Check-SHA256:`. |

### Exporting to Files or `stdout` (requires `feature = "std"`)

```rust
use std::path::Path;
use strict_types::{StlFormat, TypeLib};

fn export_artifacts(lib: &TypeLib, out_dir: &Path) -> std::io::Result<()> {
    const HEADER: &str = "\n  Description: Ledger order book types\n  License: Apache-2.0";

    // Writes `<out_dir>/Ledger@0.1.0.sty` (pass `None::<&Path>` to write to stdout)
    lib.serialize(StlFormat::Source, Some(out_dir), "0.1.0", Some(HEADER))?;

    // Writes `<out_dir>/Ledger@0.1.0.stl`
    lib.serialize(StlFormat::Binary, Some(out_dir), "0.1.0", None)?;

    // Writes `<out_dir>/Ledger@0.1.0.sta` (when `feature = "armor"` is enabled)
    #[cfg(feature = "armor")]
    lib.serialize(StlFormat::Armored, Some(out_dir), "0.1.0", None)?;

    Ok(())
}
```

### In-Memory Binary & Armored Roundtrips (`no_std` + `alloc` compatible)

```rust
use strict_types::{StrictDeserialize, StrictSerialize, TypeLib};

fn roundtrip_typelib(lib: &TypeLib) -> Result<(), Box<dyn core::error::Error>> {
    // Binary `.stl` bytes in memory (works in `#![no_std]` + `alloc`)
    let raw_bytes = lib.to_strict_serialized()?;
    let decoded = TypeLib::from_strict_serialized(raw_bytes)?;
    assert_eq!(&decoded, lib);

    // Base85 ASCII-armored `.sta` string (requires `feature = "armor"`)
    #[cfg(feature = "armor")]
    {
        use strict_types::armor::AsciiArmor;

        let armored: String = lib.to_ascii_armored_string();
        // Verifies both Check-SHA256 and that `Id:` header matches `decoded_sta.id()`!
        let decoded_sta = TypeLib::from_ascii_armored_str(&armored)?;
        assert_eq!(&decoded_sta, lib);
    }

    Ok(())
}
```

When `StrictArmor` parses an armored `TypeLib`, `SymbolicSys`, or `TypeSystem`, it validates:
1. The Base85 payload and `Check-SHA256` footer (`StrictArmorError::Armor`).
2. Presence and uniqueness of the `Id:` header (`MissedId`, `MultipleIds`, `InvalidId`).
3. Cryptographic equality between the `Id:` header and the recomputed `TypeLibId` / `TypeSysId` of
   the decoded structure (`StrictArmorError::MismatchedId`).

---

## 4. Linking a Self-Contained `SymbolicSys` and `TypeSystem`

A `TypeLib` references external types via `(TypeLibId, SemId)` pairs (`ExternRef`). To analyze a
type across library boundaries, validate values in `strict_value`, or compute memory layouts, link
the root library and all of its transitive dependencies using `SystemBuilder`:

```rust
use strict_types::stl::std_stl;
use strict_types::{SemId, SymbolicSys, SystemBuilder, TypeLib, TypeSystem};

fn build_system(ledger_lib: TypeLib) -> SymbolicSys {
    // Import order does not matter; duplicate imports of the exact same TypeLib are idempotent,
    // while conflicting libraries sharing a LibName or TypeLibId return DuplicatedDependency.
    SystemBuilder::new()
        .import(ledger_lib)
        .expect("valid Ledger library")
        .import(std_stl())
        .expect("valid Std library")
        .finalize()
        .unwrap_or_else(|errors| {
            for err in &errors {
                eprintln!("link error: {err}");
            }
            panic!("incomplete type system");
        })
}

fn inspect_system(sys: &SymbolicSys) {
    // Cryptographic commitment to the entire linked type set (`sts:...#mnemonic`)
    println!("TypeSysId: {}", sys.id());

    // Resolve fully qualified name (`LibName.TypeName`) -> `SemId`
    let event_id: SemId = *sys
        .resolve("Ledger.OrderEvent")
        .expect("OrderEvent present");

    // Reverse lookup `SemId` -> `Option<&TypeFqn>`
    assert_eq!(sys.lookup(event_id).unwrap().to_string(), "Ledger.OrderEvent");

    // Fetch `Ty<SemId>` by either `"LibName.TypeName"` or `SemId` (`impl Into<TypeSpec>`)
    let event_ty = sys.get("Ledger.OrderEvent").unwrap();
    assert_eq!(sys.get(event_id), Some(event_ty));
}
```

During `SystemBuilder::import` and `finalize()`:
- Every top-level named `Ty<LibRef>` and every nested inline `Ty<InlineRef*>` is translated into a
  flat `Ty<SemId>` entry keyed by its `SemId` (`sem_id_named` for named types, `sem_id_unnamed` for
  anonymous inline types).
- `finalize()` ensures `pending_deps` is empty (`typesys::Error::AbsentImport`) and that every
  inner `SemId` referenced by any type exists in the map (`typesys::Error::InnerTypeAbsent`).

To strip debug/symbol tables (`Symbols`) and retain only the compact content-addressed type graph:

```rust
let compact: TypeSystem = sys.into_type_system();
```

---

## 5. Extracting Minimal Type Subsets (`TypeSystem::extract`)

A linked `TypeSystem` often contains dozens of types from `Std` or application libraries that a
specific protocol message or smart-contract state transition never touches. `TypeSystem::extract`
computes the exact transitive closure of `SemId`s reachable from one or more root `SemId`s:

```rust
use strict_types::{SymbolicSys, TypeSystem};

fn extract_ticker_subset(sys: &SymbolicSys) -> TypeSystem {
    let ticker_id = *sys.resolve("Ledger.Ticker").unwrap();
    let full_ts: &TypeSystem = sys.as_types();

    // Extracts ONLY `Ledger.Ticker`, `Std.AlphaUpper`, `Std.AlphaUpperNum`, and the
    // anonymous `[Std.AlphaUpperNum ^ 2..0x7]` continuation list!
    let minimal: TypeSystem = full_ts
        .extract([ticker_id])
        .expect("ticker_id and all transitive subtypes exist");

    assert!(minimal.count_types() < full_ts.count_types());
    assert!(minimal.get(ticker_id).is_some());
    assert!(minimal.validate().is_ok());
    minimal
}
```

`minimal` is a standalone, self-contained `TypeSystem` with its own deterministic `minimal.id()`
(`TypeSysId`), ready to be serialized (`minimal.to_strict_serialized()`) or armored (`.sta`) and
embedded into contracts or wire handshakes.

---

## 6. Validating Untrusted Schemas

When deserializing `TypeLib`, `TypeSystem`, or `SymbolicSys` payloads from untrusted network peers
or external files, validation occurs in two layers:

### Layer 1: Automatic Structural Validation on Decode

Both `StrictDecode` (`.stl` / wire bytes) and `serde::Deserialize` (JSON / YAML / CBOR) enforce
local AST invariants automatically before returning an instance:

- Identifier lengths (`1..=100`) and restricted-ASCII charsets (`TypeName`, `FieldName`,
  `VariantName`, `LibName`).
- Confinement bounds (`NonEmptyVec`, `NonEmptyOrdSet`, `NonEmptyOrdMap`, `MediumOrdMap`, `U24MAX`
  stream bound).
- Uniqueness of struct field names (`NamedFields`), enum variant names and tags (`EnumVariants`),
  and union variant names and tags (`UnionVariants`).
- ASCII-armor checksum and `Id:` commitment matching (`from_ascii_armored_str`).

### Layer 2: Graph Completeness & Symbol Integrity (`validate`)

Decoding a `TypeSystem` or `SymbolicSys` from raw bytes or JSON does **not** automatically reject
dangling `SemId` pointers (a `Ty<SemId>` referencing a `SemId` absent from the map) or duplicate
`TypeFqn` mappings in `Symbols`. Always call `.validate()` on untrusted type systems before
traversing them:

```rust
use strict_types::{StrictDeserialize, SymbolicSys, TypeSystem};

fn accept_untrusted_system(raw_bytes: &[u8]) -> Result<TypeSystem, String> {
    let ts = TypeSystem::from_strict_serialized_slice(raw_bytes)
        .map_err(|e| format!("wire decode failed: {e}"))?;

    // Verifies every inner SemId referenced by every Ty<SemId> is present in `ts`
    ts.validate().map_err(|errs| {
        errs.into_iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ")
    })?;

    Ok(ts)
}

fn accept_untrusted_symbolic_sys(raw_bytes: &[u8]) -> Result<SymbolicSys, String> {
    let sys = SymbolicSys::from_strict_serialized_slice(raw_bytes)
        .map_err(|e| format!("wire decode failed: {e}"))?;

    // Verifies `TypeSystem::validate()` PLUS:
    // - every `TypeSymbol` points to a `SemId` present in `sys.as_types()`
    // - no two `TypeSymbol` entries claim the same `TypeFqn`
    sys.validate().map_err(|errs| {
        errs.into_iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ")
    })?;

    Ok(sys)
}
```

Similarly, for an untrusted `SymbolicLib`, calling `sym_lib.compile()` validates all local type
references, external library bindings, cycle freedom (`CompileError::CyclicType`), and the 3-level
inline nesting bound. Note that `TypeTreeIter` also includes an ancestor `SemId` cycle guard so
layout inspection terminates safely even if invoked on an unvalidated cyclic `SymbolicSys`.

---

## 7. Generating Vesper Structural Memory Layouts

With `feature = "vesper"` enabled, `SymbolicSys` can project any type into a declarative
[Vesper](https://vesper-lang.org) structural memory layout tree (`TypeTree -> MemoryLayout ->
TypeVesper`):

```rust
#[cfg(feature = "vesper")]
fn render_vesper(sys: &strict_types::SymbolicSys) {
    use strict_types::layout::MemoryLayout;
    use strict_types::layout::vesper::TypeVesper;

    // 1. Obtain a TypeTree view rooted at `"Ledger.OrderEvent"` (or a `SemId`)
    let tree = sys
        .type_tree("Ledger.OrderEvent")
        .expect("OrderEvent exists in SymbolicSys");

    // 2. Materialize the flat depth-annotated MemoryLayout (`StrictEncode`-serializable!)
    let layout: MemoryLayout = tree.to_layout();

    // 3. Convert into structured `TypeVesper` (`TExpr<Pred>`) AST or format directly
    let vesper: TypeVesper = layout.to_vesper();
    assert_eq!(tree.to_string(), vesper.display().to_string());

    println!("Ledger vesper lexicon=types\n\n{tree}");
}
```

For the `OrderEvent` type defined in Section 2, `{tree}` renders:

```text
union OrderEvent
  field heartbeat: Unit, tag 1
  struct place: tag 16
    ascii ticker: alias Ticker, first AlphaUpper, rest AlphaUpperNum, len 3..8
    enum side: Side, bid 0, ask 1
    field quantity: U64
    bytes memo: len 0..=FF.h
```

Notice how `TypeTree` and Vesper automatically fold high-level structural idioms into concise
attributes:
- Newtype wrappers (`Ticker`) collapse onto their inner layout with `alias Ticker`.
- Heterogeneous restricted ASCII tuples (`(Std.AlphaUpper, [Std.AlphaUpperNum ^ 2..0x7])`) fold
  into a single `ascii` node with `first AlphaUpper, rest AlphaUpperNum, len 3..8`.
- `[Byte ^ ..0xff]` byte lists fold into `bytes memo: len 0..=FF.h`.
- Sparse custom union tags (`0x01`, `0x10`) are preserved explicitly via `tag 1` and `tag 16`.
