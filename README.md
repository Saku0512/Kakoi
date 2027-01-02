<p align="center">
  <img src="assets/kakoi.svg" width="128" height="128" alt="Kakoi">
</p>

# Kakoi

English · [日本語](README.ja.md) · [Documentation](https://saku0512.github.io/Kakoi/) · [Language specification v0.4.0](docs/language-specification.md) · [Compiler roadmap](ROADMAP.md) · [Report a vulnerability privately](SECURITY.md)

Kakoi is a statically typed programming language. A type defines which values it accepts and what happens when a result falls outside its bounds.

## A clock that wraps at midnight

Kakoi source files use the `.koi` extension. In this example, the type of `hour` determines what happens at midnight.

```text
type Hour is int[0..23] => wrap;
type Name is string[len: 1..16];

fn main() {
    let name: Name = "Saku";
    let mut hour: Hour = 23;
    hour += 1;
    print(name, hour);  // Saku 0
}
```

`Hour` wraps from 23 to 0. `Name` accepts strings of 1 to 16 Unicode scalar values. The goal is to catch constraint violations at compile time wherever possible and require explicit checks when validity depends on runtime input.

## Run the clock on Linux

To build from source on x86-64 Linux with glibc, install Rust 1.85 or later, LLVM 19.1.7 and a C linker driver as described in the [compiler guide](docs/compiler.md#install-from-source). The published v0.5.0 compiler has [native distributions for seven targets](docs/native_distribution.md). This v0.6.0 development branch adds the v0.4.0 project and module workflow. For a source build, run the following commands from the repository root.

```sh
sh scripts/install.sh
export PATH="$HOME/.local/bin:$PATH"
kakoi doctor
kakoi check examples/clock.koi
kakoi build examples/clock.koi -o clock
./clock
kakoi run examples/clock.koi
```

`kakoi doctor` checks the native toolchain and links a test program. Native builds and runs support [optimization levels](docs/compiler.md#optimization-levels) from `-O0` to `-O3`.

Both `./clock` and `kakoi run` print `Saku 0`. Use `kakoi run examples/clock.koi --interpret` to run the same program through the IR interpreter. The [compiler guide](docs/compiler.md#follow-a-write-through-the-compiler) explains how to inspect the typed IR, LLVM IR, assembly and object file.

## From a die to a guarded bonus

Try the [English walkthrough](docs/guide.md) or [日本語版](docs/guide.ja.md). Replay the same die roll, diagnose an identifier that exceeds its UTF-8 byte limit, calculate an exact charge and validate a batch of reservations. The [compatibility matrix](docs/compatibility.md) records the published compiler v0.5.0 feature set. The [native targets](docs/native-platforms.md) list its seven builds. Compiler v0.6.0 is under development and targets language edition v0.4.0 while preserving legacy single-file source compatibility.

## Try the constraints

The [tutorial](docs/tutorial.md) explains how one edit fixes each rejected example. The files in the last column deliberately fail with exit status 1.

| Topic | Runnable | Expected rejection |
| --- | --- | --- |
| Wrap in both directions | [wrap.koi](examples/scalars/wrap.koi) | [`InvalidPolicy`](examples/scalars/rejected/wrap.koi) |
| Strict range | [strict.koi](examples/scalars/strict.koi) | [`ConstraintViolation`](examples/scalars/rejected/strict.koi) |
| Named conversion with `base` | [nominal.koi](examples/scalars/nominal.koi) | [`WrongType`](examples/scalars/rejected/nominal.koi) |
| Integers beyond 64 bits | [big-int.koi](examples/scalars/big-int.koi) | [`ZeroDivisor`](examples/scalars/rejected/big-int.koi) |
| Unicode scalar length | [unicode.koi](examples/scalars/unicode.koi) | [`ConstraintViolation`](examples/scalars/rejected/unicode.koi) |

```sh
kakoi run examples/scalars/wrap.koi --interpret
kakoi run examples/scalars/wrap.koi -O3
kakoi check examples/scalars/rejected/strict.koi
```

Both runs print `0` and `23` on separate lines. The last check fails because 99 plus 2 exceeds 100. Programs can use nested `if` chains and short-circuit `&&` and `||`. The compiler also supports [integer sets, metadata and membership](docs/compiler.md#integer-sets-and-membership). On a closed integer interval, [`clamp` and `bounce`](docs/compiler.md#integer-boundary-policies) can limit a write to the nearest endpoint or reflect the excess back into range. The compiler supports [Unicode characters and string constraints](docs/compiler.md#characters-and-strings), including character domains, UTF-8 byte limits and bounded patterns. [Finite integer loops](docs/compiler.md#finite-integer-loops) visit each distinct value in ascending order. Run `kakoi run examples/sum.koi` to print `8385`, try [recursion and nested returns](examples/functions.koi) with `kakoi run examples/functions.koi -O3`, run `kakoi run examples/reservation.koi` for the v0.3.0 record and predicate example, and compare the v0.4.0 [exact charge](examples/prorated-charge.koi) and [booking batch](examples/booking-batch.koi) scenarios.

`kakoi check` can [check guarded writes and correlated branches](docs/compiler.md#guarded-writes-and-correlated-branches) for single integer and Boolean draws. It considers all possible values. Both engines support [single and counted draws](docs/draws-v050.md), finite aggregate populations, weighted enum draws and whole-type random corrections. `odds { ... }` calculates exact rational probabilities, and [versioned choice traces](docs/compiler.md#choice-traces) replay runs across engines. Run `kakoi run examples/die.koi` to roll a six-sided die. To select the fourth distinct value from a set with a gap, run `KAKOI_TEST_RANKS=3 kakoi run examples/gapped.koi --interpret`. It prints `2`.

Use [`kakoi fmt --check examples/clock.koi`](docs/compiler.md#format-a-program) to check formatting without editing the file. Omit `--check` to format in place. In [`kakoi repl`](docs/compiler.md#interactive-sessions), enter `let mut h: int = 23;`, `h += 1;` and `h` on separate lines to print `24`. Use `:reset` to start over or `:quit` to leave.

## Replay a five-turn battle

The [battle demo](examples/battle.koi) starts with 25 HP and draws damage from 1 through 8 on each active turn. Run it with the same seed in both engines.

```sh
kakoi run examples/battle.koi --seed 2026 --interpret
kakoi run examples/battle.koi --seed 2026 -O3
```

Both runs end with 7 HP and print `Survived`. See the [full transcript and replay rules](docs/compiler.md#replay-a-five-turn-battle). This demo uses one `main` function. The specification's `attack` example below uses a separate function.

## Check the example in Coq

Coq checks the exact UTF-8 source of [the clock program](proofs/SpecProgram.v) and the [five-turn attack example](proofs/Attack.v) in the specification. The first finishes with the values `"Saku"` and `0` in one output event. The attack program is type safe for every entropy stream. With five maximum rolls, HP falls to 60, 20, 0, 0 and 0.

Run `sh proofs/check.sh` with Coq 8.20.1 and Python 3.9 or later. To include a file in the [supported subset](docs/type-safety.md#checking-function-modules), run `sh proofs/check.sh path/to/program.koi`.

The checker prints an [English diagnostic](docs/type-safety.md#diagnostic-results) when it rejects a file. For a strict `int[0..9]` destination, `10` gives **Constraint violation** and `?int[0..10]` gives **Cannot prove constraint**. Use [`Checking.checkProgram`](proofs/Checking.v) for executable files and `Checking.checkDeclarations` for declaration fragments. [Source judgments](docs/type-safety.md#source-judgments-at-a-fixed-depth) describe both acceptance and rejection at a fixed depth.

Coq proves that the [declarative typing rules](proofs/Judgments.v) and the checker agree on resolved modules. For every finite schedule the [direct interpreter](proofs/Direct.v) and compiled machine also [agree](proofs/Correspondence.v) on execution, including output bytes and failures. Both operate on the same resolved program. [Source-level conformance](docs/type-safety.md#7-scope-of-the-result) remains open.

The [independent Coq rules](docs/type-safety.md#independent-rules-and-their-correspondence-proofs) cover ordinary tokens, binary64 arithmetic, range and pattern semantics, calls, output, permissions, transitions and weighted sampling. Specification v0.3.0 fixes the [acceptance rules](docs/language-specification.md#static-checking). In the [checked example](docs/type-safety.md#why-proof-capabilities-matter), the interval result for `x - x` controls acceptance even when an optimizer proves the value is zero. The [decision tests](proofs/DecisionTests.v) cover all 30 rows of the v0.3.0 table. The [proof boundaries](docs/type-safety.md#proof-boundaries) distinguish tested examples from theorems over arbitrary inputs.

## Project status

[Kakoi language specification v0.4.0](docs/language-specification.md) is the official edition. Compiler versions follow a separate release cycle. See [compiler releases](https://github.com/Saku0512/Kakoi/releases), the [published v0.5.0 native distribution guide](https://github.com/Saku0512/Kakoi/blob/v0.5.0/docs/native_distribution.md), and the [current development installation guide](docs/native_distribution.md).

The [0.1.0 compiler](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#supported-source) runs the clock and the single-function battle above. The [Rust + LLVM roadmap](ROADMAP.md) tracks each milestone. The published compiler v0.5.0 runs the specification's five-turn `attack` example; v0.6.0 adds manifest projects and modules, and v1.0.0 remains the stable-toolchain goal.

The [Coq checker](proofs/Modules.v) covers scalar and aggregate expressions, functions, lexical scopes, constraints, sets, finite loops, sampling, exact probability, lifetime attributes and type transitions. Integer intervals and loops have no fixed size cutoff. The [soundness theorem](docs/type-safety.md#checking-function-modules) covers accepted programs. Tests exercise every named grammar production.

English is the default language for the project. A [Japanese README](README.ja.md) is available. Use [`kakoi check FILE --lang ja`](docs/compiler.md#explain-a-code-or-check-in-japanese) for Japanese diagnostics and `kakoi explain CODE` for an offline English explanation with an example. JSON diagnostics stay in English.

## Contributing and licensing

[Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md) · [Third-party notices](THIRD_PARTY_NOTICES.md)

The [MIT license](LICENSE) covers all original Kakoi work, including code, proofs, documentation, examples, the logo and the mascot. Third-party materials retain their own terms.

<p align="center">
  <img src="assets/mascot.png" width="200" height="200" alt="Kakoi’s hermit crab mascot">
</p>
