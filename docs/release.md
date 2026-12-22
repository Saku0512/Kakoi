# Verifying and releasing the Linux compiler

Start with a clean checkout on Debian 13 x86-64. Follow the [source build prerequisites](compiler.md#install-from-source) and install Coq 8.20.1 with its standard library and GNU time. Use an executable temporary filesystem outside the checkout. Run these commands from the repository root.

## Verify a candidate

```sh
out=$(mktemp -d)/candidate
sh scripts/candidate.sh "$out"
(cd "$out" && sha256sum -c SHA256SUMS)
```

The output directory must be new. This local dry run has no publication step. It records HEAD, compiler and language versions, platform, extension profile, Rust, LLVM, C and Coq versions. It installs the locked release build once. The installed suite, the full Coq audit with the shared Rust comparison, and packaging all use this installation. The SHA-256 values of the tested driver, compiler and static runtime are recorded in `installation.sha256` and checked against the extracted archive before sealing and again before publication. A sealed directory cannot be reused. A failed step exits unsuccessfully and leaves its log for inspection. Only use results from a successful run. Each change requires a fresh run.

The [candidate workflow](../.github/workflows/candidate.yml) runs on PRs targeting a release branch or main, pushes to release branches and manual dispatches. A PR verifies the test merge SHA. A release verifies the actual main SHA. Full verification evidence includes the manifest, version and test logs, fixture results, notes, limits and checksums. GitHub Actions retains evidence for 30 days, subject to repository retention limits. Routine verification does not upload compiler binaries. Timing measurements are independent of release checks.

## Automatic CI checks

Both required jobs (`linux` and `verify`) report a result on pull requests to release branches and main. [CI selection](../scripts/ci_scope.py) compares the PR base with the test merge, or the previous push tip with the new tip. A final documentation commit cannot mask earlier code changes. A new push to the same PR cancels its superseded checks. Manual runs are independent.

| Change | Checks |
| --- | --- |
| Recognized prose only, such as the roadmap | Check nonempty UTF-8 text and test the CI selection rules. Skip Rust, LLVM and Coq installation. |
| README, tutorial, installation guide or third-party notices | Run the installed suite, pinned Rust cases and archive smoke test. |
| Ordinary Rust, Cargo or native test changes in a PR to a release branch | Run the same native checks. Compare the actual checker response and ordered diagnostics for every shared input against the pinned expectations. |
| Proofs, language specification, shared case inputs, clock, CI or unknown paths | Verify a full candidate, including the fresh Coq audit and live comparison. |

An unavailable or empty comparison, deletion, rename or special file selects full checks. Code targeting main and code pushed to a release branch also get full verification. Manual dispatch always verifies a fresh candidate, including when a tag is provided. Only a full run produces sealed evidence. The native check never substitutes recorded expectations for a live Coq run in release evidence.

Full CI builds independent Coq modules with up to three workers in a fresh directory. The draft specifications finish before checker sources enter the build. The assumption audit and kernel check must both succeed before the live comparison. To repeat this locally, install GNU Make and set `KAKOI_PROOF_JOBS=3` when running the candidate script. Local verification defaults to the serial build.

Run `python3 -B tests/ci_selection.py -v` to test selection. Run `sh scripts/check.sh` and `sh scripts/native_candidate.sh` for the two native checks. For release evidence use the full procedure above.

## Shared checker evidence

To repeat the comparison without packaging, use a fresh installation and the same checkout for both checkers.

```sh
work=$(mktemp -d)
PREFIX="$work" sh scripts/install.sh
PATH="$work/bin:$PATH" sh proofs/check.sh --compare "$work/compare.json"
```

The command runs the normal [proof audit](type-safety.md), including the assumption count and coqchk. It then runs [the comparison](../tests/compare.py) against those compiled modules. The [scalar inventory](../tests/scalar_cases.py), the exact specification clock and a depth-limit probe use executable mode with no extensions. The Rust process reads the original bytes. Coq receives the same bytes as decimal ASCII values via `source_input.emit_input` and evaluates `Checking.check03 Executable core None`. The malformed UTF-8 fixture is intentional. No source text becomes Coq syntax.

Choose a new report path. The comparison refuses to overwrite a file. Each JSON record retains the specification clause, hex input, original expectation, ordered Rust diagnostics and both decisions. A decision contains verdict, stable code and half-open byte offsets. Coq exposes one primary diagnostic. Compare the first Rust diagnostic and check the full Rust sequence independently against its fixture. Counts use the first differing field, so a code mismatch can also have a different span.

| Initial comparison | Cases | Interpretation |
| --- | ---: | --- |
| Identical primary result | 36 | Includes clock, strict write, nominal mismatch and Unicode length |
| Different verdict | 0 | Both checkers agree on acceptance or rejection for 49 comparable inputs |
| Different diagnostic code | 4 | Coq reports InvalidDeclaration for two unresolved types and unbounded wrap, and InvalidOperation for the nominal comparison |
| Only the span differs | 9 | Includes token extent, name location, constructor boundaries and selection among multiple errors |
| Unsupported | 3 | Control flow, pattern constraints and the probability extension |
| Resource limit | 1 | Rust stops at its nesting budget, Coq accepts |

[Known differences](../tests/coq-differences.json) bind the clause, input SHA-256 and exact primary results. The inventory digest also covers matching cases, including the clause, exact input, profile and ordered diagnostic expectations. A missing case, changed or missing difference, new difference, verdict disagreement or drift from the Rust fixtures fails verification. For an intentional inventory change, review the changed cases and update `inventory_sha256` with the digest printed by the inventory check. Candidate checks also validate the complete recorded comparison and counts against these expectations. Review the clause and both results before changing a baseline, even for an improvement. Keep the original source and expected judgment. These observations neither resolve the diagnostic discrepancies nor prove correctness of Rust or LLVM.

## Package and measure separately

```sh
python3 scripts/package.py "$(mktemp -d)"
python3 scripts/benchmark.py --repeats 5 --level 0
```

Standalone packaging uses the source installer. The candidate script uses `--installed` to package the tested prefix without rebuilding. The archive and its checksum appear in the destination only after the relocation test passes. The [archive instructions](install.md) describe the consumer environment. The test checks the SHA-256, unpacks into a Unicode path with spaces, restricts PATH to the packaged binaries and native tools, checks versions and doctor, executes the clock, emits four intermediate formats and runs the linked binary after removing the compiler. The [benchmark report](benchmarks.md) records the workloads and measurements. Timings depend on load and hardware and have no pass threshold.

## Publication

1. The release maintainer reviews the candidate, checks the [MIT license](../LICENSE) and [third-party notices](../THIRD_PARTY_NOTICES.md) against the exact dependencies and Rust toolchain used for distribution. Review the [notes](RELEASE_NOTES.md) and [limits](KNOWN_LIMITS.md). Set the stable compiler version and update Cargo.lock in the release PR. Merge `release/vX.Y.Z` into main only after verification.
2. Configure the GitHub environment `compiler-release` with required reviewers and protection for main before enabling releases. This repository does not configure environment reviewers. A maintainer creates a protected compiler tag `vX.Y.Z` at the approved main revision. Specification tags use `spec-vX.Y.Z` and never publish compiler builds.
3. In Actions, manually dispatch **Compiler candidate** on main with the existing compiler tag. Leave the tag blank for verification only. The read-only job reruns all checks, validates the stable version and notices and transfers that exact bundle for seven days. The verification job sends the SHA-256 of `SHA256SUMS` separately as a job output. The publisher verifies it against the downloaded manifest before checking the assets. The publisher uses the GitHub-hosted Ubuntu runner's GitHub CLI and Cargo. Only the publish job requests contents write access. It checks the manifest, checksums, checkout, tag target, live main head and absence of an existing release or draft before creating the release. The archive is never rebuilt by the publisher.
4. On failure, inspect the evidence and any draft left by GitHub. A retry must use the full workflow and unchanged approved revision. Resolve an incomplete draft explicitly before retrying. Never overwrite published assets, move a released tag or reuse a version for changed bytes. Issue a new patch release for corrections.

Development archives are for verification. Packaging compares the Linux Cargo graph with the notice table. Packaging, candidate sealing and publication validation check both notice files against the checkout and [reviewed digests](../CONTRIBUTING.md#verify-before-review). They also compare the packaged installation guide and clock with their source files. The maintainer reviews changes to dependency terms and confirms that the notices match the distribution toolchain before publishing.
