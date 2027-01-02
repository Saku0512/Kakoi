# Kakoi native compiler

The published **0.5.0** compiler supports checked numbers, arrays, finite sets, richer sampling, exact odds, choice traces, type transitions and verified native optimizations on seven native targets. The **compiler v0.6.0 development branch** adds manifest projects, modules and default-private visibility targeting [Kakoi language edition v0.4.0](language-specification.md). The [roadmap](../ROADMAP.md#v060) tracks the remaining release work.

Start with the [English walkthrough](guide.md) or [日本語版](guide.ja.md). The [compatibility matrix](compatibility.md) lists the supported features, platform and CLI contract.

See the [tutorial](tutorial.md), [published v0.5.0 distribution guide](https://github.com/Saku0512/Kakoi/blob/v0.5.0/docs/native_distribution.md), [development installation](native_distribution.md), [release verification and publication](release.md) and the [Linux benchmark baseline](benchmarks.md).

## Install from source

The installer below builds the compiler version in the current checkout. On
this branch, that is the v0.6.0 development compiler for GNU/Linux x86-64 with glibc. To build
the published v0.5.0 source, check out the `v0.5.0` tag first. Start at the repository
root. On Debian 13, install the following packages as an administrator.

```sh
apt-get update
apt-get install ca-certificates cargo rustc rustfmt gcc libc6-dev llvm-19 python3 python3-jsonschema
```

As an ordinary user, build the locked workspace and install it under your home directory.

```sh
sh scripts/install.sh
export PATH="$HOME/.local/bin:$PATH"
kakoi --version
kakoi doctor
kakoi check examples/clock.koi
kakoi build examples/clock.koi -o clock
./clock
kakoi run examples/clock.koi
```

## Project workflow (language edition 0.4.0)

Create a binary project and run it from the project directory:

```sh
kakoi new hello_world
cd hello_world
kakoi check
kakoi run
```

`kakoi init` initializes the current directory. Add `--lib` for a library-only
layout and `--name NAME` when the directory name is not already a valid
lowercase Kakoi package name. Neither command creates a Git repository or
overwrites an existing manifest, source file, or `.gitignore`.

Without a source argument, `check`, `build`, `run`, and `clean` search the
current directory and its parents for the nearest `Kakoi.toml`.
`--manifest-path PATH` selects one explicitly. `check` processes the library,
`src/main.koi`, every `src/bin/NAME.koi`, and every `tests/**/*.koi` integration
test. It also validates inline `test fn` declarations. Tests can import public
production declarations, and integration tests can additionally import public
helpers below the package's explicit `tests` namespace. `build` excludes all
test declarations and processes only production targets; `run` selects
`src/main.koi`, or an additional executable with `--bin NAME`. v0.6.0 checks
tests statically but does not execute them; the test runner is tracked by #295.

Project executables are written atomically to `target/<target-name>` and
internal fingerprints live under `target/.kakoi/`. `-o` remains a single-file
option. `kakoi clean` removes only the selected project's `target/` directory.
Local libraries are compiled from source and do not produce a stable public
archive or ABI in v0.6.0.

See the runnable [hello_world project](../examples/hello_world/) and the
[v0.4.0 module rules](language-specification.md#projects-and-modules).

The last two commands each print `Saku 0` followed by LF. The linked executable runs without LLVM, Cargo or Coq. It still uses the target's system libraries.

| Setting | Default | Purpose |
| --- | --- | --- |
| `PREFIX` | `$HOME/.local` | Install both tools under `bin` and the static runtime under `lib/kakoi`. |
| `CARGO_TARGET_DIR` | `target` | Workspace build directory. The installer explicitly selects `x86_64-unknown-linux-gnu` and reads the corresponding target subdirectory even with a configured Cargo build target. Use `cargo build --workspace --locked` for a local debug build including the runtime. |
| `KAKOI_LLVM_BIN` | Search `PATH` for `opt-19`, `opt19` or `opt` and the corresponding `llc` | Override with a directory containing one matching pair. Both must report LLVM **19.1.7**. |
| `CC` | `cc` on Linux, `clang` on macOS, `clang.exe` on Windows | Native linker driver executable. Pass a path or command name without extra arguments. |
| `KAKOI_RUNTIME` | Native archive next to the compiler or under `../lib/kakoi` | Override with the matching static archive from the same build: `libkakoi_runtime.a` on Unix, `kakoi_runtime.lib` on Windows. |
| `KAKOI_TEST_RANKS` | Unset | Supply [zero-based ranks](#single-draws) for testing. Unset it for normal execution. |
| `KAKOI_TRACE_OUT` | Unset | Write a versioned choice trace during `kakoi run` or a linked executable. |
| `KAKOI_TRACE_IN` | Unset | Replay a recorded trace, taking precedence over `--seed` and `KAKOI_TEST_RANKS`. |
| `TMPDIR` | System temporary directory | Use an executable filesystem for `run`. |

The Rust workspace requires Rust 1.85 or later. Building from source requires access to the locked Cargo dependencies. Use the same installation prefix for the compiler and runtime. The private ABI may change between builds.

### v0.5.0 aggregate storage and scalar rewrites

The native runtime stores one-dimensional arrays of machine-sized integers,
Booleans, Unicode scalars and binary64 bit patterns in aligned, contiguous
typed slices. Records whose fields all have these scalar representations use
one contiguous field allocation and retain the nominal record owner. Arrays
with arbitrary-precision integers, nested arrays, rational numbers, strings,
enums or mixed values use the general representation. Operations crossing
from a packed aggregate to a general operation reconstruct the typed Kakoi
value; narrowing or changing an element type is never implicit. A packed
integer array widens to the general representation when a new element exceeds
the machine range.

Every array index is checked before reading or writing. A write consumes the
old array only when the verified register-use plan proves it has no later use;
otherwise the runtime keeps the old value and uses copy-on-write. A record
reconstruction that reads fields of a dead source record can likewise reuse
its payload; shared records copy on write. Old array and record values remain
independent after updates, including across block transfers and function
calls. Failed writes produce the same
`IndexOutOfBounds` result before any replacement is published. The generic
representation remains the fallback for nested and non-scalar values.

At `-O1` through `-O3`, lowering verifies KIR, computes representation and
effect facts, then verifies a register-preserving scalar rewrite plan. Only
native scalar operations proven pure and free of failure obligations are
eligible. Small exact integer and Boolean facts permit constant propagation;
equal expressions in the same block may reuse a result; unused native pure
calculations may be omitted. A native scalar expression in a loop header may
move to its unique dominating entry edge when every operand is an invariant
block parameter, including parameters forwarded unchanged through other loop
blocks. Division, remainder, bounds checks, pattern
matching, random draws, output, calls, transitions and cleanup retain their
execution order. Floating arithmetic is never evaluated at compile time.
LLVM's verified `default<O1>` through `default<O3>` passes may hoist other
loop-invariant native arithmetic when its SSA operands and effects allow it.
The choice trace still uses the original, unoptimized program identity.
`--emit lowered -O1` shows the verified rewrites; `-O0` shows the original
representation plan.

The [v0.5.0 qualification report](performance/v0.5.0-qualification.md)
records the pinned baseline comparison at every optimization level, the
seven-target LLVM/Rust LTO compatibility audit, and the remaining formal
proof boundary. The matching [Japanese summary](performance/v0.5.0-qualification.ja.md)
is available alongside it. Rust-only ThinLTO does not optimize across the
generated object and static runtime archive; `-O0` remains the default.

On Linux with glibc, run:

```sh
python3 scripts/benchmark_aggregates_v050.py --compiler PATH/TO/kakoi --runtime PATH/TO/libkakoi_runtime.a --out aggregates.json
```

This records element access, repeated unique and shared array writes, record
access and record writes at `-O0` and `-O2`. The JSON includes run time,
peak RSS and successful allocator requests. The allocation counter runs in
separate instrumented processes and includes process startup; it does not
measure the number of live objects. Compare revisions on the same host and
toolchain; shared runner timings are not a CI gate. The runtime tests also
check aligned contiguous element addresses and pointer identity after a unique
update, which verifies that the payload allocation is reused.

### v0.2.0 native portability foundations

The native backend now selects the current host from seven descriptors:
`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`,
`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`,
`x86_64-apple-darwin`, `aarch64-apple-darwin` and
`x86_64-pc-windows-msvc`. Each descriptor fixes the LLVM triple and data
layout, object format and suffix, linker driver and static runtime archive.
Unsupported hosts fail before LLVM starts. The format validator checks native
ELF, Mach-O or PE/COFF records before accepting an object or executable.

`KAKOI_LLVM_BIN` may point to a directory with unversioned `opt` and `llc`;
otherwise the driver searches the platform's versioned command names and
requires LLVM 19.1.7. macOS uses `clang`; Windows MSVC uses `clang.exe` and
the `.lib` runtime archive. Link flags for glibc and musl are selected only
on Linux. The first-party native smoke workflow builds, installs and runs the
tools and runtime on all seven hosts. `scripts/install.sh` and the Debian
verification archive target GNU/Linux x86-64. The complete candidate workflow
also builds, relocates and tests [native candidate archives](native_distribution.md)
on all [seven targets](native-platforms.md) before the required verification
job can pass for a release. Multi-target publication is gated on the seven
installed target tests.

### v0.2.0 function front end

The parser retains typed parameters, optional result types, nested calls and
bare or value returns in every function. It registers module declarations
before resolving signature types and names in every body, including uncalled
functions. Forward references and recursive function names resolve; type
dependency cycles, duplicate declarations and invalid local scopes are
diagnosed. The existing parameterless `fn main()` compiler path is unchanged.
At this stage, family declaration heads participated in collision checks,
while family values were not yet implemented.
`kakoi check --declarations FILE` checks a fragment without requiring `main`.
It checks all function bodies, including uncalled functions, for name resolution,
call arity, nominal types, return types and reachable fallthrough. A valid
declaration check does not generate code. The checker retains surviving
branch facts and checks finite loop exits under the compiler work limits.
In void and value-returning bodies, reachable compound assignments apply
the destination policy on each write. For example, `let mut x:int[1]=1; x+=1;`
fails even in an uncalled function. A reachable end in a non-void function reports `MissingReturn` (phase 7)
on the closing brace. Argument and value-return mismatches point to the
candidate expression. Ordinary `check`, `build` and `run`
still require a unique parameterless, void `main`. An otherwise valid function fragment reports `InvalidEntry` at EOF in executable mode. In the v0.2.0 source on `main`, these commands also lower scalar user functions, forward calls, mutual
recursion and early returns into typed KIR and the native backend. Parameter
and result constraints finalize once per boundary. A strict boundary requires
proof from its source domain or reachable values; otherwise checking reports
`MissingEvidence` before execution. The interpreter uses an
explicit stack of at most 256 active function frames, including `main`.
Native execution enforces the same limit. For example, if `main` calls
`down(254)` and each call counts down to zero, all 255 calls fit. Starting
at 255 would require a 257th frame. Both engines flush completed lines,
discard the unfinished print and report `RecursionLimit` with exit status 1.
Run `kakoi explain RecursionLimit` for a small working example.
A finite loop with an early return does not need
to visit remaining ranks. The published v0.1.0 compiler remains limited to
its documented single-entry subset.

## Diagnose a native installation

Run `kakoi doctor` without a source file. The report includes the compiler build, language edition, enabled extensions, target triple, resolved `opt` and `llc` paths and versions, C linker driver and runtime archive. It uses the [same lookup code](../crates/llvm/src/toolchain.rs) as native emission, including the overrides above. Paths may contain spaces. Quote each path in the shell.

```sh
kakoi doctor
KAKOI_LLVM_BIN="/opt/LLVM 19/bin" CC=/usr/bin/cc kakoi doctor
```

The command checks components individually, then compiles and links a small program that references the scalar runtime operations (including `wrap`, `clamp` and `bounce`), character literals and ranks, scalar and byte counts, prefix and suffix checks, interval comparisons, membership in a union, seed initialization, single draws, a Boolean branch test, block argument transfers, function calls, returns and the unreachable-path trap. A runtime archive that only provides the scalar operations fails this check. It checks the native ELF, Mach-O or PE/COFF layout and entry point without running the executable; on Unix it also checks the owner execute bit. If the temporary directory is unavailable, the report still includes each component and the steps to fix the directory. Control characters in paths and tool errors cannot split a component across report lines. The probe uses a private directory under the system temporary directory and removes it on return. Success prints the report on stdout and exits with 0. Missing or incompatible components and probe failures print the report and repair hints on stderr and exit with 5. An invalid invocation such as `kakoi doctor FILE` exits with 2. A successful link cannot certify that another build of the private runtime has identical semantics.

## Optimization levels

`kakoi build`, native `kakoi run` and `kakoic` accept one of `-O0`, `-O1`, `-O2` or `-O3`. The default is `-O0`. Repeated flags, other levels, a level on `check` or `doctor`, and a level combined with `--interpret` are usage errors (exit 2). Checking and KIR construction always precede native optimization.

```sh
kakoi build examples/clock.koi -O2 -o clock
kakoi run examples/clock.koi -O3
kakoic examples/clock.koi -O1 --emit llvm-ir -o clock.ll
```

| Output | Stage |
| --- | --- |
| `kir` | Verified KIR before LLVM lowering. All levels give the same dump and require no native tools. |
| `llvm-ir` | Text after LLVM 19's `default<O0>` through `default<O3>` pipeline. The driver verifies before and after the pipeline, uses `-verify-each` and verifies the serialized module again. |
| `asm`, `obj` | Position-independent assembly or object from that module, with the same level passed to `llc`. |
| `exe`, native `run` | Linked native executable using that object and the selected runtime. |

Before publishing an artifact, the backend checks for the native target triple and data layout and a definition of `main` in the LLVM text, the native main label in assembly and a file-backed code section in an ELF, Mach-O or COFF object. ELF executable entries must fall within the file-backed part of an executable load segment; Mach-O and PE entries must fall within native executable code. These [format checks](../crates/llvm/src/artifact.rs) catch common link and configuration errors. They do not validate every machine instruction or guarantee that the target has the required dynamic libraries.

## Fixed-width integers in the v0.4.0 compiler branch

Use `i8`, `i16`, `i32`, `i64` or their unsigned `u` counterparts as a type or constructor. For example, `let n: u8 = u8(255);` is valid and `print(n + 1);` prints 256. Storing that sum in a `u8` destination fails its upper-bound check. A mutable binding declared as `u8` keeps that eight-bit destination. KIR and native code use the existing arbitrary-precision integer operations for intermediates.

The packaged [prorated charge](../examples/prorated-charge.koi) uses a rate of 2,999 cents per 60-minute interval. It keeps `rate * used / interval` as an exact `rational`, then rounds the final result to whole cents with round-half-up: `(2 * rate * used + interval) / (2 * interval)`. The 31-, 30- and 29-minute cases independently exercise a fractional cent below, exactly at and above one half. The rejected companions cover a zero interval, an out-of-range `u16` conversion and a correction that itself divides by zero.

The [booking batch](../examples/booking-batch.koi) combines a fixed-length array of predicate-checked records with a sorted, unique room-ID array. Array indexing is zero-based. A nested write validates the complete enclosing value before it is committed, so a failed update leaves the original batch unchanged. Its rejected companions demonstrate duplicate and unsorted room IDs, index 3 in a three-element batch and an update that would make `start < end` false.

## Scalar IR contract

Each [KIR step](../crates/core/src/ir.rs) has its instruction index as a register number. Operands must refer to earlier steps with results. Reuse is legal. No instruction can refer to itself, a later step or a print result. A program may be empty. Each instruction has a nonempty half-open byte span with endpoints representable as offsets in a Rust slice. Spans may overlap, repeat or occur out of order. While the original source is available, `verify_source` also checks its bounds and UTF-8 boundaries. A detached program carries no source text. The table below describes the original scalar operations; v0.4.0 also verifies rational and binary64 arithmetic, record and array construction, indexing and array updates. See the linked KIR definitions for their complete operand and result rules.

| Instruction | Inputs and declared result |
| --- | --- |
| `Const` | An integer, Boolean, Unicode scalar character or UTF-8 string. The declared type must match the payload. Strings retain embedded zero bytes. |
| `Draw` | A finite nonempty integer population or both Booleans. The result type must match the population. Each evaluation requests one fresh choice. |
| `Apply Neg`, `Apply Not` | Exactly one integer or one Boolean, respectively. Return the same scalar type. |
| `Apply Add/Sub/Mul/Div/Rem` | Exactly two integers. Return an arbitrary-precision integer. Division truncates toward zero. |
| `Apply Eq/Ne/Lt/Le/Gt/Ge` | Exactly two values of the same scalar type. Return a Boolean. |
| `Apply Wrap`, `Apply Clamp`, `Apply Bounce` | Three integers in candidate, lower, upper order. Both endpoints must be integer constants with lower ≤ upper. A singleton is valid. Return an integer. |
| `Apply ScalarRank` | One character. Return its zero-based index in Unicode scalar order as an integer. |
| `Apply ScalarCount`, `Apply ByteCount` | One string. Return the number of Unicode scalars or UTF-8 bytes, respectively. |
| `Apply StartsWith`, `Apply EndsWith` | Two strings, candidate first. Return a Boolean. |
| `Apply Between` | Three integers in candidate, lower, upper order. Return whether the candidate is in the closed interval. |
| `Apply Both`, `Apply Either` | Two Booleans. Combine pure constraint checks by conjunction or disjunction. |
| `Print` | Zero or more scalar values, in order. No declared result. End each line with LF. |

Both execution paths verify the whole structure before writing output or emitting files. Structural verification does not evaluate arithmetic. The source checker rejects closed zero divisors and reachable operations whose divisor is known to be zero across all incoming alternatives. A divisor that can be zero for some draws can still reach execution. Division or remainder by zero stops interpretation with `ZeroDivisor` or terminates the linked process with status 1 and a runtime diagnostic. Both paths flush earlier prints before reporting the arithmetic failure. A failed flush takes precedence over the arithmetic diagnostic.

### Control-flow blocks

The internal [KIR](../crates/core/src/ir.rs) also accepts a block form. A leading `Block` selects this form. Programs without control instructions retain their flat numbering, dump and implicit exit. In block form each label is the step index of its `Block`. Every marker, parameter and terminator has the same source span requirements as scalar instructions.

- Block zero is the unique entry and takes no arguments. Other blocks start with zero or more typed `Param` steps. Only parameters and earlier value-producing instructions **in the same block** can supply operands. Even a dominating value from a predecessor must be passed explicitly.
- End each block with exactly one `Jump`, Boolean `Branch` or `Exit`. Edges name non-entry blocks and carry positional arguments matching the target parameters in count and type. All blocks and at least one exit must be reachable from entry. This structural condition does not prove termination.
- At a join or loop header, only the selected edge supplies values. Transfer all arguments simultaneously, including repeated or reordered ones. The interpreter replaces the local registers. Native code tests the Boolean payload, stages values in a second buffer and recycles the old arena on transfer. A normal exit clears both buffers and flushes output.

The [core tests](../crates/core/tests/blocks.rs) cover malformed graphs and byte spans. The [backend tests](../crates/llvm/tests/boundaries.rs) compare hand-built KIR with linked programs at every optimization level, including a cyclic sum of 1 through 129 and a 5,001-iteration self-loop that swaps parameters and repeats an argument. Run `sh scripts/check.sh` to include the native tests with the matching runtime.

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
3. [Typed Kakoi IR](../crates/core/src/ir.rs) uses immutable register definitions. Look for `Add` followed by `Wrap` and finally `print`. The verifier checks register order, operand and result types, arity and integer correction bounds. `--interpret` executes this IR directly.
4. [The LLVM backend](../crates/llvm/src/lib.rs) emits calls to `koi_v1_add` and `koi_v1_wrap`. The `i64` arguments for these calls are handles into a runtime arena. The integers themselves use arbitrary precision. `opt` verifies the module before `llc` emits position-independent assembly or an object.
5. The linker driver combines the object with [the Rust runtime](../crates/runtime/src/lib.rs) and the system startup files. On Linux it also passes `-ldl -lpthread -lm`. Each generated program owns one arena on its main thread. A block transfer keeps its arguments and releases other values. Completion clears the arena. Literal data is length-delimited UTF-8, including embedded zero bytes.

Without `-o`, output goes next to the input with the extension replaced by `.kir`, `.ll`, `.s`, the native object suffix (`.o` or `.obj`) or the native executable suffix (none or `.exe`). `build` and `kakoic` replace the destination by rename only after success. A failed build can leave an earlier output intact. `run` always builds in a fresh private directory and executes only that build.

## Supported source

- Executable mode requires one parameterless, void `fn main()`, optionally written with `-> void`. Additional scalar functions support typed parameters and results, forward calls, recursion and explicit returns. `check --declarations` accepts declaration fragments without `main`.
- Initialized typed `let` and `let mut` bindings, assignment, `+=`, `-=`, atomic nested array and record updates, constructor calls, record literals and field reads, `base` and `print`.
- `int`, signed and unsigned fixed-width integers, `rational`, binary64 `float`, `bool`, `char`, `string`, arrays, records and simple enums. Numeric constraints include the supported open, closed and strided ranges. [String conditions](#characters-and-strings) can combine scalar counts, byte counts, character domains, bounded patterns, prefixes and suffixes.
- Pure terminating `where` predicates on scalar and record types. Base and record-field checks precede cross-field predicates. Successful membership can establish evidence for the same saved value.
- Distinct nominal types, strict writes, direct refinements, [`=> wrap`, `=> clamp` and `=> bounce`](#integer-boundary-policies), independent integer directions, checked `respawn` constants and pure custom corrections. Pending named arithmetic stays raw through further computation, comparison and `base`.
- [Single draws](#single-draws) from finite nonempty integer sets and Boolean types.
- Integer, rational and binary64 arithmetic, explicit numeric conversions, unary negation, Boolean `!`, equality and ordering. Strings compare by Unicode scalar order.

The [scope checker](../crates/core/src/check.rs) resolves names inside parsed `if` arms and `for` bodies. Each arm gets its own frame. The immutable loop variable shares its body frame. An initializer sees the previous binding, and a second declaration in the same frame is an error. The nearest value binding wins on reads and writes. Type annotations, membership domains, draws and metadata such as `T::size` use the module type namespace. On scope exit, inner bindings disappear and writes through unshadowed outer bindings remain in their original slots.

### Conditions and short-circuit evaluation

```text
fn main() {
    let mut divisor: int = 0;
    let mut answer: int = 0;
    if (divisor != 0 && 12 / divisor > 1) {
        answer = 1;
    } else if (divisor == 0) {
        answer = 2;
    }
    print(answer, divisor == 0 || 12 / divisor == 1);
}
```

This prints `2 true`. Tests run once in source order until an arm is selected. A missing final `else` leaves the incoming values unchanged when all tests fail. Comparisons bind more tightly than `&&`, which binds more tightly than `||`. Both operands must be Boolean and their nominal identities must be compatible. A skipped operand still contributes its type. Structural errors and closed constant errors such as `false && (1 / 0 == 0)` are diagnosed even on skipped paths.

[Conditional lowering](../crates/core/src/check/control.rs) checks every arm in its own scope. For deterministic scalar programs the checker determines the exact outgoing values. Both engines execute the generated branches. A [backward pass](../crates/core/src/check/blocks.rs) carries earlier values needed after a branch, including temporary results from earlier print arguments.

Payload enums and lifetime features remain outside the executable subset. Counted, weighted and composite draws, random replacement and the `odds` extension are supported within the documented limits. In a body with control flow, membership or metadata queries, the compiler resolves names and checks independent type and closed constant errors, including after a return. A failed guard does not select the fallback arm. For bindings that a possible arm could change, the checker retains the declared type and defers checks that require the unknown value. Unsupported syntax still prevents code generation. A malformed declaration or function body takes precedence over entry-point validation. Ordering for the full core is scheduled for [v0.6.0](../ROADMAP.md#v060).

Pattern scanning stops with `ResourceLimit` when the opening slash and interior exceed 1,048,576 UTF-8 bytes. Repetition counts are retained as decimal values instead of requiring a machine-sized integer. Matching uses a bounded NFA: the compiled representation is limited to 16,384 states and the matcher to 4,194,304 work units per check. An exceeded limit reports `ResourceLimit` rather than a mismatch; execution returns status 4 in either backend. Earlier failing conditions prevent later pattern evaluation.

### Guarded writes and correlated branches

`kakoi check` and `kakoi_core::validate` can check a single draw from a finite nonempty integer set or a Boolean type, including named types. They use the entire set of possible values. No sample is taken. For example, save the following as `port.koi` and run `kakoi check port.koi`.

```text
type Port is int[1..65535];

fn main() {
    let x: int = ?int[0..70000];
    if (x in Port) {
        let port: Port = x;
        print(port);
    } else {
        let other: int[0 | 65536..70000] = x;
        print(other);
    }
}
```

The true branch intersects the candidates with `Port`. The false branch removes those values. Comparing a binding with a constant on either side also narrows its candidates. A mutable read or draw with a single possible value is still a flow fact. It cannot serve as that constant. Storing the Boolean result of a guard preserves its association with the tested binding until that binding changes. The right operand of `&&` sees the true outcome of the left operand, and the right operand of `||` sees its false outcome. An assignment replaces the previous facts. Each new draw starts from its own domain.

The [flow checker](../crates/core/src/check/flow.rs) keeps combinations of values together at a join. If two branches assign either `(1, 1)` or `(2, 2)` to `x` and `y`, then `x - y` fits `int[0]` on both paths. Within one path arithmetic uses operand intervals independently, even in `x - x`. A direct copy retains holes in an integer set. A strict destination must admit every successful candidate at that occurrence. Disjoint domains produce `ConstraintViolation`. Partial overlap produces `MissingEvidence`, as in an unguarded write of the example's `x` to `Port`.

### Single draws

Use `?Die` for a named type or `?int[-4..-2 | 2..4]` for an inline set. With the default source of randomness, both forms draw uniformly from the distinct values in the population. A named draw keeps its nominal type. A correction policy applies at writes. It does not change the probability of a value. Empty and unbounded integer populations are errors, including one-sided ranges over all integers or a cofinite base. A one-sided range on a bounded base remains unsupported. [Counted, composite and weighted draws](draws-v050.md) are available for finite supported populations.

```sh
kakoi run examples/die.koi
KAKOI_TEST_RANKS=3 kakoi run examples/gapped.koi --interpret
KAKOI_TEST_RANKS=3 kakoi run examples/gapped.koi -O3
```

The first command prints a value from 1 through 6. The next two print `2`, the value at zero-based rank 3 in `-4, -3, -2, 2, 3, 4`. Boolean ranks 0 and 1 select `false` and `true`.

KIR lists each distinct population once. Each executed `draw @populationN` requests a fresh choice in source order, even if its result goes unused. Reading a binding reuses its value. Skipped branches, skipped operands and empty loops consume nothing. The interpreter and linked runtime start a new stream for each execution. Checking, building and emitting KIR never sample.

The [sampler](../crates/core/src/sampling.rs) uses arbitrary-precision ranks and normalized integer intervals. By default, for a population of size N greater than one, it reads OS entropy from `/dev/urandom` on Unix or `BCryptGenRandom` on Windows, keeps the number of bits needed for N − 1 and retries with fresh bytes if the candidate is at least N. A singleton needs no random bits. An entropy failure stops execution with `ChoiceUnavailable`.

For tests without `--seed`, set `KAKOI_TEST_RANKS` to a comma-separated sequence of unsigned ASCII decimal ranks. Each draw consumes one entry, including a singleton. An empty variable supplies zero entries. A missing entry raises `ChoiceExhausted`. A malformed field (including an empty field) or a rank outside the current population raises `InvalidRank`. Unused entries have no effect. The test stream never falls back to random bytes. Rust callers can pass `Choices::from_ranks` or `Choices::from_reader` to `Program::interpret_with` to control the stream directly.

Both engines flush earlier output on a runtime failure, omit the failing print and stop. The CLI exits with status 1 and reports `Kakoi runtime error` followed by the reason. With JSON diagnostics, `kakoi run` uses the version 1 `DriverError` record. Output failures take precedence.

### Finite sampling and exact odds

`n?T` performs `n` independent draws with replacement and returns an `array<T>`; `0?T` consumes no choices but still requires an eligible finite `T`. A single draw of a finite string, array or record is uniform over its distinct values satisfying all constraints, including array uniqueness. Enumeration and filtering must fit the compiler work budget or checking returns `ResourceLimit`.

Enum variants may carry a positive `@weight(n)`; an omitted weight is 1. Direct enum draws, including counted draws, sample by admitted weights. One aggregate draw remains uniform over complete values, regardless of component weights. A whole-type `=> random` policy keeps a valid candidate unchanged and draws once for an invalid candidate. Its destination must have a proven finite, nonempty population. The [language reference](language-specification.md#drawing-values) defines the exact ranking and eligibility rules.

`odds { ... }` computes a `rational` at check time. It contains zero or more `let` bindings and one final Boolean expression without a semicolon. It enumerates each reached draw rank, multiplies path probabilities and sums successful paths. Short-circuited draws do not branch. Captured runtime draws, failing paths and implicit random corrections are rejected. The exact model has a 100,000-path and 64-choice budget; exhaustion reports `ResourceLimit`. See [exact probability](language-specification.md#exact-probability) and the [draw guide](draws-v050.md) for further conditions.

### Integer family transitions

`family F is A | B;` declares a tagged integer family of at least two distinct member types with nonempty, disjoint domains. A member policy such as `overflow => evolve(B);` routes an out-of-domain candidate to a listed member. The transition graph must be connected, and a standalone member binding cannot change member this way. A family binding retains its family type while its active tag changes; `typeof(value)` returns that tag's declared name. A cycle in one update fails before commit. The [type transition rules](language-specification.md#type-transitions) specify origin checking, routing order and family constraints. Lifetime attributes remain outside this compiler subset.

### Replay a five-turn battle

Run [battle.koi](../examples/battle.koi) from the repository or the extracted archive with its matching compiler. Both commands print the same lines.

```sh
kakoi run examples/battle.koi --seed 2026 --interpret
kakoi run examples/battle.koi --seed 2026 -O3
```

```text
Turn 1 damage 4 HP 21
Turn 2 damage 6 HP 15
Turn 3 damage 5 HP 10
Turn 4 damage 2 HP 8
Turn 5 damage 1 HP 7
Survived
```

The loop visits turns 1 through 5. While HP is positive, `?Damage` draws one value from 1 through 8. `Damage` and `HP` are distinct nominal types. `base(hit)` exposes the integer for subtraction. Writing the result back to `hp` clamps it to 0 through 25. The printed damage is the original roll, even when the last hit exceeds the remaining HP.

To force four maximum hits, run `KAKOI_TEST_RANKS=7,7,7,7 kakoi run examples/battle.koi --interpret`. HP falls to 17, 9, 1 and 0. Every remaining turn prints its number and `KO` without consuming another choice. At the end the program prints `Defeated` if HP is zero, otherwise `Survived`.

#### Seed contract

- Use `kakoi run FILE --seed N` or `kakoi run --seed N FILE`. Supply one separate argument containing ASCII decimal digits from `0` through `18446744073709551615`. Leading zeros are allowed. Signs, whitespace, separators, hexadecimal, `--seed=N`, missing values, repeats and use on other commands give a usage error (exit 2) before file access. Choose either `--interpret` or one optimization level. Native execution defaults to `-O0`.
- With the same compiler version, matching runtime and unchanged program, the same seed reproduces the sequence of choices, output and program failures across both engines and all four optimization levels. It takes precedence over `KAKOI_TEST_RANKS`. Without either setting the program uses system randomness. Pure expressions and skipped paths leave the stream unchanged. Checking still covers all possible candidates.
- Each run starts a fresh SplitMix64 stream from the unsigned seed. Each step increments the state by `0x9e3779b97f4a7c15` modulo 2⁶⁴ before mixing. The [implementation](../crates/core/src/sampling.rs) emits each word least significant byte first, preserving unused bytes between requests. The sampler reads each candidate as big-endian, masks excess high bits and retries rejected candidates. A singleton consumes no bytes.
- The interpreter and native `run` initialize the same stream. The seed does not affect ordinary builds. Replay is for repeatable experiments. A fixed seed determines one sequence. Even across all seeds, a population larger than 2⁶⁴ has values that cannot occur on the first draw. A recorded choice trace can replay across execution modes; see [choice traces](#choice-traces).

#### Choice traces

Set `KAKOI_TRACE_OUT=choices.trace` to record an execution, then set `KAKOI_TRACE_IN=choices.trace` to replay it with `kakoi run FILE --interpret` or any native optimization level. A linked executable uses the same environment variables. The trace takes precedence over `--seed` and test ranks. `KAKOI_TRACE_OUT` records whichever choice stream was selected. Checking and building do not consume choices or create a trace. An odds calculation is performed at check time and does not consume or record live choices.

The UTF-8 format begins with `KAKOI-TRACE-2` on its own line, followed by `program:` and 16 lowercase hexadecimal digits for a 64-bit FNV-1a fingerprint of the exact compiled source bytes. Each remaining line contains lowercase hexadecimal bytes for the population encoding, a colon, and a zero-based decimal rank. The population encoding distinguishes Boolean from integer sets and records the exact ordered interval runs. Every executed choice has one line, including singleton, counted, aggregate, weighted enum, and random correction choices. Short-circuited and otherwise skipped draws have no line. Replay validates the program fingerprint, population and rank; a different source (including nominal type declarations) or malformed entry reports `InvalidRank`. An exhausted stream reports `ChoiceExhausted`. Unused entries are rejected when execution finishes. The fingerprint is a replay compatibility check, not a security hash or proof of provenance. This versioned format is intended for matching compiler and runtime versions; future revisions may introduce a new header. A trace is for reproducible execution and does not replace operating system entropy for security-sensitive randomness.

### Finite integer loops

Run [sum.koi](../examples/sum.koi) with `kakoi run examples/sum.koi` or add `--interpret`. Both print `8385`.

```kakoi
fn sum() -> int {
    let mut total: int = 0;
    for (i in int[1..129]) {
        total += i;
    }
    return total;
}
fn main() {
    print(sum());
}
```

In `for (i in T)`, the immutable binding has type `T`, including any nominal identity. Use `base(i)` to obtain the underlying integer when `T` is an integer type. The loop visits each distinct admitted value in specification order: numbers ascend, strings and arrays use length then lexicographic order, and records use field-name order. For example, `int[3..5 | -2 | 4..6]` visits −2, 3, 4, 5 and 6. An empty set such as `int[5..3]` leaves the entry state unchanged. Its body still needs to pass structural and closed constant checks. Infinite domains such as `int`, `int[1..]` and unrestricted `string` fail with `InvalidDomain`. A one-sided integer range on a bounded base is finite when that base supplies a finite cover. The checker uses a known binder type for structural checks even if enumeration is unavailable.

The [checker](../crates/core/src/check/loops.rs) tracks exact values in enumeration order. Each iteration sees the previous iteration’s writes. Nested loops use the same rule. After the last iteration, the next statement sees the final values. A failed write that depends on the current rank is a phase 7 error at the destination.

Both engines reuse one KIR body. For non-integer domains, a checked catalog carries the next value. The back edge also carries the outer variables the body can assign. An unchanged value only travels along edges where it is needed. At a gap the loop jumps to the next interval. The last rank exits directly. Empty bodies and bodies that only print literals or bindings have identical static obligations at every rank. The checker verifies them once even for huge domains. Every print still runs at execution time.

### Integer sets and membership

```text
type A is int[1..10];
type B is int[5..15];
type OnlyA is A \ B;
type Slots is OnlyA | int[7 | 10..12];
type Hour is int[0..23] => wrap;

fn main() {
    print(Slots::size, Slots::min, Slots::max);
    print(4 in Slots, 5 in Slots, 7 in Slots);
    print(24 in Hour, Hour(24), "海🌙" in string[len: 2]);
}
```

This prints `8 1 12`, `true false true` and `false 0 true` on separate lines. Intersection (`&`) and difference (`\`) have equal precedence and group to the left. Both bind more tightly than union (`|`). Use parentheses to change the grouping. A set operation creates an unnamed strict destination. A declaration gives its result a fresh name and defaults to strict even if an operand wraps. Grouping a single name preserves its identity. A direct refinement keeps that identity and checks the intersection strictly.

The [integer set representation](../crates/core/src/integer_set.rs) merges adjacent ranges and overlaps, discards reversed ranges and preserves holes. It stores boundaries and supports ascending zero-based rank selection without enumerating the domain. `int` denotes every mathematical integer. Subtracting a finite set from it leaves an infinite set whose membership is still decidable.

Integer points and closed endpoints must be integer constants, even in an alternative removed by a later set operation. The checker resolves aliases before checking the literal category.

Metadata uses the type namespace even when a local has the same spelling. `T::size` yields an unnamed integer. `T::min` and `T::max` carry the name of `T`. An empty integer set has size zero. Querying either extremum of an empty set or requesting unavailable metadata on an unbounded integer set reports `InvalidDomain`. Finite domains of booleans, characters, finite rational points, bounded strings, arrays and records also support exact size and attainable ordered extrema. Strided integer ranges support direct enumeration, and counted draws require a finite supported population. Predicates filter a finite candidate cover in source order; a required failed predicate propagates. Unknown finiteness reports `MissingEvidence`, and exhausted compiler work reports `ResourceLimit`.

Membership observes its operand once, compares compatible base values across nominal names and returns an unnamed Boolean. The target never corrects the input. A pending arithmetic value is tested directly. For a string, `len` counts Unicode scalar values. The KIR operations `ScalarCount`, `Between` and `Either` share the saved operand or the pure comparisons derived from it. Source `||` continues to short-circuit.

### Characters and strings

```kakoi
type Kana is char['あ'..'ん' | 'ー'];
type Source is string[len: 5..20, suffix: ".koi"];
type Label is Source[prefix: "海", bytes: 7..10];

fn main() {
    let first: Kana = 'あ';
    print(first, base(first) < 'ん', 'ー' in Kana);
    print("海.koi" in Label, "海🌙.koi" in Label);
    print("ハ" in string[len: 1, bytes: 3]);
}
```

The output is `あ true true`, `true false` and `true` on separate lines. The moon adds four UTF-8 bytes, so the second filename occupies eleven bytes.

A single-quoted literal must decode to one Unicode scalar. For example, `'\u{0}'` and `'🌙'` are characters. The type checker keeps characters distinct from integers and strings. Use `base` to remove a nominal name before converting between named character types. Character writes are strict. A reversed range is empty. The scalar after U+D7FF is U+E000. Character domains support union, intersection and difference; their exact size and attainable extrema are available.

Both `len` and `bytes` accept a nonnegative count or a closed interval with nonnegative integer endpoints. `chars` accepts a character-domain expression and checks each Unicode scalar in order. `pattern` matches the entire sequence using the specified regular subset, including newline for `.`. The compiler checks inherited constraints before local ones. Within each list, each name may appear once. Checks follow ASCII order (`bytes`, `chars`, `len`, `pattern`, `prefix`, `suffix`). Every condition must hold. Prefixes and suffixes match exact stored sequences, including embedded NULs, without normalization or case folding. The empty prefix and suffix match every string. Membership uses the saved operand, and writes report the first failing condition.

The compiler distinguishes invalid declarations from features outside this subset. A character range with `step`, a character endpoint in a byte count, or a negative count endpoint produces `InvalidDeclaration` (exit 1), including in an unused declaration. Open character ranges are supported. A valid strided integer count produces `UnsupportedCore` (exit 3).

### Integer boundary policies

The short forms `=> clamp`, `=> bounce` and `=> wrap` apply in both directions. A policy block can select independent `underflow` and `overflow` actions. `respawn(c)` replaces any invalid candidate with a declaration-time checked constant in the short form, or only the selected direction in a policy block. A pure custom expression can read the original candidate as `value`; its result is checked once against the complete destination before the write commits. A longer expression containing a user-defined `respawn` call uses ordinary function lookup. The checker evaluates at most 256 possible integer inputs to a pure helper in a custom correction; a larger finite image reports `ResourceLimit`. A pure helper outside the closed evaluator's statement subset, such as one containing a `for` loop, also reports `ResourceLimit` instead of declaring the correction invalid. Unbounded input can still require explicit evidence. Interior gaps and failed predicates do not select a directional action.

The checker normalizes the integer set first. A single finite closed interval qualifies for the three built-ins, including a singleton. A new named type defaults to strict checking, even when its base has a policy. Strict checking allows gaps and empty sets. Duplicate directions, invalid reset constants and custom results outside the destination produce an error without committing the write.

For these three corrections, a supported type that fails the interval requirement produces `InvalidPolicy` at the policy name, even for an unused declaration. Examples include `int`, `int[1|4]`, `int[1..0]`, `bool`, `string`, `float[0.0..1.0]` and `int[0..]`.

```kakoi
type Level is int[0..10] => clamp;
type Position is int[0..10] => bounce;
type Dial is int[0..10] => wrap;
type Health is int[1..100] {
    underflow => respawn(50);
    overflow => clamp;
};
type Money is int[0..10000] {
    underflow => 0;
    overflow => value / 2;
};

fn main() {
    print(Level(13), Position(13), Dial(13));
    print(Level(-3), Position(-3), Dial(-3));
    print(Health(-1), Health(101), Money(-1), Money(15000));
    let mut x: Level = 9;
    x = x + 4 - 4;
    print(x);
    x += 4;
    x -= 4;
    print(x);
}
```

The first two lines are `10 7 2` and `0 3 8`. A clamp stops at the nearest endpoint. A bounce reflects the remaining distance at each endpoint. A wrap crosses to the opposite endpoint on the next step. All three preserve values already in range. For a singleton they always return its sole value.

The last two lines are `9` and `6`. The first assignment keeps the intermediate sum exact. The two compound assignments finalize separate writes, so the second starts at 10. A constructor also finalizes its argument. Comparisons, membership and `base` can observe a pending value before correction. A policy cannot convert a different nominal type.

For `bounce` with positive interval width `d = upper - lower`, the runtime reduces the offset from the lower endpoint modulo `2*d` and folds the second half of that period back toward the lower endpoint. It uses arbitrary-precision integers and skips whole periods in one operation. The [native tests](../tests/native.py) compare both engines against stepwise reflection at all four optimization levels.

## Format a program

Use `kakoi fmt [--check] [--declarations] [FILE|-]` on a complete program or add `--declarations` for a fragment accepted by `check --declarations`. Both validation passes use the selected mode. Omit the path or pass `-` to read standard input and write formatted UTF-8 to standard output. Pass a path to update that file in place. Prefix a path beginning with a dash with `./`.

```sh
printf '%s\n' 'fn main(){print(1+2);}' | kakoi fmt -
kakoi fmt --check examples/clock.koi
```

The first command prints the following program. The second succeeds silently.

```kakoi
fn main() {
    print(1 + 2);
}
```

`--check` never writes source. It returns 0 for an unchanged program and 6 if formatting would change the input. Both results are silent. Invalid input, unsupported features, resource limits and I/O failures retain the [usual exit codes](#results-and-limits). Use `--diagnostic-format=json` for machine-readable errors.

The formatter indents blocks with four spaces and emits LF between lines. It keeps the spelling and order of tokens and comments, including escapes, parentheses and semicolons. It keeps inline comments inline and standalone comments on their own lines. It may remove blank lines around comments. The contents of comments and literals stay unchanged. Before emitting changed text it scans and checks it again, compares the token stream and verifies that a second pass gives the same bytes. It never runs the program or consumes a draw.

File mode accepts regular files and refuses symbolic links. Changing a file requires a writable file with a single hard link and a writable parent directory. The formatter writes and syncs a temporary file in that directory, copies the permission bits, checks the original again and renames the new file over it. An error before replacement leaves the original intact. An unchanged file keeps its inode. A replacement gets a new inode and may change ownership or extended metadata. Avoid concurrent edits. Use standard input for a preview.

## Interactive sessions

Run `kakoi repl` without arguments. Supply declarations, statements and expressions directly. The driver reads lines until an entry is complete. It displays prompts on stderr only when both input and stderr are terminals. Piped input produces just program output and expression results on stdout.

```sh
kakoi repl <<'KOI'
type Hour is int[0..23] => wrap;
let mut h: Hour = Hour(22);
for (i in int[1..3]) {
    h += 1;
}
h
let roll: int = ?int[1..6];
roll == roll
KOI
```

The session prints `1` and `true` on separate lines. Each expression displays its value using the same format as `print`. Declarations and assignments are silent. Put type and function declarations first within an entry. Terminate type declarations with a semicolon. A final top-level expression, binding, assignment or print call can omit its semicolon. Nested statements follow the usual file grammar. Continue an unfinished expression, block or block comment on the next line. Write `} else {` together because a complete entry runs immediately.

Define functions before calling them, or put mutually recursive definitions in one submission. For example, enter `fn twice(n:int)->int{return n+n;}` and then `twice(21)` to display 42. A bare void call displays no extra result. Functions have module scope and cannot capture session variables. The session owns the implicit entry point, so declaring `main` or returning from the submission itself is rejected. A return inside a function exits only that call.

The parser, checker and interpreter process one entry at a time. Bindings in the same scope must have different names. A nested block can shadow an outer binding. The session retains types, mutability, constraints and the **concrete values** of successful entries. It checks those declarations again with the new input under the compiler work limits. Earlier initializers, draws and output never run again. A later entry can use the observed result of a draw. A single file must pass checking for all possible draws.

- A rejected entry consumes no draws, produces no program output and leaves the previous bindings intact. Diagnostic locations refer to the current entry.
- A runtime failure discards every binding and assignment from that entry. Output already written and choices already consumed remain observable. The session continues after either kind of error.
- Between entries, type `:reset` on its own line to clear types, functions and bindings and start a fresh choice stream. This also restarts any test ranks. Use `:quit` or EOF to finish. EOF during an incomplete entry reports an error.
- The process returns 0 for a clean session, 1 if any entry failed even before a reset, 2 for invalid options and 5 for a fatal I/O or internal error. The session uses English text diagnostics. It requires no native toolchain.

## Diagnostics

Both tools default to English on stderr. A source diagnostic includes the original path, a one-based line and byte column, a stable code, a zero-based half-open byte span and a reason. For example, checking a file containing `fn main(){let mut hour:int[0..23]=24;}` produces the following output.

```text
example.koi:1:19: ConstraintViolation [bytes 18..22]: 'hour' requires int[0..23], got value 24
  | fn main(){let mut hour:int[0..23]=24;}
  |                   ^^^^
```

The underline uses display cells. The excerpt expands tabs to four-cell stops, omits CRLF terminators, replaces invalid UTF-8 and control characters, and clips long lines around the start of the span. An empty span has one caret. These display choices never change byte coordinates. The renderer emits no terminal styling. Text diagnostics replace control characters, Unicode line separators and bidirectional formatting controls in paths and excerpts. JSON retains the supplied Unicode path.

For parsed scalar programs, `kakoi_core::check_all` returns either a verified program or a nonempty list of diagnostics. The existing `check` API returns the same first error. Independent declarations, statements and operands are checked in one invocation. A failed binding reserves its name without supplying a value. A failed assignment cannot supply stale facts to later expressions. A conflicting declaration cannot supply a type or a payload, but its independent checks still run. Duplicate entry bodies have separate scopes. During recovery from an invalid entry signature, parameter names are reserved without assuming any argument values. No rejected program proceeds to interpretation, artifact emission or native execution.

The [primary diagnostic rules](language-specification.md#primary-diagnostic) order failures by phase, byte start, byte end, zero-based loop ranks from outermost to innermost, then code order. A failure on one path leaves other paths free to reach later ranks. For the same code and location, the first failing rank leads the related notes in text and JSON. Distinct details from later failures appear under that same diagnostic. An error involving a mutable read can belong to reachable flow even when the stored number is known. An independent closed error takes precedence. Decoding, scanning, parsing and unsupported syntax may stop checking before semantic diagnostics can be collected.

### Explain a code or check in Japanese

Run these commands from a source checkout. The first command intentionally reports a constraint violation and exits with 1. The second needs only the installed driver.

```sh
kakoi check examples/scalars/rejected/strict.koi --lang ja
kakoi explain ConstraintViolation
```

`kakoi explain CODE` writes an English explanation and a complete, checkable example to stdout. Names are case-sensitive. Use the code alone, without the location or surrounding punctuation. The built-in reference covers the [source diagnostic registry](../crates/core/src/lib.rs), including unsupported features, incomplete checks and internal errors. It also covers `UsageError`, `DriverError` and the runtime reasons `InvalidRank`, `ChoiceExhausted`, `ChoiceUnavailable` and `RecursionLimit`. A sample for a tool failure is a small input to retry. It cannot repair a broken installation. No network, source checkout, LLVM or external help reader is needed. Unknown codes and malformed requests exit with 2. An output failure exits with 5.

`kakoi check` accepts one `--lang en` or `--lang ja` after the command, before or after the filename. English is the default regardless of the process locale. Japanese changes the human-readable heading, cause, related notes and hint. It preserves diagnostic order, codes, byte coordinates, source excerpts, underlines and exit status. Redirected diagnostics still use stderr without styling. Checking never forwards a language option to the native tools. The other commands and `kakoic` do not accept it.

Use separate arguments. Unknown languages, missing values, repetitions and `--lang=ja` are usage errors (exit 2). Usage and command help stay in English. The JSON renderer takes precedence over language selection and keeps the original English fields, even when reporting an invalid option.

### JSON diagnostics

Add `--diagnostic-format=json` to a file command. The flag selects JSON even if an earlier argument is invalid. In `kakoi build` and `kakoic`, the argument immediately after `-o` is a literal output path. To pass a source filename starting with `-`, prefix it with `./`, including when the name contains non-UTF-8 bytes.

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
| `evidence` | Object with string fields `destination`, `expected` and `actual` for failed writes when available, otherwise `null`. Length checks report Unicode scalar counts for `len` and UTF-8 byte counts for `bytes`. |
| `related` | Array of same-file notes, each with a `span` and `message`. Empty when no notes apply. |

## Results and limits

`kakoi check` is silent on success. Both tools accept `--help` and `--version`. Diagnostic lines include a one-based line and byte column, a code and a zero-based half-open byte span.

| Exit | Meaning |
| --- | --- |
| 0 | Success |
| 1 | Invalid source in the supported subset or a runtime failure during execution |
| 2 | Invalid command line |
| 3 | Unsupported core feature or disabled extension |
| 4 | Compiler work budget exhausted |
| 5 | File, toolchain, linking or internal error |
| 6 | `kakoi fmt --check` would change the source |

Native `run` forwards the program's exit status. A signal termination maps to 5. A reported stdout write or flush error exits with status 5 in a linked executable, `kakoi run` and `kakoi run --interpret`. Both tools also use 5 when writing `--help` or `--version` fails. Each reports the underlying I/O error on stderr when available. A secondary stderr failure preserves the original status. On Unix the generated entry point ignores `SIGPIPE` so writing to a closed pipe reports a broken pipe through this same path; Windows reports ordinary write errors.

For programs with draws, the checker allows 4,096 distinct alternatives at a branch join and 4,096 alternatives during Boolean expression evaluation. It shares 1,048,576 units across flow operations, including visits per path, copying and merging frames, set operations and remainder analysis. If the checker reaches a limit, a primary error established by the structural pass or an earlier completed statement still takes precedence. Otherwise it reports `ResourceLimit` without dropping candidates.

The current work budgets are 262,144 tokens including separators, 65,536 decimal digits per literal, 64 recursive levels each for expressions, types and statement blocks, a tree height of 128, 1,048,576 magnitude bits per computed integer and 67,108,864 cumulative integer bits. The cumulative budget includes the cursor and carried integer parameters on each checked rank. For symbolic paths it counts each carried integer’s lower and upper bounds, counting a singleton once. Scope forks allow 1,048,576 copied binding slots. Block lowering allows 1,048,576 units for edges and arguments across all passes, including propagation around cycles. Loop checking allows 65,536 explicit rank transfers and 1,048,576 visits to statements and expressions inside nonempty loops per program. Nested loops share these limits. Summarized and skipped paths do not consume explicit ranks. A definite return stops further iterations during diagnostic recovery. The compiler checks closed errors in unreachable source after an explicit return. Exhaustion reports `ResourceLimit` (exit 4) without emitting a partial program. Domain operations share a budget of 1,048,576 units. A set scan costs one unit plus one per boundary and one per complete 64 magnitude bits in each boundary. Combining sets charges both inputs. Membership lowering charges twice the target cost. Character ranges use the same boundary costs. String refinements charge for inherited and new rules. Each rule check costs three units plus one per complete 64 combined endpoint bits for counts, or one unit plus one per eight affix bytes. Set algebra does not charge for each represented integer. Loop checking reuses normalized type expressions across ranks. It charges for scanning the set, plus one unit and one per carried destination for each checked body and interval gap. When the domain budget runs out, checking stops. An earlier name or declaration failure remains primary only if no unvisited declaration or body can precede it. Otherwise the compiler reports a single incomplete check. These implementation limits never authorize truncation or alter the language's integer type.

## Test

```sh
sh scripts/check.sh
```

The script checks formatting, runs Rust tests, installs a release build into a temporary prefix and runs [black-box conformance tests](../tests/conformance.py) with Python 3.9 or later. The clock is compared byte for byte with the specification. Fixed expectations and independent Python integer calculations supplement interpreter/native comparisons because both paths share scalar operations. The [Coq verification record](type-safety.md#proof-boundaries) concerns the formal models. The Rust compiler and generated machine code have no corresponding proof yet.

### Reproducible generated checks

The test generators use seed 317 by default. Their `KAKOI_SEED` setting is independent of `kakoi run --seed`. The [front-end suite](../crates/core/tests/properties.rs) runs 256 bounded iterations, each with a generated scalar program, one mutation, a byte string and an independently generated valid program. It checks contiguous token spans, a unique end token, invalid UTF-8 ranges, deterministic diagnostics, KIR verification and execution for accepted programs. The valid program must succeed and match a separate Rust `i128` calculation for arithmetic, wrap and comparison. Separate boundary tests exercise the token, digit, expression-depth and integer budgets. [Backend tests](../crates/llvm/tests/boundaries.rs) check rejection before observable output. After installation, the script explicitly runs the LLVM-dependent test that links hand-built KIR for division and remainder by zero at all four levels.

Five more generators use the same iteration bound. They compare small integer sets and ranks with enumerated values, test guarded writes with all nine input ranks, and check clamp and bounce against independent calculations. Nested loops use sorted distinct points. Lowering a counter's upper bound by mutation checks the first failing pair of ranks. The Unicode generator compares raw UTF-8 with escaped affixes and changes the byte constraint to force rejection. A depth mutation crosses the parser limit. Fixed tests select ranks across a gap of 2⁴⁰⁹⁷ integers without enumerating it and check clamp and bounce at endpoints of ±2⁴⁰⁹⁶.

On failure these five tests report both the original seed and the generator state for a single iteration. Run the failing test with that state as `KAKOI_SEED` and `KAKOI_CASES=1`. For set disagreements the runner also removes redundant intervals while keeping the operation and failure category. For source cases, reduce the printed input by hand and preserve the failing rank or diagnostic before adding the regression. A larger front-end run uses the following command.

```sh
KAKOI_SEED=20261221 KAKOI_CASES=2000 cargo test --locked -p kakoi-core --test properties
```

The [installed native suite](../tests/native.py) runs 24 generated arithmetic rows against the interpreter and all four optimization levels. Expected sums, differences and products use Python integers. The quotient uses nonnegative floor division followed by sign restoration, the remainder uses `a - q*b`, and wrap uses the positive interval width. The suite also exercises embedded NULs, print order, failure behavior and temporary-directory cleanup.

For a longer run from the repository root, use the same toolchain as CI.

```sh
KAKOI_SEED=20261221 KAKOI_CASES=20000 KAKOI_ARITH_CASES=320 sh scripts/check.sh
```

Use a nonzero unsigned 64-bit seed. Front-end iterations range from 1 to 100,000 and arithmetic rows from 1 to 4,096. Repeat a failing run with the same seed and counts. Preserve the seed, iteration, original bytes and expected result in the test report. Reduce the input while preserving the disagreement, then commit the smallest reproducer and expected behavior as a fixed test. A deterministic case written by hand has no random seed.

| Fixed regression | Seed | Minimal input and required result |
| --- | --- | --- |
| Empty instruction span | Hand-written | A single integer constant at `0..0` fails verification before either backend writes anything. |
| Arithmetic failure | Hand-written | Integer registers 1 and 0 followed by `Div` or `Rem` pass structural verification and stop at `ZeroDivisor`. |
| Unstable module path | Hand-written | Dump the same clock twice at the default level and explicit `-O0`. The LLVM text must match, with no private build path. |
| Empty link output | Hand-written | A driver returns success with an empty executable. Both `doctor` and `build` exit with 5 and leave earlier artifacts intact. |
| Buffered output | Hand-written | Print `1` before `1/0` in KIR. The buffered writer must receive `1` and LF before `ZeroDivisor`. A broken flush must surface its I/O error. |
| Incomplete module | Hand-written | A target triple alone passes LLVM verification. Reject the missing `main` before publishing any native artifact. |
| Incomplete code generation | Hand-written | Keep only the first 64 bytes of assembly or an object. Reject the missing entry label or section table and preserve the destination. |
| Invalid link | Hand-written | Link with `-shared`, use an unmapped entry address, truncate to 64 bytes or remove owner execute permission. Both `doctor` and `build` must exit with 5. |
| Incomplete diagnostics | Hand-written | Use a file as `TMPDIR` with missing `CC` and runtime paths. Report all three failures. A newline in a driver name must stay within one row. |

### Differential execution

With the installed commands on `PATH`, run the same two suites used by `sh scripts/check.sh`.

```sh
python3 -B tests/scalar.py
python3 -B tests/differential.py -v
```

The [differential suite](../tests/differential.py) checks 216 paths through a three-iteration loop. On each iteration two negative steps skip a Boolean draw and two positive steps each have two possible Boolean outcomes. An independent model computes the UTF-8 output and walks each boundary one unit at a time. Five more streams check output order and failures. Seed 35 forces a zero divisor during the second iteration of the effect test.

The interpreter and each native level from `-O0` through `-O3` must match the same stdout bytes, stderr bytes and exit status. Fixed ranks allow reuse of one binary per program and level. The seed case exercises the driver's temporary executable. The suite requests verified KIR, checks the source byte offset and population of each static draw and requires an exit instruction. It checks the LLVM target, main definition and presence of a draw call before verifying each emitted module with `opt`. A disagreement includes the program, level, tool versions and replay commands.

### Scalar coverage map

[Scalar cases](../tests/scalar_cases.py) pair individual v0.3.0 clauses with literal source bytes. Each case inherits executable mode and an empty extension set. Expected verdicts, ordered diagnostic phases, codes and spans, stdout bytes and termination come from the rules. The first diagnostic is the required primary. Additional records in this map pin the compiler’s recovery behavior for these inputs. For example, the `phase-order` case retains the small program where a later unresolved name outranks an earlier division by zero. The `invalid-range` case records a compiler span error corrected to point at the bracketed clause.

The [expanded cases](../tests/expanded_cases.py) add a positive, negative and boundary case for each of 20 feature groups. Inputs include exact ranks or a seed where execution needs draws. Other cases receive an empty test stream so an unexpected draw fails. Nested diagnostic cases also pin the primary loop rank. The installed inventory has its own digest over the sources, configuration, outcomes and untested entries. Review any change to this inventory before updating `INVENTORY_SHA256`. The [Rust and Coq comparison](release.md#shared-checker-evidence) has a separate inventory and digest.

The original `if` and pattern probes now execute; `odds` requires its explicit extension profile. Counted draws, strided loops and open character ranges are supported. The depth probe reaches a work limit. The [function cases](../tests/function_cases.py) check the same fragment as both a valid declaration and an invalid executable. Accepted executable function fixtures run under the interpreter and native `-O0` through `-O3`.

[The runner](../tests/scalar.py) checks each verdict, validates the complete JSON Lines response for rejected cases and compares each accepted program separately with both interpreted and native execution. CI reports 130 passing judgments, three unsupported probes, one work limit and one untested obligation when all expectations match. Disagreements fail the run. An unsupported probe checks a compiler boundary and earns no language coverage. The map covers selected clauses of the scalar subset. It does not measure coverage of the entire specification.

On disagreement, keep the minimal source and original expectation in the map. The report identifies the failing boundary and prints the input bytes. Check the cited clause before classifying the cause as a compiler, runtime, test or specification defect. A change to a versioned expectation requires a reviewed rule change or a documented test correction.
