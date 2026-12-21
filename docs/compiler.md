# Kakoi native compiler

The **0.1.0-dev** compiler implements the straight-line subset of [Kakoi v0.3.0](language-specification.md). It targets x86-64 Linux with glibc. The [roadmap](../ROADMAP.md#v010) tracks the release checks.

## Install from source

Start at the repository root. On Debian 13, install the following packages as an administrator.

```sh
apt-get update
apt-get install ca-certificates cargo rustc rustfmt gcc libc6-dev llvm-19 python3
```

As an ordinary user, build the locked workspace and install it under your home directory.

```sh
sh scripts/install.sh
export PATH="$HOME/.local/bin:$PATH"
kakoi --version
kakoi check examples/clock.koi
kakoi build examples/clock.koi -o clock
./clock
kakoi run examples/clock.koi
```

The last two commands each print `Saku 0` followed by LF. The linked executable runs without LLVM, Cargo or Coq. It still uses the target's system libraries.

| Setting | Default | Purpose |
| --- | --- | --- |
| `PREFIX` | `$HOME/.local` | Install both tools under `bin` and the static runtime under `lib/kakoi`. |
| `CARGO_TARGET_DIR` | `target` | Workspace build directory. Use `cargo build --workspace --locked` for a local debug build including the runtime. |
| `KAKOI_LLVM_BIN` | Search `PATH` for `opt-19` and `llc-19` | Override with a directory containing `opt` and `llc`. Both must report LLVM **19.1.7**. |
| `CC` | `cc` | Native linker driver executable. Pass a path or command name without extra arguments. |
| `KAKOI_RUNTIME` | `libkakoi_runtime.a` next to the compiler or under `../lib/kakoi` | Override with the matching static archive from the same build. |
| `TMPDIR` | System temporary directory | Use an executable filesystem for `run`. |

The Rust workspace requires Rust 1.85 or later. Building from source requires access to the locked Cargo dependencies. Use the same installation prefix for the compiler and runtime. The private ABI may change between builds.

## Follow a write through the compiler

```sh
kakoi run examples/clock.koi --interpret
kakoic examples/clock.koi --emit kir -o clock.kir
kakoic examples/clock.koi --emit llvm-ir -o clock.ll
kakoic examples/clock.koi --emit asm -o clock.s
kakoic examples/clock.koi --emit obj -o clock.o
kakoic examples/clock.koi --emit exe -o clock
```

1. [The scanner](../crates/core/src/lex.rs) validates UTF-8 and retains the original byte spans and separators. [The parser](../crates/core/src/parse.rs) builds expressions using the language precedence rules.
2. [The checker](../crates/core/src/check.rs) resolves declarations, tracks nominal identity and computes exact payloads for this deterministic subset. In `hour += 1` the addition yields 24. Writing that value to `Hour` applies `wrap` on the inclusive interval from 0 to 23. Remove `=> wrap` to see `ConstraintViolation` on the destination `hour`.
3. [Typed Kakoi IR](../crates/core/src/ir.rs) uses immutable register definitions. Look for `Add` followed by `Wrap` and finally `print`. The verifier checks register order, operand and result types, arity and wrap bounds. `--interpret` executes this IR directly.
4. [The LLVM backend](../crates/llvm/src/lib.rs) emits calls to `koi_v1_add` and `koi_v1_wrap`. The `i64` arguments for these calls are handles into a runtime arena. The integers themselves use arbitrary precision. `opt` verifies the module before `llc` emits position-independent assembly or an object.
5. The linker driver combines the object with [the Rust runtime](../crates/runtime/src/lib.rs), `-ldl -lpthread -lm` and the system startup files. Each generated program owns one arena on its main thread. Values live through the straight-line program and are cleared on completion. Literal data is length-delimited UTF-8, including embedded zero bytes.

Without `-o`, output goes next to the input with the extension replaced by `.kir`, `.ll`, `.s`, `.o` or no extension for executables. `build` and `kakoic` replace the destination by rename only after success. A failed build can leave an earlier output intact. `run` always builds in a fresh private directory and executes only that build.

## Supported source

- One `fn main()` with an optional `-> void` and top-level `type` declarations, including forward references.
- Initialized `let` and `var` bindings, type inference, assignment, `+=`, `-=`, constructor calls, `base` and `print`.
- `int`, `bool` and `string`, integer points and closed intervals, `string[len: n]` and `string[len: lo..hi]` measured in Unicode scalar values.
- Distinct nominal types, strict writes, direct refinements and `=> wrap` on nonempty closed integer intervals. Pending named arithmetic stays raw through further computation, comparison and `base`.
- Integer arithmetic with truncation toward zero, unary negation, Boolean `!`, equality and ordering. Strings compare by Unicode scalar order.

User-defined functions, control flow, short-circuit logic, other scalar families, aggregates, sampling, additional policies and extensions are outside this milestone. The parser checks syntax inside these constructs. For example, `if (1 & 2) {}` reports a syntax error at `&`, while `if (true) {}` reports an unsupported feature. The scanner checks the syntax of `pattern: /…/` constraints before reporting that matching is unavailable. A malformed declaration or function body takes precedence over entry-point validation. Recognizing syntax does not enable execution. Ordering for the full core is scheduled for [v0.6.0](../ROADMAP.md#v060).

## Diagnostics

Both tools default to English on stderr. A source diagnostic includes the original path, a one-based line and byte column, a stable code, a zero-based half-open byte span and a reason. For example, checking a file containing `fn main(){var hour:int[0..23]=24;}` produces the following output.

```text
example.koi:1:15: ConstraintViolation [bytes 14..18]: 'hour' requires int[0..23], got value 24
  | fn main(){var hour:int[0..23]=24;}
  |               ^^^^
```

The underline uses display cells. The excerpt expands tabs to four-cell stops, omits CRLF terminators, replaces invalid UTF-8 and control characters, and clips long lines around the start of the span. An empty span has one caret. These display choices never change byte coordinates. The renderer emits no terminal styling. Text diagnostics replace control characters, Unicode line separators and bidirectional formatting controls in paths and excerpts. JSON retains the supplied Unicode path.

For parsed straight-line programs, `kakoi_core::check_all` returns either a verified program or a nonempty list of diagnostics. The existing `check` API returns the same first error. Independent declarations, statements and operands are checked in one invocation. A failed binding reserves its name without supplying a value. A failed assignment cannot supply stale facts to later expressions. A conflicting declaration cannot supply a type or a payload, but its independent checks still run. Duplicate entry bodies have separate scopes. During recovery from an invalid entry signature, parameter names are reserved without assuming any argument values. No rejected program proceeds to interpretation, artifact emission or native execution.

The [primary diagnostic rules](language-specification.md#primary-diagnostic) order failures by phase, byte start, byte end and code order. An error involving a mutable read can belong to reachable flow even when the stored number is known. An independent closed error takes precedence. Decoding, scanning, parsing and unsupported syntax may stop checking before semantic diagnostics can be collected.

### JSON diagnostics

Add `--diagnostic-format=json` to a file command. The flag selects JSON even if an earlier argument is invalid. An argument immediately after `-o` is a literal output path.

```sh
kakoi check example.koi --diagnostic-format=json
kakoic example.koi --emit kir --diagnostic-format=json
kakoi run examples/clock.koi --diagnostic-format=json
```

Schema version 1 uses UTF-8 JSON Lines on stderr, one object terminated by LF per diagnostic, primary first. A successful check writes nothing. Program stdout remains byte-for-byte unchanged. Exit statuses are identical in text and JSON modes. Consumers should check the version, use codes for decisions and ignore unfamiliar fields.

| Field | Version 1 meaning |
| --- | --- |
| `version`, `severity` | Integer `1` and string `"error"`. |
| `code`, `message` | Diagnostic identifier and English explanation. Driver failures use `DriverError` or `UsageError`. |
| `file` | Path as supplied, with non-UTF-8 bytes replaced, or `null` without a file. |
| `span` | Object with integer `start` (inclusive) and `end` (exclusive) in original source bytes. Driver errors have `null`. |
| `phase` | Specification phase from 1 to 7, or `null` for implementation gaps, resource limits and driver failures. |
| `evidence` | Object with string fields `destination`, `expected` and `actual` for failed writes when available, otherwise `null`. Length checks report the Unicode scalar count. |
| `related` | Array of same-file notes, each with a `span` and `message`. Empty when no notes apply. |

## Results and limits

`kakoi check` is silent on success. Both tools accept `--help` and `--version`. Diagnostic lines include a one-based line and byte column, a code and a zero-based half-open byte span.

| Exit | Meaning |
| --- | --- |
| 0 | Success |
| 1 | Invalid source in the supported subset |
| 2 | Invalid command line |
| 3 | Unsupported core feature or disabled extension |
| 4 | Compiler work budget exhausted |
| 5 | File, toolchain, linking or internal error |

Native `run` forwards the program's exit status. A signal termination maps to 5. A reported stdout write or flush error exits with status 5 in a linked executable, `kakoi run` and `kakoi run --interpret`. Both tools also use 5 when writing `--help` or `--version` fails. Each reports the underlying I/O error on stderr when available. A secondary stderr failure preserves the original status. The generated entry point ignores `SIGPIPE` so writing to a closed pipe reports a broken pipe through this same path.

The current work budgets are 262,144 tokens including separators, 65,536 decimal digits per literal, 64 recursive levels each for expressions, types and statement blocks, a tree height of 128, 1,048,576 magnitude bits per computed integer and 67,108,864 cumulative integer bits. These implementation limits never authorize truncation or alter the language's integer type.

## Test

```sh
sh scripts/check.sh
```

The script checks formatting, runs Rust tests, installs a release build into a temporary prefix and runs [black-box conformance tests](../tests/conformance.py) with Python 3.9 or later. The clock is compared byte for byte with the specification. Fixed expectations and independent Python integer calculations supplement interpreter/native comparisons because both paths share scalar operations. The [Coq verification record](type-safety.md#proof-boundaries) concerns the formal models. The Rust compiler and generated machine code have no corresponding proof yet.

### Scalar coverage map

[Scalar cases](../tests/scalar_cases.py) pair individual v0.3.0 clauses with literal source bytes. Each case inherits executable mode and an empty extension set. Expected verdicts, ordered diagnostic phases, codes and spans, stdout bytes and termination come from the rules. The first diagnostic is the required primary. Additional records in this map pin the compiler’s recovery behavior for these inputs. For example, the `phase-order` case retains the small program where a later unresolved name outranks an earlier division by zero. The `invalid-range` case records a compiler span error corrected to point at the bracketed clause.

[The runner](../tests/scalar.py) checks each verdict, validates the complete JSON Lines response for rejected cases and compares each accepted program separately with both interpreted and native execution. CI reports passes, unsupported probes, selected untested obligations and disagreements separately. An unsupported probe checks a compiler boundary and earns no language coverage. The map covers selected clauses of the scalar subset. It does not measure coverage of the entire specification.

On disagreement, keep the minimal source and original expectation in the map. The report identifies the failing boundary and prints the input bytes. Check the cited clause before classifying the cause as a compiler, runtime, test or specification defect. A change to a versioned expectation requires a reviewed rule change or a documented test correction.
