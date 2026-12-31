# Kakoi compiler v0.5.0 development compatibility

[Run the examples](guide.md) · [日本語で試す](guide.ja.md)

The compiler targets **language edition v0.3.0** with the v0.5.0 sampling, probability and transition extensions described below. Its development build currently identifies as **v0.4.0** until the v0.5.0 release version is set. Check both with `kakoi --version`; the different numbers identify independently versioned language and compiler contracts. This table describes the Rust compiler and its matching runtime. The language specification and the Coq models cover additional programs.

| Area | Available on the v0.5.0 development branch | Outside this branch |
| --- | --- | --- |
| Program | Executable `fn main()`, functions with forward calls, recursion and early returns, declaration-only checking, type and `family` declarations, typed `let`, `let mut`, assignment, nested scopes and `print` | Modules and lifetime features |
| Control flow | `if` chains, short-circuit Boolean operators and specification-order iteration over proven finite scalar and aggregate domains | Unproved or over-budget enumeration |
| Values | Arbitrary-precision and fixed-width integers, exact `rational`, binary64 `float`, `bool`, Unicode scalar `char`, UTF-8 `string`, arrays, nominal identities, records, simple enums and `base` | Payload enums and lifetime values |
| Constraints | Open, closed and strided numeric ranges; set operations on compatible domains; exact finite cardinality and attainable extrema; scalar, array and record membership; array length/order/uniqueness; string lengths, affixes, character domains, bounded patterns and pure terminating `where` predicates | String indexing, `contains` and `lex` |
| Writes | Strict constraints; `wrap`, `clamp` and `bounce`; independent underflow/overflow actions; checked `respawn` constants; pure custom integer corrections; random replacement; atomic nested aggregate updates; integer family transitions and `typeof` | Lifetime actions and family lifetime limits |
| Sampling | Finite scalar, composite and weighted draws; counted draws; seeded and recorded choice replay; exact probability queries | Infinite or unproved sampling domains |
| Tools | Check, explain, format including declaration fragments, interactive entries and definitions, interpreter, native build and run, toolchain diagnostics | Stable internal Rust API, KIR format or runtime ABI |
| Platform | Seven native targets: Linux x86-64 and ARM64 with glibc or musl, macOS x86-64 and ARM64, Windows x86-64 with MSVC | Cross-compilation, 32-bit, Windows ARM64 and MinGW |

## Release identity

The v0.4.0 release added checked integer widths, exact rationals, binary64, open and strided ranges, directional corrections, arrays and atomic nested updates. This branch adds finite set algebra, enumeration, richer draws, exact odds, recorded replay and integer family routing. Dynamic family predicates without static proof are rejected. The target matrix is in `docs/native-platforms.md`. Calls use a 256-frame limit including the entry. Pattern matching and checking use the limits documented below and in `KNOWN_LIMITS.md`. The workspace and native manifests still identify the development build as 0.4.0; its full source revision distinguishes individual builds.

## Installation and replay

Keep the driver, compiler and static runtime from the same build together. Native builds require LLVM 19.1.7 and a system C linker driver. Checking, formatting, the REPL and interpreted runs work without a native toolchain. Linked programs still depend on system libraries.

For `kakoi run`, use `--seed N` with an unsigned decimal integer from 0 through 18446744073709551615. Replay requires the same program, compiler and matching runtime. The interpreter and native levels `-O0` through `-O3` consume choices in the same order. No cross-version sequence is promised. Seeded replay takes precedence over the test override `KAKOI_TEST_RANKS`. Without either setting, draws use system entropy. A 64-bit seed cannot reach every first choice for populations larger than 2⁶⁴.

## Results for callers

| Exit | Meaning |
| --- | --- |
| 0 | Success, including a clean formatting check |
| 1 | Invalid supported source, runtime failure or a REPL session with a failed entry |
| 2 | Invalid command line |
| 3 | Unsupported core feature or disabled extension |
| 4 | Compiler work limit reached before a decision |
| 5 | I/O, toolchain, linking or internal failure |
| 6 | Only `fmt --check` when the layout would change |

A native run forwards the program status and maps a signal to 5. The REPL still exits with 1 after a failed entry followed by a reset, unless a fatal failure takes precedence. A rejected entry has no effects. A runtime failure keeps prior output and consumed choices but discards writes from that entry.

English is the default. `check --lang ja` localizes text diagnostics. On file commands, `--diagnostic-format=json` selects English UTF-8 JSON Lines on stderr even with Japanese selected. Version 1 preserves the exit status and program stdout. Read one record per error in order, primary first. Check `version`, branch on `code` and ignore unknown fields. A source `span` uses zero-based byte offsets with the end excluded. Driver errors have a null span. Message wording and display layout may change.

Limits include 262,144 tokens including separators, 65,536 decimal digits per literal, 64 nesting levels each for expressions, types and statement blocks, and 65,536 explicit loop rank transfers per check. Summarized loops can cover more ranks. Flow analysis allows 4,096 alternatives at a join. Other arithmetic, domain and analysis budgets also apply. An incomplete check supplies no acceptance verdict. Agreement on shared tests does not prove end-to-end correctness of Rust, LLVM or distributed binaries.
