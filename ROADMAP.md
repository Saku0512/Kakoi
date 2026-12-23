# Kakoi compiler roadmap

[Language specification v0.3.0](docs/language-specification.md) · [Verification record](docs/type-safety.md) · [English README](README.md) · [日本語](README.ja.md)

**Status** · Compiler [v0.1.0](https://github.com/Saku0512/Kakoi/releases/tag/v0.1.0) is published for x86-64 GNU/Linux. The [current implementation](docs/compiler.md) supports the initial single-function language, including branches, finite integer loops and draws, constrained scalar values, characters and strings, CLI tools and the seeded [five-turn demo](examples/battle.koi). [v0.2.0 tracking issue #91](https://github.com/Saku0512/Kakoi/issues/91) covers reusable functions and seven native targets. See [release verification](docs/release.md) and the [compiler changelog](CHANGELOG.md).

Kakoi uses **Rust** for the compiler and runtime support, with **LLVM** for native code generation. The first release lets someone install Kakoi, compile a `.koi` file and run the executable without Coq. Each subsequent minor release adds a capability that users can exercise end to end.

| Compiler | What users can do | Release demonstration |
| --- | --- | --- |
| [v0.1.0](#v010) | Build native programs with branches, loops and finite integer draws | Replay a five-turn battle from a seed |
| [v0.2.0](#v020) | Write reusable functions and use native distributions on seven Linux, macOS and Windows targets | Sum 129 ranks in a function and run the installed example on each target |
| [v0.3.0](#v030) | Use fixed widths, rationals, floats and custom corrections | Guard a port number and catch an invalid money correction |
| [v0.4.0](#v040) | Validate patterns and structured data | Enforce a username policy and validate nested records |
| [v0.5.0](#v050) | Sample composite domains, weight enums and replay choice traces | Run the specification's five-turn `attack` program |
| [v0.6.0](#v060) | Check the full core with reproducible diagnostics | Match the core conformance cases across optimization levels |
| [v0.7.0](#v070) | Limit, move, borrow and expire values | Consume a ticket once across a function boundary |
| [v0.8.0](#v080) | Compute exact probabilities and evolve typed values | Compare dice models and route `Egg` through `Phoenix` |
| [v0.9.0](#v090) | Format, test and debug full-language projects across supported targets | Rebuild the same corpus from installed distributions |
| [v1.0.0](#v100) | Rely on a documented compatibility contract | Reproduce the release from a clean checkout and pass the release suite |

These are cumulative targets. A release is ready when its new checks and all earlier checks pass. Dates follow readiness. Each example exercises part of its release. The checklists below set the full acceptance criteria.

## Versioning and compatibility

The language and compiler have **independent [Semantic Versioning](https://semver.org/spec/v2.0.0.html) histories**. The official language edition is **v0.3.0**. The compiler starts at **v0.1.0** and targets that edition through **v1.0.0**. In particular, compiler v0.3.0 is the numeric milestone.

| Component | Public contract | Planned Git tag format |
| --- | --- | --- |
| Language specification | Source grammar, static decisions, diagnostics and observable behavior | `spec-vX.Y.Z` |
| Compiler and tools | Supported source editions, CLI, exit statuses, machine-readable diagnostics and documented runtime behavior | `vX.Y.Z` |

- Record both versions, the enabled extensions, target and LLVM version in compiler version output and test reports. A compiler release never promotes a language edition automatically.
- Before 1.0, group intentional compatibility changes into minor releases. Include a migration guide and before-and-after programs. Keep patch releases for compatible fixes, including corrections to documented miscompilations. Never replace a published artifact in place.
- Starting at compiler 1.0.0, use patches for compatible fixes, minors for compatible additions and majors for incompatible changes to the public contract. Document internal Rust APIs, Kakoi IR, runtime internals and LLVM IR dumps as unstable. Pair the compiler with a compatible runtime.
- If testing uncovers a problem in the specification, record the smallest example, affected clause and observed behavior. Publish a separately versioned correction when the rules change. Keep the v0.3.0 expectations available for regression testing.

## Implementation plan

The `kakoi` driver handles user commands. The `kakoic` compiler owns analysis and code generation. Keep LLVM types out of the parser, type checker and language diagnostics. Isolate LLVM calls in one Rust crate. Document ownership, lifetime and cleanup for each unsafe boundary, including error paths.

| Stage | Responsibility |
| --- | --- |
| Source and syntax | Preserve UTF-8 byte spans, parse complete files, retain trivia for formatting |
| Resolution and checking | Resolve declarations and nominal identities, compute flow facts, check writes and produce ordered diagnostics |
| Typed Kakoi IR | Represent branches, calls, pending values, checks, transfers, draws and commits explicitly |
| LLVM backend | Lower verified IR, verify LLVM modules, emit objects and invoke the target linker |
| Runtime | Provide exact numeric operations, text and aggregate storage, output, sampling, counters and a monotonic clock as their milestones land |

Use a Cargo workspace with a library entry point for checking in memory. Keep an executable interpreter for typed Kakoi IR as a test backend. It shares the front end with native compilation, so agreement between those paths tests lowering and execution. Use the specification and [Coq results](docs/type-safety.md#proof-boundaries) to check front-end decisions independently where possible.

## v0.1.0

### First native release and playable demo

[Install from source](docs/compiler.md#install-from-source) · [Clock source](examples/clock.koi) · [Battle source](examples/battle.koi) · [Conformance runner](tests/conformance.py)

**Deliverable** · Install the Linux x86-64 toolchain, run the clock, then play back a five-turn battle using a fixed seed. Write the demo in one `fn main()` using core language v0.3.0 with no extensions.

### Straight-line baseline

- Set up the Rust workspace, build and test automation, a pinned LLVM toolchain and a documented linker and runtime configuration.
- Implement UTF-8 scanning, byte spans, comments, literals, precedence, type declarations, `fn main()`, `let`, `var`, assignment, `+=` and `print`. Start with `int`, `bool`, `string`, closed integer ranges and string length. Use mathematical integer arithmetic from day one.
- Check nominal identity, mutability, initialization, scalar writes, strict ranges and `wrap`. Lower the supported operations to typed IR. Add an IR verifier, interpreter, LLVM object emission and native linking.
- Start a conformance runner with the clock and its negative cases. Ship `kakoi check`, `kakoi build`, `kakoi run` and version reporting. Let `kakoic` emit typed Kakoi IR, LLVM IR, assembly and object files so the steps from a checked write to native instructions are visible. Report unsupported core constructs as implementation gaps during partial releases. Distinguish those gaps from invalid source and resource exhaustion.

**Baseline checks**

[Debian 13 x86-64 candidate checks](.github/workflows/candidate.yml) · [Test workflow](.github/workflows/compiler.yml) · [Release tracker](https://github.com/Saku0512/Kakoi/issues/19)

The v0.1.0 scope also includes `kakoi doctor`, JSON diagnostics, `-O0` through `-O3`, a [tested tutorial](docs/tutorial.md), [shared checker cases](docs/release.md#shared-checker-evidence), an informational [benchmark baseline](docs/benchmarks.md) and the paired Linux runtime archive. These checks record the original milestone. See the [compatibility matrix](docs/compatibility.md) and [known limits](docs/KNOWN_LIMITS.md) for the current implementation. Final qualification remains tracked in [#56](https://github.com/Saku0512/Kakoi/issues/56).

- [x] On a clean machine, run the [opening program](docs/language-specification.md#source-and-execution) unchanged through all three commands. The linked executable prints exactly `Saku 0` followed by LF.
- [x] Compare interpreted and native output. Inspect the emitted IR and assembly for the clock. Exercise wraparound in both directions, integer arithmetic beyond 64 bits, multibyte string lengths and invalid UTF-8.
- [x] A write of 24 to strict `int[0..23]` fails at the destination. A failed build cannot cause `run` to execute an older binary.

### Expanded v0.1.0 scope

Compiler v0.1.0 requires 62 issues in total. The 18 baseline issues are complete. The next eight workstreams cover 34 issues, followed by 10 required [security and supply chain issues](#security-and-supply-chain). Follow [the release tracker](https://github.com/Saku0512/Kakoi/issues/19) for status and dependencies. Target `release/v0.1.0` in implementation PRs.

| Workstream | Required capability | Issues |
| --- | --- | --- |
| Control flow and scopes | Introduce lexical scopes, shadowing and verified KIR blocks. Execute `if` chains, short-circuit `&&` and `\|\|`, and finite integer `for` loops. | [#26](https://github.com/Saku0512/Kakoi/issues/26) [#27](https://github.com/Saku0512/Kakoi/issues/27) [#28](https://github.com/Saku0512/Kakoi/issues/28) [#29](https://github.com/Saku0512/Kakoi/issues/29) [#30](https://github.com/Saku0512/Kakoi/issues/30) |
| Integer domains and boundary policies | Normalize finite integer sets. Support union, intersection, difference, `::size`, `::min`, `::max`, scalar `in`, `clamp` and `bounce`. | [#31](https://github.com/Saku0512/Kakoi/issues/31) [#32](https://github.com/Saku0512/Kakoi/issues/32) [#33](https://github.com/Saku0512/Kakoi/issues/33) [#34](https://github.com/Saku0512/Kakoi/issues/34) [#35](https://github.com/Saku0512/Kakoi/issues/35) [#36](https://github.com/Saku0512/Kakoi/issues/36) |
| Static analysis and diagnostics | Preserve path facts at joins, narrow guards, check loop ranks and order independent diagnostics. | [#37](https://github.com/Saku0512/Kakoi/issues/37) [#38](https://github.com/Saku0512/Kakoi/issues/38) [#39](https://github.com/Saku0512/Kakoi/issues/39) [#40](https://github.com/Saku0512/Kakoi/issues/40) |
| Sampling and runtime | By default, sample uniformly from distinct values of a finite integer set or a Boolean type with `?T`. Preserve draw order and reuse across both engines. | [#41](https://github.com/Saku0512/Kakoi/issues/41) [#42](https://github.com/Saku0512/Kakoi/issues/42) [#43](https://github.com/Saku0512/Kakoi/issues/43) |
| Characters and strings | Support Unicode scalar `char`, character ranges and string `bytes`, `prefix` and `suffix` constraints. | [#44](https://github.com/Saku0512/Kakoi/issues/44) [#45](https://github.com/Saku0512/Kakoi/issues/45) [#46](https://github.com/Saku0512/Kakoi/issues/46) |
| Developer tools | Support `kakoi run --seed`, [`kakoi explain` and Japanese diagnostics](docs/compiler.md#explain-a-code-or-check-in-japanese). Keep English as the default. Format complete scalar programs with [`kakoi fmt`](docs/compiler.md#format-a-program) and evaluate entries in [`kakoi repl`](docs/compiler.md#interactive-sessions). | [#47](https://github.com/Saku0512/Kakoi/issues/47) [#48](https://github.com/Saku0512/Kakoi/issues/48) [#49](https://github.com/Saku0512/Kakoi/issues/49) [#50](https://github.com/Saku0512/Kakoi/issues/50) [#51](https://github.com/Saku0512/Kakoi/issues/51) |
| Verification and release checks | Run the [executable coverage map](docs/compiler.md#scalar-coverage-map), [optimization comparisons](docs/compiler.md#differential-execution) and [generated tests](docs/compiler.md#reproducible-generated-checks). Extend Coq comparisons. Recheck the installed Linux archive. | [#52](https://github.com/Saku0512/Kakoi/issues/52) [#53](https://github.com/Saku0512/Kakoi/issues/53) [#54](https://github.com/Saku0512/Kakoi/issues/54) [#55](https://github.com/Saku0512/Kakoi/issues/55) [#56](https://github.com/Saku0512/Kakoi/issues/56) |
| Documentation and examples | Verify the [English](docs/guide.md) and [Japanese](docs/guide.ja.md) walkthroughs, [compatibility matrix](docs/compatibility.md) and five-turn demo in the relocated archive. | [#57](https://github.com/Saku0512/Kakoi/issues/57) [#58](https://github.com/Saku0512/Kakoi/issues/58) [#59](https://github.com/Saku0512/Kakoi/issues/59) |

### Security and supply chain

All ten issues are required. S and A indicate priority. The [proof record](docs/type-safety.md#proof-boundaries) describes the language properties established in Coq and the assumptions of the model. Report evidence separately for the Rust compiler, LLVM code generation, runtime safety and the integrity and provenance of distributed binaries. The language proof does not establish those implementation or distribution guarantees.

| Priority | Issue | Acceptance target |
| --- | --- | --- |
| S | [#60](https://github.com/Saku0512/Kakoi/issues/60) | Publish `SECURITY.md` with supported versions, private reporting, coordinated disclosure, trust boundaries, verification steps and known limits. |
| S | [#61](https://github.com/Saku0512/Kakoi/issues/61) | Enable GitHub Private Vulnerability Reporting and verify the reporter’s route and maintainer notifications. |
| S | [#62](https://github.com/Saku0512/Kakoi/issues/62) | Configure Dependabot for Cargo and GitHub Actions. Document how updates reach the release branch. |
| S | [#63](https://github.com/Saku0512/Kakoi/issues/63) | Check advisories, licenses, bans and sources with `cargo-deny` in dedicated security CI. |
| S | [#64](https://github.com/Saku0512/Kakoi/issues/64) | Pin external Actions to reviewed full commit SHAs and check pins on updates. |
| S | [#65](https://github.com/Saku0512/Kakoi/issues/65) | Minimize permissions per event and job. Reserve elevated grants for approved publication. |
| A | [#66](https://github.com/Saku0512/Kakoi/issues/66) | Limit Rust `unsafe` to reviewed interfaces. Document invariants, ownership and cleanup, and test error paths. |
| A | [#67](https://github.com/Saku0512/Kakoi/issues/67) | Generate a software bill of materials (SBOM) for the Linux archive and verify its coverage and checksums. |
| A | [#68](https://github.com/Saku0512/Kakoi/issues/68) | Attest the exact archive and SBOM. Verify their digests, repository, workflow and source revision before publication. |
| A | [#69](https://github.com/Saku0512/Kakoi/issues/69) | Publish `SECURITY.ja.md` and check that its reporting route, guarantees and limitations match the English policy. |

### Release checks for the expanded compiler

The seven checks below were completed for the published [v0.1.0 release](https://github.com/Saku0512/Kakoi/releases/tag/v0.1.0); qualification and the explicitly waived reporter test are recorded in [#19](https://github.com/Saku0512/Kakoi/issues/19).

- [x] Keep the original clock checks green. Sum `int[1..129]` to 8,385, exercise empty and nested loops and verify that skipped branches consume no draws.
- [x] Test overlapping and gapped sets, empty extrema, guard invalidation after a write, repeated reflection and multibyte string constraints. Preserve nominal type checks.
- [x] Replay the same five-turn HP transcript from a documented seed in the interpreter and native builds at `-O0` through `-O3`. Verify clamping at zero. Keep the full specification example with a user-defined `attack` function in [v0.5.0](#v050).
- [x] Test the five new CLI features from the extracted archive. Verify English defaults, Japanese diagnostics and stable machine-readable results.
- [x] Verify private reporting, both security policies, dependency checks, Action pins, job permissions and Rust safety contracts. Validate the candidate SBOM and test provenance verification without publishing.
- [x] Complete all pre-merge checks and rerun the [release checks](#verification-for-every-release) on the expanded candidate. Record the revision, proof audit, updated fixture counts, package checksums and remaining limits in [#19](https://github.com/Saku0512/Kakoi/issues/19) before opening a PR to `main`.
- [x] Confirm Dependabot runs on the default branch once the configuration lands. At approved publication, verify the actual archive and SBOM attestations and record the evidence in the release tracker.

## v0.2.0

### Functions, recursion, early returns and seven native targets

[Release tracker #91](https://github.com/Saku0512/Kakoi/issues/91) · Compiler v0.2.0 continues to implement language specification v0.3.0.

**Deliverable** · Check and run single-file programs with reusable functions, ordinary recursion and early returns. Check declaration fragments without `main`. Install and run the compiler natively on the following target matrix:

| OS / ABI | Target triples |
| --- | --- |
| Linux / glibc | `x86_64-unknown-linux-gnu` (existing), `aarch64-unknown-linux-gnu` |
| Linux / musl | `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl` |
| macOS | `x86_64-apple-darwin`, `aarch64-apple-darwin` |
| Windows / MSVC | `x86_64-pc-windows-msvc` |

Support means a tested native compiler, runtime and relocatable distribution. Record the tested OS, LLVM 19.1.7, linker and package baselines for each target. Cross compilation, 32-bit hosts and Windows ARM64 are outside this release contract. Signing, notarization and platform warnings must be documented accurately.

**Workstreams (35 issues)**

- [Common target and OS foundations](https://github.com/Saku0512/Kakoi/issues/92): #92–#96. Abstract target selection, LLVM/linker discovery, ELF/Mach-O/PE validation, entropy, process signals and filesystem behavior.
- [Function syntax and name resolution](https://github.com/Saku0512/Kakoi/issues/97): #97–#100. Register declarations before checking bodies; support forward references, scopes and signature types.
- [Function static checking](https://github.com/Saku0512/Kakoi/issues/101): #101–#107. Check argument order and arity, returns on all reachable exits, recursion, boundaries, diagnostics and declaration-only fragments.
- [KIR, interpreter and native execution](https://github.com/Saku0512/Kakoi/issues/108): #108–#113. Verify function calls and returns, preserve call-frame values and match early-return behavior at all optimization levels.
- [Function tools, conformance and examples](https://github.com/Saku0512/Kakoi/issues/114): #114–#116. Extend formatting, REPL, Coq comparisons and bilingual examples while reporting proof boundaries.
- [Native Linux, macOS and Windows qualification](https://github.com/Saku0512/Kakoi/issues/117): #117–#120. Verify both Linux ABIs and architectures, both macOS architectures and Windows x86-64 MSVC.
- [Release matrix and distributions](https://github.com/Saku0512/Kakoi/issues/121): #121–#126. Test installed archives, attach target-specific SBOMs, notices, checksums and attestations, and require the complete set before publication.

Group related issues into multi-issue PRs. Establish shared platform abstractions before independent native implementations, then run the integrated seven-target CI matrix on the candidate. Keep the v0.1.0 clock and battle as regression checks.

**Release checks**

- [ ] Repeat the 8,385 sum in a function. Exercise an empty loop, a singleton and a first-rank return from a huge interval without constructing the remaining ranks.
- [ ] Compare recursion, nested early returns, argument order, constrained parameter/result values and seeded draws in the KIR interpreter and native `-O0` through `-O3` builds.
- [ ] Accept a valid fragment in declaration-only mode and diagnose the missing entry point in executable mode. Check invalid and uncalled function bodies in either mode.
- [ ] On each of the seven native targets, install the archive outside the source tree and run `check`, interpreted execution, native build/run, command smoke tests, negative diagnostics and seed replay. Include paths with spaces and non-ASCII characters.
- [ ] Verify each target's archive, checksum, SBOM, license inventory and provenance against the same release revision. Publish only after all required native jobs and artifacts pass.
- [ ] Publish the exact support/toolchain matrix and known limitations in English and Japanese. Report Coq results separately from Rust/LLVM/runtime evidence.

## v0.3.0

### Numeric types and constrained writes

**Deliverable** · Numeric APIs whose parameter, return and storage types enforce domain rules.

- Implement all signed and unsigned fixed widths, exact rationals and binary64. Specify runtime representations and test decimal conversion, negative division, signed zero, NaN comparisons, subnormals and exact output.
- Track declared types, nominal identities, pending arithmetic results and flow facts separately. Extend constructors, `base`, `in`, interval inference and guard narrowing to the new numeric types. Add open and strided ranges.
- Extend strict writes and the v0.1.0 policies to eligible numeric types. Add `respawn`, independent directions, `where` and custom corrections. Check purity and dependency cycles through validation helpers. Schedule random replacement with sampling in v0.5.0.
- Apply finalization rules to bindings, assignments, parameters, explicit conversions and returns. Preserve the old destination on a failed write. Guard LLVM division and narrowing operations before emission. Keep intermediate values exact where required and disable floating-point reassociation and contraction.

**Release checks**

- [ ] Distinguish inclusion, disjointness and partial overlap. Pass the guarded `cancel` case and diagnose the unguarded parameter subtraction as `MissingEvidence`.
- [ ] After a successful port guard, assign zero to the source variable and verify that a subsequent write to the port type fails. Report `InvalidCorrection` for the [Money example](docs/language-specification.md#custom-actions) without retrying it.
- [ ] Check mathematical intermediates before fixed-width storage, single rounding per float operation and rational normalization against independent expected values.

## v0.4.0

### Text, patterns and aggregates

**Deliverable** · Structured records with independently constrained fields and collections.

- Build on v0.1.0 characters, byte and scalar lengths, prefixes and suffixes. Complete lexical ranges, character sets, containment and the specification’s pattern grammar.
- Add arrays, structs and enums. Implement contextual literal checking, common-width inference, field access, indexing, aggregate invariance and nested constraint diagnostics.
- Define storage ownership inside the Rust runtime, equality, ordering, metadata and deterministic rendering. Keep source evaluation order separate from canonical field order.
- Support aggregate predicates, checked index operations and propagation of known field, length and element facts.

**Release checks**

- [ ] Run the [Status example](docs/language-specification.md#names-and-scope). Field lookup prints 7 and type metadata prints 2 despite shadowing.
- [ ] Check a multibyte username against independent byte, scalar and pattern constraints. Report the correct byte span for a malformed pattern.
- [ ] Reject an out-of-range nested element at the correct field and index. Verify that a runtime index failure produces no partial output line.

## v0.5.0

### Finite domains, sampling and games

**Deliverable** · Reproducible simulations using the core language's domain operations.

- Generalize v0.1.0 integer set operations, cardinality, extrema and rank selection to eligible domains. Add normalized keys, finite covers and filters. Preserve the specified enumeration order for scalars and products.
- Extend single draws beyond integers and Booleans. Add counted draws, weighted enum sampling and `=> random`. Separate distinct domain values from sampling weights. Support large integer intervals without materializing all values.
- Extend seeded execution and deterministic test streams with recorded choices, results and failures for replay. Check that skipped expressions consume no draws and reused bindings retain their original draw.
- Extend the v0.1.0 dice and battle demos with constrained string sampling and the unchanged specification battle. Include build, run and replay instructions.

**Release checks**

- [ ] Compile [`attack`](docs/language-specification.md#statements) unchanged. With five rolls of 20 the HP values are 60, 20, 0, 0, 0. With five rolls of 5 all five values remain 100.
- [ ] Verify that [Rarity](docs/language-specification.md#weighted-enums) has three elements and a direct Legendary draw has probability 1/20. Exhaust the ticket mapping for small populations and compare exact counts.
- [ ] Compare enumeration, size and rank access on empty, overlapping and filtered sets. Distinguish a missing finite cover from an ineligible domain. A valid write under a random policy consumes no choice.

## v0.6.0

### Core conformance and diagnostic consistency

**Deliverable** · A complete core implementation targeting language v0.3.0, with explicit reporting of incomplete checks.

- Complete the [reference analysis](docs/language-specification.md#static-checking) for all core constructs. Track correlated predecessor states, reachable exits, loop ranks, nested scopes and ordinary recursive calls.
- Collect independent obligations, suppress failed prerequisites and order diagnostics by phase, byte span, rank tuple and code. Give the machine-readable format a schema version and include safe constraint evidence.
- Implement extension selection and documented limits for recognition, domain analysis and checking. Preserve the distinction between `MissingEvidence`, `ResourceLimit` and runtime failure. A disabled feature must be diagnosed even in skipped code.
- Complete the conformance runner started with the first native programs. Map every core rule and example to a test identifier, expected result and implementation status. Exercise malformed inputs, generated well-typed programs and minimized regressions.

**Release checks**

- [ ] All core cases in [the specification tables](docs/language-specification.md#diagnostics-and-test-cases) have executable fixtures and pass. Close or explicitly resolve every core mismatch with the Coq checker against the published rule.
- [ ] Verify the three [correlated branch examples](docs/type-safety.md#correlated-branch-results) and the priority of an unknown name over an earlier constant division by zero.
- [ ] Force each documented checking limit. Verify that an interrupted check cannot produce runnable code. Compare optimized and unoptimized builds for the same verdict, primary diagnostic, effects and output.

## v0.7.0

### Ownership, permissions and lifetimes

**Deliverable** · Programs that transfer restricted values safely across scopes, aggregates and calls.

- Implement the [lifetime extension](docs/language-specification.md#value-lifetimes). Model binding state, value ownership and operation permissions independently. Support `@uses`, `@writes`, `@expires`, `@immortal` and `die`.
- Track moves, implicit borrows, reserved targets, reinitialization, shared counter identities, path reads and inherited limits. Handle argument passing, returned values and recursive call summaries.
- Make writes and output preparation atomic where required. Stage validation before committing a replacement. Inject a monotonic test clock and record charge and deadline events.
- Audit diagnostics for disclosures through values, ranges, branch choices and related notes. Retain required reads after optimization.

**Release checks**

- [ ] Run the [returning values example](docs/language-specification.md#returning-values) with each negative case isolated. A whole-value move preserves the remaining allowance. A charged derivation cannot restore it.
- [ ] Accept one move over a singleton. Reject the second move at rank 1, permit legal reinitialization and reject a self-move from a reserved target.
- [ ] Check the instant before, at and after expiry. Verify atomic failure of a prepared output line and identical public diagnostics for both protected initializers in the decision table.

## v0.8.0

### Exact probability and type transitions

**Deliverable** · All three extensions available separately and together.

- Evaluate [`odds`](docs/language-specification.md#exact-probability) with exact rational mass, finite model checks, immutable captures, local bindings, short-circuiting and deterministic helpers. Preserve correlations and report the first failing positive-probability path.
- Implement [`family`, `evolve` and `typeof`](docs/language-specification.md#type-transitions). Validate disjoint domains, graph connectivity, origin evidence and routing order. Preserve inherited limits and activation history across changes of tag.
- Exercise combinations of weighted domains, validation, transitions and shared permissions. Keep extension selection consistent across the checker, IR interpreter and native code.
- Complete the conformance matrix for the three extensions, including disabled-feature diagnostics and failed resource checks.

**Release checks**

- [ ] Compute 1/6 for two independent dice summing to seven, 1/11 for a single draw from 2 through 12, and 0 for a reused die added to itself. No live entropy is consumed.
- [ ] Route the specification's `Pet` through Chicken, Phoenix and Egg. Verify failure on a repeated routing visit, with no partial commit or renewed permission.
- [ ] Exercise all eight enabled-extension subsets. Pass every applicable row of the [30 decision cases](docs/language-specification.md#decision-cases), including protected operands, interrupted checks and the modeled zero divisor.

## v0.9.0

### Developer tools, distribution and release rehearsal

**Deliverable** · A full-language toolchain whose developer tools, diagnostics and upgrade path work on every supported native target.

- Extend `kakoi fmt` and the REPL to the full supported language. Complete `kakoi test`. Preserve comments and literal meaning. Keep test discovery and execution order deterministic. Run tests against public commands as well as library entry points.
- Complete English and Japanese diagnostic coverage across all tools, including source excerpts and editor-readable output. Map source locations through optimized native builds and supply a debugging guide.
- Refine packaging and upgrade instructions for every supported target. Keep the target matrix, LLVM/linker requirements, checksums, dependency licenses, build instructions and clean uninstall steps current.
- Capture reference measurements for cold builds, checking time, peak memory, executable size and runtime. Include very large intervals, nested conditions, aggregates, exact odds and lifetime-heavy calls. Publish the workload, host and accepted regression thresholds.
- Freeze the proposed 1.0 command surface and diagnostic schema. Rehearse an upgrade from the previous minor release with migration examples.

**Release checks**

- [ ] Install the packaged artifacts on every supported native target and run the complete example suite outside the source checkout.
- [ ] Formatting twice is byte-identical to formatting once. Rechecking formatted valid programs preserves their behavior. English and Japanese reports agree on codes, locations and exit status.
- [ ] Rebuild from the published instructions, verify artifact provenance and compare the benchmark results to the recorded thresholds. Document every approved variance.

## v1.0.0

### Stable compiler and tools

Publish release candidates as `v1.0.0-rc.1`, `v1.0.0-rc.2` and so on. Re-run the release suite for the exact candidate selected for publication. Any change to the candidate requires a new run.

- [ ] **Language coverage.** Publish a clause-by-clause report for specification v0.3.0. The core and all three extensions pass the full supported-target matrix. Every negative example has an isolated fixture with the expected diagnostic.
- [ ] **Native correctness.** Compare the IR interpreter, unoptimized native code and optimized native code with identical abstract choices and clock observations. Resolve every discrepancy in output bytes, evaluation order, failure, transfer, debit or commit behavior.
- [ ] **Compatibility.** Publish the supported source edition, CLI and schema contracts, target matrix, toolchain requirements and migration guide. Test each public command from the installed distribution.
- [ ] **Quality.** Close all known release-blocking correctness, data disclosure and miscompilation defects. Run the regression, fuzz, resource-limit and benchmark suites. Record the seed or replay stream for every reproduced failure.
- [ ] **Evidence.** Publish the revision, artifacts, checksums, build instructions, release notes, test results and current [proof boundaries](docs/type-safety.md#proof-boundaries). Identify which claims concern the Coq model and which concern the Rust compiler or generated binaries.

## Verification for every release

1. **Start with the published rule.** Each fixture records the clause, source bytes, mode, enabled extensions, expected verdict and diagnostic. Executable fixtures also record output bytes, termination, permitted effects and any controlled choices or time observations.
2. **Test at multiple boundaries.** Check the Rust front end against expected judgments. Compare the Coq checker on its supported subset. Verify IR before lowering, then compare IR execution with native builds. Add a regression before fixing a mismatch and keep the original input.
3. **Resolve disagreements explicitly.** Classify each discrepancy as a compiler, runtime, Coq model, test or specification issue. Preserve the original expectation until the applicable rule has been reviewed. Record unsupported model cases separately from passes.
4. **Publish evidence with the artifact.** Run `sh proofs/check.sh` when the specification or proof sources change and for each release candidate. Report tested behavior, resource limits, known gaps and proved properties separately. End-to-end formal equivalence of Rust, LLVM and the specification remains a separate research goal.
