# Kakoi roadmap

[Language specification v0.3.0](docs/language-specification.md) · [Verification record](docs/type-safety.md) · [English README](README.md) · [日本語](README.ja.md)

**Status** · Compiler [v0.4.0](https://github.com/Saku0512/Kakoi/releases/tag/v0.4.0) is the latest published release for seven Linux, macOS and Windows targets. It adds exact charges, booking batches, numeric categories, arrays and atomic nested updates to the earlier reservation support. Compiler v0.5.0 is in release qualification under [tracker #254](https://github.com/Saku0512/Kakoi/issues/254), adding reproducible simulations, managed upgrades and native optimization. The language edition remains v0.3.0. See the [native distribution guide](docs/native_distribution.md), [release verification](docs/release.md) and [compiler changelog](CHANGELOG.md).

## What v1.0.0 must deliver

**A team must be able to write a small backend entirely in Kakoi, then test, deploy, operate and upgrade it.** The reference application is a room reservation REST API with a batch importer. Its request handlers, business rules, transaction decisions and import logic live in ordinary `.koi` packages. The team uses the installed toolchain and documented libraries without patching the compiler or writing its own native bindings.

A reservation shows where each guarantee belongs. A constrained record can require `start < end`. The decoder must check external data before constructing that record. A database constraint enforced in a transaction must prevent competing requests from booking the same room twice. The [release exercise](#v100) tests all three boundaries.

The deployment target is one server handling concurrent requests, with a reverse proxy, a Kakoi process and PostgreSQL. The same libraries should support small business APIs, inventory and sensor data processing, batch jobs, CLI tools and turn-based games. Distributed orchestration, hard real-time operation, bare-metal targets and financial certification are outside the 1.0 acceptance criteria.

## Release sequence

| Compiler | What users can do | Release demonstration |
| --- | --- | --- |
| [v0.1.0](#v010) | Build native programs with branches, loops and finite integer draws | Replay a five-turn battle from a seed |
| [v0.2.0](#v020) | Write reusable functions and use native distributions on seven Linux, macOS and Windows targets | Sum 129 ranks in a function and run the installed example on each target |
| [v0.3.0](#v030) | Model a reservation, install the latest stable release with `curl | sh` on Linux/macOS or an MSI on Windows, and learn Kakoi on [GitHub Pages](#documentation-on-github-pages) | Auto-select the correct installer on six Unix targets, install the MSI on Windows, follow the bilingual tutorial and reject an invalid interval |
| [v0.4.0](#v040) | Calculate charges and validate batches | Check a price using rationals and reject duplicate room IDs |
| [v0.5.0](#v050) | Simulate and replay choices | Replay the specification's five-turn battle and verify exact odds |
| [v0.6.0](#v060) | Create, share and test modules | Build two programs around one reservation library |
| [v0.7.0](#v070) | Express recoverable failure and absence | Handle a missing booking separately from a failed lookup |
| [v0.8.0](#v080) | Use closures and manage value lifetimes | Check captured permissions in a request handler |
| [v0.9.0](#v090) | Build a streaming CLI | Count records from a pipe with bounded memory |
| [v0.10.0](#v0100) | Validate JSON and CSV at the input boundary | Normalize timestamps and explain rejected records |
| [v0.11.0](#v0110) | Lock dependencies and store local data | Restart a SQLite importer without duplicates |
| [v0.12.0](#v0120) | Run concurrent network tasks | Drain a busy TCP listener on shutdown |
| [v0.13.0](#v0130) | Build HTTP services and clients | Create, read, update and delete reservations over HTTP |
| [v0.14.0](#v0140) | Coordinate PostgreSQL transactions | Prevent overlapping bookings during concurrent writes |
| [v0.15.0](#v0150) | Authenticate users and enforce permissions | Exercise owner, administrator and anonymous requests |
| [v0.16.0](#v0160) | Maintain a project in an editor and CI | Diagnose, lint, document and test a multi-package change |
| [v0.17.0](#v0170) | Deploy and monitor a small service | Run the reservation API in Docker and recover from an outage |
| [v0.18.0](#v0180) | Rehearse compatibility and upgrades | Upgrade a live dataset and roll back safely |
| [v1.0.0](#v100) | Ship and maintain a small backend using stable interfaces | Pass the [complete service exercise](#v100) with the published toolchain |

The compiler milestones from v0.3.0 onward describe planned capabilities. Each release must pass its own checks and the applicable regression suites from earlier milestones. Track shipping status in the [changelog](CHANGELOG.md).

## Documentation on GitHub Pages

The published site at `https://saku0512.github.io/Kakoi/` serves compiler v0.4.0 from `main`. Pull requests build the v0.5.0 development preview without deploying it. After the matching compiler release is published, deploy the qualified site from `main` and retain the previous versioned documentation. Keep the source in this repository. Build static pages with GitHub Actions and use the same examples as the compiler tests. Link both READMEs to the published site.

Give readers two starting points. **Learn** takes a new user from installation to a running program. **Reference** lets a developer look up a rule, command or diagnostic without reading the tutorial first.

| Section | What readers can do at launch |
| --- | --- |
| Overview and setup | Choose a supported platform, pipe the official `install.sh` to `sh` for the latest stable Linux/macOS release or download the Windows MSI, run `kakoi doctor` and execute a first `.koi` program. Link the manual archive path for verification and recovery. |
| Tutorial | Follow the [English](docs/guide.md) or [Japanese](docs/guide.ja.md) clock and dice examples, then validate a reservation. Show source, commands, expected output and a mistake to fix. |
| Language | Look up variables, control flow, functions, nominal types, ranges, boundary policies, records and `where`. Link each topic to its specification rule and show which compiler versions support it. |
| CLI and diagnostics | Find commands by task or search by diagnostic code. Pair each [failing example](docs/tutorial.md) with a correction and its expected result. |

Use a searchable chapter sidebar, an on-page outline with stable heading links, previous and next links, highlighted code with a copy button and a link to edit the source on GitHub. Offer English and Japanese versions of each page. Preserve the topic when switching languages. Keep navigation usable on a phone and by keyboard.

### Publication and maintenance

- Build and check previews on pull requests without deployment. Publish only from `main` after the protected compiler release exists and its tag points to the checked main revision. Verify live paths, assets, language links, search and installer instructions. Check direct visits to nested URLs under `/Kakoi/`.
- Display the compiler version and language edition separately. Keep a URL for each documented release from v0.3.0 onward. Point the default entry at the latest published release, keep older links working and offer a version selector.
- Require each user-visible change to update the relevant guide, reference, diagnostics and migration notes in both languages. Run executable examples with the matching compiler and compare output or expected diagnostic codes. Check links and search in each language before publishing.
- Extend the tutorial as the compiler grows. Add multi-file projects and tests in [v0.6.0](#v060), data import in [v0.10.0](#v0100), packages and SQLite in [v0.11.0](#v0110), and the reservation service across [v0.13.0](#v0130)–[v0.15.0](#v0150). Integrate generated API documentation in [v0.16.0](#v0160) and the deployment guide in [v0.17.0](#v0170).

## Versioning and compatibility

The language and compiler have **independent [Semantic Versioning](https://semver.org/spec/v2.0.0.html) histories**. The official language edition is **v0.3.0**. Milestones in this roadmap version the compiler. Compiler v0.3.0 implements part of the existing edition.

| Component | Public contract | Planned Git tag format |
| --- | --- | --- |
| Language specification | Source grammar, static decisions, diagnostics and observable behavior | `spec-vX.Y.Z` |
| Compiler and tools | Supported source editions, CLI, exit statuses, machine-readable diagnostics and documented runtime behavior | `vX.Y.Z` |

- Record both versions, the enabled extensions, target and LLVM version in compiler version output and test reports. A compiler release never promotes a language edition automatically.
- Before 1.0, group intentional compatibility changes into minor releases. Include a migration guide and before-and-after programs. Keep patch releases for compatible fixes, including corrections to documented miscompilations. Never replace a published artifact in place.
- Starting at compiler 1.0.0, use patches for compatible fixes, minors for compatible additions and majors for incompatible changes to the public contract. Document internal Rust APIs, Kakoi IR, runtime internals and LLVM IR dumps as unstable. Pair the compiler with a compatible runtime.
- If testing uncovers a problem in the specification, record the smallest example, affected clause and observed behavior. Publish a separately versioned correction when the rules change. Keep the v0.3.0 expectations available for regression testing.

The [current edition](docs/language-specification.md#source-and-execution) defines one file per module and single-threaded execution. Keep its behavior and conformance suite available through v1.0.0. Publish separately versioned language revisions for modules, generic types, closures, I/O and concurrency before shipping those features. Before accepting each new construct, publish its grammar, typing, effects, failure behavior, limits and positive and negative examples. Pin the selected edition in the project manifest. A compiler upgrade must never silently opt a project into different semantics.

## Scope of the first major release

| Layer | Required by v1.0.0 |
| --- | --- |
| Language | Existing core and extensions, modules, visibility, generics, enums with payloads, exhaustive matching, recoverable errors and closures, ownership, lifetimes and structured concurrency |
| Standard library | Collections, bytes, text, files, streams, environment, time, JSON, CSV, Base64, TCP, TLS integration, secure randomness, cryptography bindings and checked conversion into constrained types |
| Maintained packages | HTTP and HTTPS clients and servers, routing, middleware, SQLite and PostgreSQL drivers, migrations, password hashing, sessions and structured logging |
| Tools | Project creation, locked package resolution, builds, tests, formatting, editor support, API documentation and reproducible deployment instructions |

Keep protocol and database implementations in libraries. Maintained packages may wrap established native libraries through reviewed runtime interfaces. Publish supported package versions, system dependencies and target coverage with each distribution. Include these dependencies in license and provenance checks. Give each stable library API a version and a compatibility policy.

## Implementation plan

Kakoi uses Rust for its compiler and runtime and LLVM for native code generation. The `kakoi` driver handles user commands. The `kakoic` compiler owns analysis and code generation. Keep LLVM types out of the parser, type checker and language diagnostics. Isolate LLVM calls in one Rust crate. Document ownership, lifetime and cleanup for each unsafe boundary, including error paths.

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

[v0.1.0 source installation](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#install-from-source) · [Clock source](https://github.com/Saku0512/Kakoi/blob/v0.1.0/examples/clock.koi) · [Battle source](https://github.com/Saku0512/Kakoi/blob/v0.1.0/examples/battle.koi) · [Conformance runner](https://github.com/Saku0512/Kakoi/blob/v0.1.0/tests/conformance.py)

**Deliverable** · Install the Linux x86-64 toolchain, run the clock, then play back a five-turn battle using a fixed seed. Write the demo in one `fn main()` using core language v0.3.0 with no extensions.

### Straight-line baseline

- Set up the Rust workspace, build and test automation, a pinned LLVM toolchain and a documented linker and runtime configuration.
- Implement UTF-8 scanning, byte spans, comments, literals, precedence, type declarations, `fn main()`, `let`, `var`, assignment, `+=` and `print`. Start with `int`, `bool`, `string`, closed integer ranges and string length. Use mathematical integer arithmetic from day one.
- Check nominal identity, mutability, initialization, scalar writes, strict ranges and `wrap`. Lower the supported operations to typed IR. Add an IR verifier, interpreter, LLVM object emission and native linking.
- Start a conformance runner with the clock and its negative cases. Ship `kakoi check`, `kakoi build`, `kakoi run` and version reporting. Let `kakoic` emit typed Kakoi IR, LLVM IR, assembly and object files so the steps from a checked write to native instructions are visible. Report unsupported core constructs as implementation gaps during partial releases. Distinguish those gaps from invalid source and resource exhaustion.

**Baseline checks**

[Debian 13 x86-64 candidate checks](https://github.com/Saku0512/Kakoi/blob/v0.1.0/.github/workflows/candidate.yml) · [Test workflow](https://github.com/Saku0512/Kakoi/blob/v0.1.0/.github/workflows/compiler.yml) · [Release tracker](https://github.com/Saku0512/Kakoi/issues/19)

The v0.1.0 scope also includes `kakoi doctor`, JSON diagnostics, `-O0` through `-O3`, a [tested tutorial](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/tutorial.md), [shared checker cases](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/release.md#shared-checker-evidence), an informational [benchmark baseline](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/benchmarks.md) and the paired Linux runtime archive. These checks record the original milestone. See the [v0.1.0 compatibility matrix](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compatibility.md) and [v0.1.0 known limits](https://github.com/Saku0512/Kakoi/releases/download/v0.1.0/KNOWN_LIMITS.md) for that release. Final qualification remains tracked in [#56](https://github.com/Saku0512/Kakoi/issues/56).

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
| Developer tools | Support `kakoi run --seed`, [`kakoi explain` and Japanese diagnostics](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#explain-a-code-or-check-in-japanese). Keep English as the default. Format complete scalar programs with [`kakoi fmt`](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#format-a-program) and evaluate entries in [`kakoi repl`](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#interactive-sessions). | [#47](https://github.com/Saku0512/Kakoi/issues/47) [#48](https://github.com/Saku0512/Kakoi/issues/48) [#49](https://github.com/Saku0512/Kakoi/issues/49) [#50](https://github.com/Saku0512/Kakoi/issues/50) [#51](https://github.com/Saku0512/Kakoi/issues/51) |
| Verification and release checks | Run the [executable coverage map](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#scalar-coverage-map), [optimization comparisons](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#differential-execution) and [generated tests](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#reproducible-generated-checks). Extend Coq comparisons. Recheck the installed Linux archive. | [#52](https://github.com/Saku0512/Kakoi/issues/52) [#53](https://github.com/Saku0512/Kakoi/issues/53) [#54](https://github.com/Saku0512/Kakoi/issues/54) [#55](https://github.com/Saku0512/Kakoi/issues/55) [#56](https://github.com/Saku0512/Kakoi/issues/56) |
| Documentation and examples | Verify the [English](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/guide.md) and [Japanese](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/guide.ja.md) walkthroughs, [compatibility matrix](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compatibility.md) and five-turn demo in the relocated archive. | [#57](https://github.com/Saku0512/Kakoi/issues/57) [#58](https://github.com/Saku0512/Kakoi/issues/58) [#59](https://github.com/Saku0512/Kakoi/issues/59) |

### Security and supply chain

All ten issues are required. S and A indicate priority. The [proof record](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/type-safety.md#proof-boundaries) describes the language properties established in Coq and the assumptions of the model. Report evidence separately for the Rust compiler, LLVM code generation, runtime safety and the integrity and provenance of distributed binaries. The language proof does not establish those implementation or distribution guarantees.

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

### Reservation types, straightforward installation and the first documentation site

Model one request using nominal room and user IDs, a constrained name and a record containing start and end minutes. Implement structs, field access, simple enums, Unicode character sets, string patterns and pure `where` predicates over scalars and records. Check fields before cross-field rules. Extend `in` and guard narrowing to records.

**Installation deliverable** · Serve a stable, reviewed `install.sh` at `https://saku0512.github.io/Kakoi/install.sh`, so `curl -fsSL https://saku0512.github.io/Kakoi/install.sh | sh` installs the latest stable compiler release on the four Linux and two macOS targets. Publish a double-clickable MSI for Windows x86-64. Both install the matching compiler and runtime without requiring Python or a source checkout. Keep the seven verified native archives and their metadata available for manual installation; LLVM 19 and platform linker/SDK prerequisites remain external and must be explained by `kakoi doctor` and the setup guide.

- Implement the public bootstrap in portable POSIX `sh`, without a Bash or Python requirement or interactive input from the piped standard input. Resolve GitHub's latest stable (non-draft, non-prerelease) release once, validate its version tag, and use that exact tag for every subsequent download. Detect OS, CPU architecture and Linux GNU/musl ABI to choose exactly one of the six native archives. Reject an unknown host or ABI instead of guessing; never fall back to a different target.
- Fetch the selected archive and matching metadata from that protected release, verify the expected filename, version, source revision and SHA-256 against the published manifest, and reject missing, truncated or changed downloads before changing an installation. Publish and test the bootstrap with the documentation site and release workflow; retain a version-pinned script or manual archive procedure for reproducible installs and recovery. Do not run an unverified archive.
- Install per user by default, without `sudo`, with a versioned directory and an explicit command on `PATH`. Make repeat installation, upgrades, rollback and removal predictable; preserve an existing working version on failure. Avoid mixing target files or leaving a half-installed command. Document shell profile changes and non-interactive use.
- Build the Windows MSI from the same qualified `x86_64-pc-windows-msvc` package. Include the compiler, runtime, examples, license and notices; expose an install directory and PATH choice, show the installed version in Windows Apps, and support clean uninstall and a newer-version upgrade without Python. Record the MSI's checksum, SBOM/provenance and signing status alongside the archive. Do not imply that unsigned packages are signed or suppress platform warnings.
- Run the exact documented `curl | sh` command on clean Linux GNU/musl and Intel/Apple Silicon macOS machines, and the MSI on Windows x86-64. Check automatic target selection, stable-release resolution, a path with spaces and Unicode, `kakoi --version`, `doctor`, the clock, a native build, repeat install, interrupted download, tampered checksum, upgrade and uninstall. Require all installer assets and their checks before publishing the release. The English/Japanese Pages setup guides must show the exact commands and external prerequisites for each platform.

- [x] Accept a valid half-open interval within one day. Reject reversed and zero-length intervals, an invalid room name and a user ID passed as a room ID. Report the offending field or record rule.
- [x] Demonstrate a failing constant at compile time and a dynamic choice checked by a guard. Verify that membership observes the original input even when the destination has a correction policy.
- [x] From a clean account on each of the seven targets, use only the documented `curl | sh` command or MSI to install and run the clock and `kakoi doctor`; verify that the shell script resolves the latest stable tag and selects the correct OS/architecture/ABI package. Verify native compilation after installing the stated external toolchain. Repeat with failed, changed and interrupted downloads, then upgrade and uninstall without damaging the prior version.
- [x] Qualify the [GitHub Pages site](#documentation-on-github-pages) for release. Starting at either language's landing page, install Kakoi, run the clock, find `where` via search and correct a rejected reservation using the linked diagnostic page.

## v0.4.0

### Charges and grouped reservations

Add signed and unsigned fixed-width integers, exact rationals, binary64, open and strided ranges, directional policies, `respawn` and custom corrections. Add arrays, indexed access, nested aggregates, length, ordering and uniqueness constraints. Preserve the original value if a composite update fails.

- [x] Compute a prorated room charge with exact arithmetic and an explicit rounding rule. Compare boundary values, invalid corrections, zero divisors and numeric conversions in both execution modes.
- [x] Validate a batch of bookings and a sorted list of distinct room IDs. Reject a duplicate, an out-of-range index and a nested update that would break a record invariant.
- [x] Retain v0.3.0 regressions, qualify both documented scenarios in all seven installed archives, and preserve both installer paths.
- [x] After release, confirm the published v0.4.0 tag, latest stable installer, and compiler v0.4.0 Pages remain separate from language edition v0.3.0.

## v0.5.0

### Reproducible simulations

Complete finite sets, ordered enumeration, composite and weighted draws, sampling without replacement and random replacement policies. Implement the exact probability and type transition extensions. Record and replay choices independently of the random seed.

- [x] Run the specification's five-turn [attack example](docs/language-specification.md#statements) unchanged. Replay the same choices in the interpreter and native builds. Diagnose exhausted or incompatible traces.
- [x] Verify that two independent dice sum to seven with probability `1/6` and one die added to itself does so with probability `0`. Check the [type transition](docs/language-specification.md#type-transitions) example and prevent a partial update on a transition cycle.

### Native execution and release qualification

The v0.5.0 compiler also improves native scalar and aggregate execution without
changing the v0.3.0 language edition. The [qualification report](docs/performance/v0.5.0-qualification.md)
compares pinned v0.4.0 and optimized candidate binaries at `-O0` through
`-O3`, records the LLVM/Rust optimization boundary and proof limits, and
tracks all seven native package checks. `-O0` remains the default. Final
publication and live asset verification remain part of the release gate.

## v0.6.0

### Projects, modules and tests

Introduce `kakoi new`, `kakoi init`, a manifest with a pinned edition, library and executable targets, imports, visibility and local path dependencies. Extend `check`, `build`, `run` and `fmt` to projects. Add deterministic unit test discovery and execution with `kakoi test`. Complete v0.3.0 core conformance and primary diagnostic ordering.

- [ ] Build a validator and a reporting program around the same reservation library. Preserve exported type identity across imports. Reject private access, name conflicts and dependency cycles at the relevant source spans.
- [ ] Run both programs and their tests outside the compiler checkout. Keep single-file commands working. Map every published core case to a fixture and distinguish incomplete checking from rejection.

## v0.7.0

### Generics and error handling

Add generic functions and data types, variants with payloads, exhaustive pattern matching, `Option`, `Result` and error propagation. Specify how constraints survive generic calls and how early returns interact with cleanup.

- [ ] Use one lookup interface to represent a booking, absence and a storage error. Check all three outcomes with a test double. Diagnose a missing match arm.
- [ ] Pass a constrained value through a generic function without losing its identity. Reject substitution of a different nominal type with identical bounds.

## v0.8.0

### Closures, ownership and lifetimes

Support first-class functions and closures with explicit capture semantics. Implement moves, borrows, operation permissions, expiry and cleanup on every exit. Define how these rules apply to aggregate fields, generic values and captured state. Specify when long-lived programs reclaim temporary allocations.

- [ ] Pass a closure with captured policy data to a handler and test its result. Reject an escaping borrow and a second use of a consumed permission, including through a generic wrapper.
- [ ] Verify cleanup on success, propagation and expiry with a controlled clock. Complete the v0.3.0 extension matrix, including disabled features and all eight extension combinations.

## v0.9.0

### Collections, streams and resource cleanup

Provide dynamic arrays, maps, sets, iterators, byte buffers, Unicode text operations, regular expressions, UTF-8 decoding, program arguments, exit status, environment access, paths, directories, files and standard streams. Define fallible reads and writes, end of input, partial writes and deterministic cleanup. Specify when the runtime reclaims temporary values and releases handles during a long-running process.

- [ ] Count records from a file and a pipe using a fixed set of categories. Stream output separately from diagnostic messages. Test empty input, invalid UTF-8, a broken pipe and a failed file open.
- [ ] Repeat the workload with ten times as many records of bounded size. Measure peak memory and open handles against budgets published before the run. Check cleanup after success and early return.

## v0.10.0

### Typed input and a batch validator

Add JSON and CSV readers and writers, Base64, dates, UTC instants, named time zones, durations and monotonic clocks. Define a checked conversion that validates the original input before constructing a constrained value. Return a recoverable error with the record number, field path and failed rule. Specify handling of unknown and duplicate keys, missing fields, nulls, numeric precision, nesting depth and input size.

- [ ] Read one JSON object per line. Accept equivalent instants with different offsets, compare them in UTC and reject empty or reversed intervals. Reject ambiguous or nonexistent local times unless the input resolves them. Emit accepted records, report all rejected lines separately and return a documented exit status.
- [ ] Reject out-of-range input even for a destination with `clamp` or `wrap`. Require an explicit conversion to apply corrections. Verify that a failed nested check exposes no partially validated record.
- [ ] Reuse the reservation rules from the domain package. Test quoted CSV fields, malformed Base64, ambiguous local times and JSON numeric precision. Round-trip supported values without loss and report unsupported representations explicitly.

## v0.11.0

### Package distribution and persistent local storage

Implement `kakoi add`, `kakoi remove` and `kakoi update`. Resolve versioned dependencies from local sources and downloadable archives. Record exact versions, source identities, transitive dependencies and content digests in a lockfile. Support explicit updates, a locked build and an offline build from a populated cache. Ship a maintained SQLite package with parameter binding, typed row decoding, transactions and versioned migrations.

- [ ] Restore an importer from a clean checkout. Repeat the build offline with the same dependency graph. Reject a changed archive, a stale lockfile in locked mode and an unsatisfiable dependency graph.
- [ ] Persist an import batch, reopen the database in another process and replay the same batch IDs without duplicates. Interrupt a transaction midway and verify that none of its rows persist. Surface invalid stored data as a typed error.

## v0.12.0

### Structured concurrency and networking

Implement asynchronous functions and suspension. Define task scopes, ownership across tasks, bounded channels, cancellation, deadlines and joining. Specify which values may cross task boundaries, how failures propagate and when resources are released. Provide a bounded executor, name resolution, TCP clients and listeners, and TLS through a maintained library with peer verification for clients.

- [ ] Reject transfers that violate ownership or duplicate a restricted permission. Replay a controlled task schedule with a test clock and compare completion, cancellation and cleanup in both execution modes.
- [ ] Saturate a loopback service at its configured connection limit. Verify bounded queuing, timeout handling, rejection of an untrusted peer and shutdown within the configured deadline. Release every socket and task.

## v0.13.0

### HTTP services

Ship an HTTP/1.1 server and client with HTTPS support, routing, middleware, headers, bounded bodies, JSON integration, request deadlines and graceful shutdown. Define how asynchronous handlers call blocking database drivers without stalling other tasks. Reuse the batch validator's domain types and the SQLite package for a single-instance reservation API.

- [ ] Use the packaged client against a real listener to create, fetch, list, update and delete reservations. Verify persistence after restart. Reject malformed JSON, oversized bodies and invalid intervals before a database write.
- [ ] Run slow and failing requests alongside healthy requests. Verify configured concurrency limits, stable error responses and continued service after cancellation. Keep database details and raw request bodies out of client errors.

## v0.14.0

### PostgreSQL and concurrent writes

Provide bounded connection pools, parameterized queries, typed row decoding, transaction scopes, query deadlines, migration tracking and explicit error categories. Define rollback on early exit and recovery after a lost connection. Revalidate constraints on decoded rows. Use a database constraint or equivalent transactional protection to enforce non-overlap per room across processes.

- [ ] Send two overlapping create requests for the same room concurrently through independent service processes on one host. Expect one HTTP 201 response, one HTTP 409 response and one active booking visible from a fresh connection. Allow adjacent half-open intervals and the same interval in different rooms.
- [ ] Retry a committed request with the same idempotency key after losing the response. Return the original booking. Reject reuse with a different payload. Check overlapping updates and confirm that deleting a booking frees its slot.
- [ ] Exercise pool exhaustion, a cancelled query, a failed migration and a database restart. Verify that the service recovers without leaking connections or committing a partial transaction.

## v0.15.0

### Identity, sessions and external services

Provide cryptographically secure randomness from the operating system and bindings to maintained cryptographic libraries. Ship official password hashing and session packages. Keep reproducible simulation draws separate from security-sensitive operations. Add registration, login, logout and authorization middleware to the service.

- [ ] Exercise anonymous, owner, other user and administrator requests. Reject missing, expired and revoked sessions. Verify that users cannot change another user's bookings and that administrators can manage them.
- [ ] Notify an external test API over HTTPS after a booking commits. Simulate a timeout. Report the delivery failure separately and retry without creating a second booking. Never send a notification for a rolled-back booking.

## v0.16.0

### Everyday development and CI

Ship `kakoi lint`, `kakoi doc`, project-aware REPL support, a Language Server Protocol (LSP) implementation and a VS Code extension. Provide completion, navigation and diagnostics across packages. Extend `kakoi test` to isolated integration suites with disposable databases and a local HTTP test server.

- [ ] Change a public constraint in the domain package. Navigate to its definition from a handler, see the same error in VS Code and the CLI, fix it and regenerate the API documentation.
- [ ] Run formatting, linting, unit tests and integration tests from a locked checkout. Repeat in CI without personal editor settings or live external accounts. Verify stable diagnostic codes, source spans and exit statuses in English and Japanese.
- [ ] Include `kakoi doc` output for the standard library and official packages alongside the hand-written guides. Find a public symbol through site search, follow its example and confirm that private symbols are excluded.

## v0.17.0

### Deployment and operations

Package the reference service for one Docker host with PostgreSQL and a reverse proxy. Provide configuration validation, structured application and access logs, request IDs, health and readiness probes, basic metrics and graceful shutdown. Publish an operator guide with startup, migration, backup and restore commands.

- [ ] Start from an empty volume, serve concurrent traffic, restart the application and verify the bookings. Restore a backup to a fresh database and compare records. Lose database connectivity and verify readiness changes and recovery.
- [ ] Publish the workload, host, duration, concurrency and pass thresholds before the soak test. Record throughput, latency, errors, memory, open handles and pool usage. Include disconnected clients and verify that logs omit credentials, session tokens and private payloads.

## v0.18.0

### Compatibility rehearsal

Freeze the proposed stable interfaces for source editions, standard and official packages, manifests, lockfiles, CLI commands and machine-readable diagnostics. Publish English and Japanese walkthroughs for creating, testing, deploying and upgrading the service.

- [ ] Upgrade a v0.17.0 project and populated database. Rehearse rollback, including restoration where required. Verify that the documented procedure preserves committed data.
- [ ] Install the packaged tools on all seven native targets. Build and test the reference application with the stated package versions. Publish target-specific prerequisites, support limits, benchmark comparisons and migration examples.
- [ ] Run the complete v1.0.0 exercise before tagging the first release candidate. Resolve release blockers and retain the results as a baseline for the candidate.

## v1.0.0

### First stable major release

Use the Building 7 room reservation service as a reference application. Ship its Kakoi source, fixtures, lockfile, deployment files and runbook. A developer starting with an empty project must be able to reproduce the application using the published interfaces. The suite runs against the packaged candidate and real databases.

| Acceptance area | Required evidence |
| --- | --- |
| Documentation | Follow the English and Japanese site guides from installation through deployment. Verify the stable API reference, release selector, working examples and migration links. |
| Project setup | Create, build and test the application with the installed tools. Restore locked dependencies in a clean environment. The application contains no custom Rust or C glue. |
| Access control | Register, log in and log out. Exercise the owner and administrator workflows. Reject unauthorized reads and writes, including revoked sessions. |
| Booking lifecycle | Create, retrieve, list, change and delete reservations. Reject malformed input and invalid intervals. Validate stored rows before exposing them as domain values. |
| Consistency | Race overlapping writes for one room. Observe exactly one success and one conflict. Verify adjacent bookings, transaction rollback, retry behavior and persistence after restart in PostgreSQL. |
| Other clients | Import a batch through the shared domain library into SQLite. Call a test HTTPS API from the service and recover from a timeout without duplicating a booking. |
| Operations | Run unit and integration tests, deploy with Docker, correlate logs, pass the published soak thresholds and recover from a database outage. Verify backup, restore and upgrade on populated data. |

- [ ] Pass every row on a single Linux deployment host. Re-run the full candidate suite for each `v1.0.0-rc.N` revision. Record the exact compiler, runtime, packages, OS and service revision used.
- [ ] Qualify the seven native toolchains independently of the Docker deployment. Publish the compatibility policy, conformance report, release notes, checksums, SBOMs, provenance and [proof boundaries](docs/type-safety.md#proof-boundaries). Close all known release-blocking defects before tagging `v1.0.0`.

## Verification for every release

From compiler v0.3.0 onward, include the [documentation checks](#publication-and-maintenance) in release qualification.

1. **Start with the published rule.** Each fixture records the clause, source bytes, mode, enabled extensions, expected verdict and diagnostic. Executable fixtures also record output bytes, termination, permitted effects and any controlled choices or time observations.
2. **Test at multiple boundaries.** Check the Rust front end against expected judgments. Compare the Coq checker on its supported subset. Verify IR before lowering, then compare IR execution with native builds. Add a regression before fixing a mismatch and keep the original input.
3. **Resolve disagreements explicitly.** Classify each discrepancy as a compiler, runtime, Coq model, test or specification issue. Preserve the original expectation until the applicable rule has been reviewed. Record unsupported model cases separately from passes.
4. **Publish evidence with the artifact.** Run `sh proofs/check.sh` when the specification or proof sources change and for each release candidate. Report tested behavior, resource limits, known gaps and proved properties separately. End-to-end formal equivalence of Rust, LLVM and the specification remains a separate research goal.
