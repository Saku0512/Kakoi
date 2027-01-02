# Changelog

Compiler versions follow [Semantic Versioning](https://semver.org/). The [language specification](docs/language-specification.md) has its own version and release history.

## Compiler v0.5.0 (candidate)

- Add finite set enumeration and algebra, counted and composite draws, weighted choices, sampling without replacement, random replacement, exact `odds` and integer family transitions within documented limits.
- Record and replay choices and run the specification's five-turn attack in the interpreter and native backends.
- Qualify scalar and aggregate native optimizations against the v0.4.0 baseline. Document the current LTO boundary and proof limits.
- Add managed `kakoi upgrade` and stable-version notifications. Select the Windows MSI user PATH feature by default.
- Extend the seven native SBOMs with file SHA-1 and SHA-256, Cargo PURLs, resolved dependency paths, external system requirements and release provenance; scan each SBOM for known vulnerabilities.
- Continue targeting language edition v0.3.0. The `odds` extension requires explicit activation.

## Compiler v0.4.0

- Add checked signed and unsigned fixed-width integers, exact rationals and IEEE 754 binary64 values with explicit cross-category conversions and stable output.
- Add open and strided ranges, independent underflow and overflow actions, checked `respawn` constants and pure custom corrections.
- Add arrays, checked indexing, length, ordering and uniqueness constraints, and atomic nested record/array updates that preserve the original value on failure.
- Ship exact prorated-charge and grouped-booking examples. Exercise accepted and rejected scenarios from every installed archive in the interpreter and native `-O0` through `-O3`.
- Extend the shared Rust/Coq corpus to 196 inputs: 194 comparable results agree exactly, with one documented unsupported case and one documented resource-limit difference.
- Qualify all seven native archives, the POSIX installer and Windows MSI with checksums, SPDX SBOMs, dependency and notice inventories, protected provenance, and versioned Pages.
- Continue targeting language edition v0.3.0. Compiler v0.4.0 does not create a new language edition or silently enable extensions.

## Compiler v0.3.0

- Type declarations now use `is`. Migrate `type Count = int[0..10];` to `type Count is int[0..10];`.

- Add nominal records with checked fields, field access, simple enums and aggregate flow facts across calls, branches and assignments.
- Add Unicode character-domain constraints and bounded whole-string patterns. Exhausted pattern work reports `ResourceLimit` instead of a mismatch.
- Add pure terminating `where` predicates for scalar and record types, including ordered base/field/predicate validation and guarded evidence for the original input.
- Ship and execute the reservation example and its failures through the interpreter, native `-O0` through `-O3`, installed archives and the shared Rust/Coq comparison.
- Publish bilingual, searchable and versioned documentation for the language subset, diagnostics and installation. Keep compiler v0.3.0 distinct from the independently versioned language edition v0.3.0.
- Add a verified POSIX `install.sh` flow for Linux and macOS and a per-user Windows x86-64 MSI. Qualify repeat installation, rollback, upgrade and removal while preserving an existing installation on failure.
- Retain seven target-specific native archives with checksums, SPDX SBOMs, dependency and notice inventories, provenance and protected publication gates. Windows packages remain unsigned and may trigger platform warnings.

## Compiler v0.2.0

- Verify all seven native distributions against their installed tests and publish them together with checksums, target-specific SBOMs and provenance through the [protected release workflow](docs/release.md#publication).
- Check signatures, calls and returns in every function body. Use [`kakoi check --declarations FILE`](docs/compiler.md#v020-function-front-end) for a declaration fragment without `main`. Executable commands still require `main`. Run scalar functions with recursion and early returns in the interpreter and native executables.
- Format fragments with `kakoi fmt --declarations` and define functions in the REPL. A valid function fragment used as an executable now reports `InvalidEntry` at EOF (exit 1).
- Ship [function examples](examples/functions.koi) with each target and compare selected function and fragment judgments with Coq.

## Compiler v0.1.0

The first native compiler targets a subset of language **v0.3.0** with no extensions enabled. The publication date is recorded on the [GitHub release](https://github.com/Saku0512/Kakoi/releases) when published.

### Compiler and runtime

- Check scalar programs with `fn main()`, named types, initialized bindings, reassignment, scalar expressions and `print`. Support integer intervals, strict writes, explicit `wrap`, `base` conversion and Unicode scalar length constraints.
- Use arbitrary-precision integers, division toward zero and length-delimited UTF-8 strings. Preserve embedded NUL bytes and output order.
- Run `kakoi check`, `build`, `run`, `run --interpret` and `doctor`. Emit KIR, LLVM IR, assembly, objects or executables with `kakoic`. Native optimization levels range from `-O0` (default) through `-O3`.
- Format checked programs with [`kakoi fmt`](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#format-a-program). The non-writing `--check` mode returns 6 when the layout would change.
- Evaluate scalar entries in [`kakoi repl`](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#interactive-sessions). Keep successful bindings and draws across submissions.
- Add [offline diagnostic explanations and Japanese check output](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#explain-a-code-or-check-in-japanese) with `kakoi explain CODE` and `kakoi check FILE --lang ja`.
- Report English source diagnostics and versioned JSON Lines records with byte spans, related locations and constraint evidence. Distinguish [source errors, unsupported features and work limits](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#results-and-limits).
- Resolve nested local names in branch and loop bodies. Check shadowing, initializer visibility, immutable writes and scope exit.
- Verify and run [typed KIR blocks](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#control-flow-blocks) with branches, joins and back edges in the interpreter and LLVM backend.
- Check [guarded writes and correlated branches](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#guarded-writes-and-correlated-branches) with `kakoi check` and `kakoi_core::validate`. Distinguish partial overlap from disjoint candidates. Report nested loop ranks in text and JSON diagnostics.
- Execute [single draws](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#single-draws) from finite integer sets and Boolean types in the interpreter and linked programs. Preserve evaluation order and binding reuse at every optimization level. Use `KAKOI_TEST_RANKS` to test exact choices.
- Replay single draws with [`kakoi run --seed N`](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#replay-a-five-turn-battle) in the interpreter and at native optimization levels `-O0` through `-O3`. Include the five-turn battle alongside the clock in the Linux archive.
- Compile [finite integer loops](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#finite-integer-loops) with a shared body and direct transitions between disjoint intervals. Check rank-dependent writes and propagate the final state.
- Compile nested `if`, `else if` and `else` arms and short-circuit `&&` and `||`. Check skipped operands and bodies for structural and closed constant errors.
- Support integer unions, intersections, differences, `::size`, `::min` and `::max`. Check scalar membership with `in` on the original value before any destination correction.
- Add [`=> clamp` and `=> bounce`](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#integer-boundary-policies) for contiguous integer destinations. Check eligibility at declaration and apply the policy when finalizing a write. The native link probe checks both new runtime symbols.
- Support Unicode scalar `char` values, ordered character ranges and strict character writes. Combine string `bytes`, `len`, `prefix` and `suffix` conditions in declarations, refinements and membership tests. See [characters and strings](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#characters-and-strings).

### Installation and verification

- Expand the [executable coverage map](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#scalar-coverage-map) and [generated checks](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#reproducible-generated-checks). Compare [control flow, boundary policies and draw effects](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#differential-execution) with independent expected results across both engines.
- Target Linux x86-64 with glibc. A [v0.1.0 source build](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#install-from-source) requires Rust 1.85 or newer and Cargo. Native compilation uses LLVM 19.1.7 and a system C linker driver. Debian 13 is the tested baseline.
- Ship [English](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/guide.md) and [Japanese](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/guide.ja.md) walkthroughs, their runnable and rejected inputs, and a [compatibility matrix](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compatibility.md). Verify the transcripts again after relocating the archive.
- Provide a [tutorial](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/tutorial.md), [benchmarks](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/benchmarks.md), a relocatable archive with the matching runtime and [candidate checks](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/release.md) with checksums and per-revision evidence.
- Test the installed tools, generated arithmetic, malformed IR, checked examples, native optimization levels and shared Rust/Coq inputs. Coq 8.20.1 and Python are used for verification. Linked programs need neither.

### Security

- Document [private reporting and verification](SECURITY.md) in English and [Japanese](SECURITY.ja.md). The [v0.1.0 English policy](https://github.com/Saku0512/Kakoi/blob/v0.1.0/SECURITY.md) and [Japanese policy](https://github.com/Saku0512/Kakoi/blob/v0.1.0/SECURITY.ja.md) preserve the release snapshot. Distinguish proof results from implementation tests and archive checks.

### Known limits

User-defined functions beyond `main`, explicit returns, non-integer loops, aggregates, patterns, lifetime features and probability are outside the [v0.1.0 compiler subset](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#supported-source). Work budgets can stop checking without a source verdict. The [shared checks](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/release.md#shared-checker-evidence) compare decisions, primary codes and byte spans on a fixed corpus. The [proofs](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/type-safety.md#proof-boundaries) concern formal models. End-to-end correctness of Rust, LLVM and generated machine code remains open.
