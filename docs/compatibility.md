# Kakoi compiler v0.2.0 candidate compatibility

[Run the examples](guide.md) · [日本語で試す](guide.ja.md)

The compiler targets **language edition v0.3.0** with extensions disabled. Its own candidate version is **v0.2.0**. Check both with `kakoi --version`. This table describes the Rust compiler and its matching runtime. The language specification and the Coq models cover additional programs.

| Area | Available in compiler v0.2.0 candidate | Outside this release |
| --- | --- | --- |
| Program | Executable `fn main()`, scalar functions with forward calls, recursion and early returns, declaration-only checking, type declarations, `let`, `var`, assignment, nested scopes and `print` | Aggregates, counted draws and extensions |
| Control flow | `if` chains, short-circuit Boolean operators and ascending iteration over distinct members of finite integer sets | Iteration over other types |
| Values | Arbitrary-precision `int`, `bool`, Unicode scalar `char`, UTF-8 `string`, nominal identities and `base` | Fixed-width integers, floating point and aggregates |
| Sets | Integer union, intersection and difference, finite cardinality and available integer extrema, scalar membership, closed integer and character ranges | Open or strided ranges, non-integer metadata |
| Writes | Strict constraints and bidirectional `wrap`, `clamp` or `bounce` on a single finite, nonempty integer interval | Custom and direction-specific policies |
| Text | Scalar count, byte count, exact prefix and suffix, no normalization | Pattern matching and string indexing |
| Sampling | One value per draw from a finite nonempty integer set or a Boolean type, seeded replay in both engines | Counted draws, recorded traces, weighted sampling and probability queries |
| Tools | Check, explain, format including declaration fragments, interactive scalar entries and function definitions, interpreter, native build and run, toolchain diagnostics | Stable internal Rust API, KIR format or runtime ABI |
| Platform | Seven native targets: Linux x86-64 and ARM64 with glibc or musl, macOS x86-64 and ARM64, Windows x86-64 with MSVC | Cross-compilation, 32-bit, Windows ARM64 and MinGW |

## Release identity

The v0.2.0 candidate adds functions and seven native targets to the published v0.1.0 baseline. The target matrix is in the source repository at `docs/native-platforms.md`. Calls use a 256-frame limit including the entry. Use the guides above for examples. The workspace and native archive manifests identify this candidate as 0.2.0; its source revision distinguishes individual builds. The published v0.1.0 guide remains in the source repository at `docs/install-v0.1.0.md` for existing installations.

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
