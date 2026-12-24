# Verifying and releasing the Linux compiler

Start with a clean checkout on Debian 13 x86-64. Follow the [source build prerequisites](compiler.md#install-from-source) and install Coq 8.20.1 with its standard library, GNU time and `python3-jsonschema`. Use an executable temporary filesystem outside the checkout. Run these commands from the repository root.

## Verify a candidate

```sh
out=$(mktemp -d)/candidate
sh scripts/candidate.sh "$out"
(cd "$out" && sha256sum -c SHA256SUMS)
```

The output directory must be new. This local dry run has no publication step. It records HEAD, compiler and language versions, platform, extension profile, Rust, LLVM, C and Coq versions. It installs the locked release build once. The installed suite, the full Coq audit with the shared Rust comparison, and packaging all use this installation. The SHA-256 values of the tested driver, compiler and static runtime are recorded in `installation.sha256` and checked against the extracted archive before sealing and again before publication. A sealed directory cannot be reused. A failed step exits unsuccessfully and leaves its log for inspection. Only use results from a successful run. Each change requires a fresh run.

The [candidate workflow](../.github/workflows/candidate.yml) runs on PRs targeting a release branch or main, pushes to release branches and manual dispatches. A PR verifies the test merge SHA. A release verifies the actual main SHA. Full verification evidence includes the manifest, version and test logs, fixture results, notes, limits, candidate measurements, the SBOM and checksums. GitHub Actions retains evidence for 30 days, subject to repository retention limits. Routine verification does not upload compiler binaries or create attestations. Timing measurements have no pass threshold; a failed or incomplete measurement does prevent sealing.

## Automatic CI checks

Both required jobs (`linux` and `verify`) report a result on pull requests to release branches and main. [CI selection](../scripts/ci_scope.py) compares the PR base with the test merge, or the previous push tip with the new tip. A final documentation commit cannot mask earlier code changes. A new push to the same PR cancels its superseded checks. Manual runs are independent.

| Change | Checks |
| --- | --- |
| Recognized prose only, such as the roadmap | Check nonempty UTF-8 text and test the CI selection rules. Skip Rust, LLVM and Coq installation. |
| README, tutorial, packaged walkthroughs, compatibility matrix, installation guide or third-party notices | Run the installed suite, pinned Rust cases and archive smoke test. |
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

The command runs the normal [proof audit](type-safety.md), including the assumption count and coqchk. It then runs [the comparison](../tests/compare.py) against those compiled modules. The [shared scalar cases](../tests/scalar_cases.py), the [diagnostic regressions](../tests/diagnostic_cases.py), the exact specification clock and a depth-limit probe use executable mode with no extensions. The Rust process reads the original bytes. Coq receives the same bytes as decimal ASCII values via `source_input.emit_input` and evaluates `Checking.check03 Executable core None`. The malformed UTF-8 fixture is intentional. No source text becomes Coq syntax.

Seventeen named [expanded execution cases](../tests/expanded_cases.py) now also enter the shared comparison: branches, short-circuit errors, finite loops and their rank notes, integer sets and metadata, membership, clamp and bounce policies, guarded and plain draws, and Unicode scalar and UTF-8 byte constraints. They retain the original independent Rust expectations. The comparison checks only the checker verdict, primary code and byte span; its JSON validator also checks the Rust loop-rank note on selected failures. Seeds and supplied draw ranks belong to execution tests and do not change either checker judgment. The remaining expanded cases and [differential runs](../tests/differential.py) are recorded separately in `compiler.log`.

The [function cases](../tests/function_cases.py) add nine shared judgments. Eight use executable mode and one uses `Checking.check03 Fragment core None` with the same bytes as the missing-entry probe. The Rust side selects `check --declarations` for that row. Each case records its mode. The four execution-only cases cover ordered draws, seeded calls and loop boundaries. Their outputs and the compiler's 256-frame limit are outside this comparison. The report lists execution-only inputs and unproved components separately.

Choose a new report path. The comparison refuses to overwrite a file. Each JSON record retains the specification clause, hex input, original expectation, ordered Rust diagnostics and both decisions. A decision contains verdict, stable code and half-open byte offsets. Coq exposes one primary diagnostic. Compare the first Rust diagnostic and check the full Rust sequence independently against its fixture. Counts use the first differing field, so a code mismatch can also have a different span.

| v0.2.0 branch comparison | Cases | Interpretation |
| --- | ---: | --- |
| Identical primary result | 167 | Includes clock, strict write, nominal mismatch, loop diagnostics, policy checks and Unicode length |
| Different verdict | 0 | Both checkers agree on acceptance or rejection for 167 comparable inputs |
| Different diagnostic code | 0 | All comparable primary codes match |
| Only the span differs | 0 | All comparable primary spans match |
| Unsupported | 2 | Pattern constraints and the probability extension |
| Resource limit | 1 | Rust stops at its nesting budget, Coq accepts |

The original 144 inputs retain their source bytes, clauses and Rust expectations; 17 expanded obligations and nine function judgments were added. The empty `if (true)` probe expects acceptance in both checkers. The [earlier comparison](https://github.com/Saku0512/Kakoi/blob/dd5701a821b317219335eded17a5fe03c3dcc51a/tests/coq-differences.json) recorded four code differences and nine span differences. The earlier 91 additions exercise competing failures and successful controls. Before their follow-up fixes, 19 differed in primary code and two more differed only in span. No code, span or verdict exceptions are allowed for comparable inputs.

The checker records flow dependence on the failing obligation. It considers independent operands and arguments when an expression fails and retains failed bindings for duplicate detection. Registration errors use the same ordering key as body diagnostics. An occurrence within a statement identifies the operator or name even when its spelling repeats. For syntax errors the EBNF recognizer supplies the viable parse endpoints used to locate the first unexpected token.

[Unsupported and limited cases](../tests/coq-differences.json) bind the clause, input SHA-256 and exact primary results. The inventory digest also covers matching cases, including the clause, exact input, profile, ordered diagnostic expectations and expected primary loop ranks. A missing case, changed or missing difference, new difference, verdict disagreement or drift from the Rust fixtures fails verification. For an intentional inventory change, review the changed cases and update `inventory_sha256` with the digest printed by the inventory check. Candidate checks validate the complete recorded comparison and counts against these expectations. After a successful comparison, the script compiles 26 Coq examples that prove the pinned primary summaries for the new inputs and runs `coqchk` on their module. These finite example proofs do not establish Rust or LLVM correctness. Review the clause and both results before changing a baseline, even for an improvement. Keep the original source and expected judgment.

## Package and measure separately

```sh
python3 scripts/package.py "$(mktemp -d)"
python3 scripts/benchmark.py --repeats 5 --level 0
```

Standalone packaging uses the source installer. The candidate script uses `--installed` to package the tested prefix without rebuilding. The archive, its checksum and `sbom.spdx.json` appear in the destination only after the relocation test and SBOM validation pass. The [archive instructions](install.md) describe the consumer environment. The test checks the SHA-256, unpacks into a Unicode path with spaces, restricts PATH to the packaged binaries and native tools, checks versions and doctor, executes the clock, verifies the seed-2026 battle transcript in the interpreter and at all four native levels, emits four intermediate formats and runs the linked binary after removing the compiler. It also checks every [English](guide.md) and [Japanese](guide.ja.md) transcript against the relocated driver, including `fmt`, localized diagnostics, `explain` and `repl`, compares localized and default JSON results and resolves local links in the packaged guides and [matrix](compatibility.md). The historical [benchmark report](benchmarks.md) records the workloads; each successful candidate attaches its actual `benchmarks.md` with the installed compiler, platform, tool versions, input digest and measurements. The candidate also measures the function sum and recursive and early-return examples. Timings depend on load and hardware and have no pass threshold.

### SBOM coverage

`scripts/sbom.py` generator 1.0.0 emits SPDX JSON 2.3. Its vendored [SPDX 2.3 schema](../schemas/spdx-2.3.schema.json) is pinned by SHA-256 in the generator and checked locally with `python3-jsonschema`; [schema attribution](../schemas/README.md) identifies the upstream source and terms. The generator reads the exact archive, its file hashes, the locked Cargo graph for `x86_64-unknown-linux-gnu`, Cargo package metadata and both notice tables. The archive digest and component file digests bind the document to the distribution. Normal dependencies enter the static build graph, while build helpers are identified separately; dead-code elimination may remove individual objects. The Rust standard-library inventory is drawn from reviewed notices for Rust 1.85.1, while the exact linked objects are not resolved to individual upstream crates. A changed Rust version requires a notice review. LLVM 19, GCC, glibc and libgcc are build tools or external system requirements, not packaged components. The generator and validator reject a missing notice component, altered archive or inconsistent relationship.

The archive, `sbom.spdx.json`, candidate evidence and candidate measurements are listed in `SHA256SUMS`. Publication downloads the staged assets and compares every byte with the tested bundle before making the draft public.

## GitHub release controls

For the public Saku0512/Kakoi repository, run `python3 -B scripts/release_policy.py` to check the live configuration. The distribution workflow checks it before transferring any release files and again after approval. A failed lookup or missing protection stops publication. Ordinary candidate checks run without GitHub administration access.

A repository administrator can provision missing settings from a reviewed checkout with `python3 -B scripts/release_policy.py --apply` and an authenticated GitHub CLI. This operation runs locally, never in Actions. It creates the following controls without replacing an existing ruleset of the same name or an existing reviewer list.

- Protect `main` and `release/v*` against deletion and force pushes. Require a PR with resolved discussions, an up-to-date branch and successful `linux` and `verify` checks from GitHub Actions (integration ID 15368). This personal repository requires zero approvals, with no mandatory code owner or last-push approval.
- Protect existing `v*` tags against updates and deletion. A maintainer may create a new tag. Specification tags have a separate namespace.
- Require manual approval from Saku0512 in `compiler-release` and restrict deployment to the `main` branch. The owner can approve their own dispatch. Administrator bypass must be disabled. The workflow receives no administrator credentials.

If an existing policy conflicts, review it in Settings. Rerunning the command fills in missing controls and verifies the result. The checks operate on the public rule and environment metadata. If the server leaves environment bypass enabled after creation, disable it in Settings before rerunning the check. Public ruleset responses can omit bypass actors. Review those lists separately with administrator access.

## Publication

1. The release maintainer reviews the candidate, checks the [MIT license](../LICENSE) and [third-party notices](../THIRD_PARTY_NOTICES.md) against the exact dependencies and Rust toolchain used for distribution. Review the [notes](RELEASE_NOTES.md) and [limits](KNOWN_LIMITS.md). Verify the compiler version in Cargo.toml, Cargo.lock and the packaged guide before the release PR. Merge `release/vX.Y.Z` into main only after verification.
2. Verify the [GitHub release controls](#github-release-controls) before enabling releases. A maintainer creates a protected compiler tag `vX.Y.Z` at the approved main revision. Specification tags use `spec-vX.Y.Z` and never publish compiler builds.
3. In Actions, manually dispatch **Compiler candidate** on main with the existing compiler tag. Leave the tag blank for verification only. The read-only job reruns all checks, validates the stable version and notices and transfers that exact bundle for seven days. The verification job sends the SHA-256 of `SHA256SUMS` separately as a job output. The publisher verifies it against the downloaded manifest before checking the assets. The publisher uses the GitHub-hosted Ubuntu runner's GitHub CLI and Cargo metadata; it does not build the compiler. Only the publish job requests contents write and attestation grants. After approval, it checks the manifest, checksums, checkout, tag target, live main head and absence of an existing release or draft. Then it attests the archive and SBOM separately, attaches an SPDX SBOM attestation to the archive, verifies all three against the repository, main revision and signer workflow, uploads a draft, downloads and compares every asset, rechecks main and makes the draft public. The archive is never rebuilt by the publisher.
4. On failure, inspect the evidence and any draft left by GitHub. A retry must use the full workflow and unchanged approved revision. Resolve an incomplete draft explicitly before retrying. Never overwrite published assets, move a released tag or reuse a version for changed bytes. Issue a new patch release for corrections.

Development archives are for verification. Packaging compares the Linux Cargo graph with the notice table. Packaging, candidate sealing and publication validation check both notice files against the checkout and [reviewed digests](../CONTRIBUTING.md#verify-before-review). They also compare the packaged installation guide, walkthroughs, matrix and all bundled examples with their source files. The maintainer reviews changes to dependency terms and confirms that the notices match the distribution toolchain before publishing.

Consumers can reproduce the checksum and attestation checks in [SECURITY.md](../SECURITY.md#release-verification). Use the exact approved tag and source SHA; a signature establishes origin and integrity within the named workflow. It does not prove that the compiler implements the language specification or that its dependencies are free from vulnerabilities. Record the first live public-release verification and any remaining discrepancies in #19 after approval. Candidate or PR verification alone cannot produce live publication attestations.
