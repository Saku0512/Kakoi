# Verifying and releasing the compiler

Start with a clean checkout on Debian 13 x86-64. Follow the [source build prerequisites](compiler.md#install-from-source) and install Coq 8.20.1 with its standard library, GNU time and `python3-jsonschema`. Use an executable temporary filesystem outside the checkout. Run these commands from the repository root.

## Verify a candidate

```sh
out=$(mktemp -d)/candidate
sh scripts/candidate.sh "$out"
(cd "$out" && sha256sum -c SHA256SUMS)
```

The output directory must be new. This local dry run has no publication step. It records HEAD, compiler and language versions, platform, extension profile, Rust, LLVM, C and Coq versions. It installs the locked release build once. The installed suite, the full Coq audit with the shared Rust comparison, and packaging all use this installation. The SHA-256 values of the tested driver, compiler and static runtime are recorded in `installation.sha256` and checked against the extracted archive before sealing and again before publication. A sealed directory cannot be reused. A failed step exits unsuccessfully and leaves its log for inspection. Only use results from a successful run. Each change requires a fresh run.

The [candidate workflow](../.github/workflows/candidate.yml) runs on PRs targeting a release branch or main, pushes to release branches and manual dispatches. A PR verifies the test merge SHA. A release verifies the actual main SHA. Full verification evidence includes the manifest, version and test logs, fixture results, notes, limits, candidate measurements, the SBOM and checksums. GitHub Actions retains evidence for 30 days, subject to repository retention limits. PRs affecting the transfer or publication gate also rehearse the seven native transfers with one-day retention. Manual runs transfer the native packages for seven days, even with a blank tag. Neither a PR nor a blank tag can request signing or publication. Timing measurements have no pass threshold; a failed or incomplete measurement does prevent sealing.

## Automatic CI checks

Both required jobs (`linux` and `verify`) report a result on pull requests to release branches and main. [CI selection](../scripts/ci_scope.py) compares the PR base with the test merge, or the previous push tip with the new tip. A final documentation commit cannot mask earlier code changes. A new push to the same PR cancels its superseded checks. Manual runs are independent.

| Change | Checks |
| --- | --- |
| Recognized prose only, such as the roadmap | Check nonempty UTF-8 text and test the CI selection rules. Skip Rust, LLVM and Coq installation. |
| README, tutorial, packaged walkthroughs, compatibility matrix, installation guide or third-party notices | Run the installed suite, pinned Rust cases and archive smoke test. |
| Ordinary Rust, Cargo or native test changes in a PR to a release branch | Run the same native checks. Compare the actual checker response and ordered diagnostics for every shared input against the pinned expectations. |
| Proofs, language specification, shared case inputs, clock, CI or unknown paths | Verify a full candidate, including the fresh Coq audit and live comparison. |

An unavailable or empty comparison, deletion, rename or special file selects full checks. Code targeting main and code pushed to a release branch also get full verification. Manual dispatch always verifies a fresh candidate, including when a tag is provided. Only a full run produces sealed evidence. The native check never substitutes recorded expectations for a live Coq run in release evidence.

Full CI builds independent Coq modules with up to three workers in a fresh directory. The draft specifications finish before checker sources enter the build. The assumption commands are distributed across the workers left beside `coqchk`, and their combined count is checked before continuing. Candidate verification also overlaps that clean proof audit with the Rust distribution check; the live comparison starts only after both succeed. The live comparison distributes its independent Coq evaluations across the same worker budget, then kernel-checks every generated comparison module without rechecking the already audited dependencies. Package validation overlaps the benchmark run after comparison succeeds. The assumption audit and kernel check remain prerequisites for the comparison. To repeat this locally, install GNU Make and set `KAKOI_PROOF_JOBS=3` when running the candidate script. Local verification defaults to the serial build.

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

The [function cases](../tests/function_cases.py) add 14 shared judgments. Thirteen use executable mode and one uses `Checking.check03 Fragment core None` with the same bytes as the missing-entry probe. The Rust side selects `check --declarations` for that row. Each case records its mode. The shared rows include self and mutual recursion, skipped calls, string returns, early exits from nested loops and arity errors in both directions. The five execution-only cases cover ordered and recursive draws, seeded calls and loop boundaries. Their outputs and the compiler's 256-frame limit are outside this comparison. The report lists execution-only inputs and unproved components separately.

The [reservation cases](../tests/reservation_cases.py) add four byte-identical v0.3.0 judgments: one valid reservation, a reversed interval, an invalid guest name and swapped nominal IDs. Coq comparison covers the source verdict, primary code and byte span. Installed execution tests separately compare the reservation output through KIR interpretation and native `-O0` through `-O3`; this does not extend the formal claim to Rust KIR, LLVM or packaged binaries.

The [v0.4.0 cases](../tests/v040_cases.py) add 16 shared judgments across checked integer widths, exact rationals, binary64, open and strided ranges, directional corrections, array access and constraints, and accepted or rejected composite writes. The [differential suite](../tests/differential.py) separately runs both v0.4.0 release scenarios through the interpreter and native `-O0` through `-O3`. It requires byte-identical output, and requires the failed booking update to produce the same diagnostic without output in every mode. The prior v0.3.0 comparison and differential fixtures remain in the same inventories.

The [v0.5.0 cases](../tests/v050_cases.py) use `Checking.check03 Executable allFeatures None` on the same bytes as Rust. Seven matching judgments cover sets, draws, exact odds, random replacement, family routing, a pure expression and a draw followed by a pure expression. The latter two are checker comparisons, not a proof of native optimization. Two transition boundaries remain explicit: Coq's source checker accepts a known transition cycle that Rust rejects, and Coq reports `InvalidOperation` where Rust reports `InvalidOrigin` for unequal starting members. The independent Coq family model proves a repeated visit fails before commit. Installed tests replay the unchanged specification attack trace, including exhausted and incompatible traces, and run the `Pet` transitions in the interpreter and all native optimization levels.

Choose a new report path. The comparison refuses to overwrite a file. Each JSON record retains the specification clause, hex input, original expectation, ordered Rust diagnostics and both decisions. A decision contains verdict, stable code and half-open byte offsets. Coq exposes one primary diagnostic. Compare the first Rust diagnostic and check the full Rust sequence independently against its fixture. Counts use the first differing field, so a code mismatch can also have a different span.

| Current shared comparison | Cases | Interpretation |
| --- | ---: | --- |
| Identical primary result | 201 | Includes the seven matching v0.5.0 judgments |
| Different verdict | 1 | Coq source checker accepts a known transition cycle |
| Different diagnostic code | 1 | Unequal family origins: `InvalidOperation` in Coq, `InvalidOrigin` in Rust |
| Only the span differs | 0 | All comparable primary spans match |
| Unsupported | 1 | Probability extension |
| Resource limit | 1 | Rust stops at its nesting budget, Coq accepts |

The earlier 144-case coverage remains with required source syntax migration, including the `var` case becoming `mutable-let`; one declared-nominal control, 17 expanded obligations, 14 function judgments, four reservation judgments, 16 v0.4.0 judgments and seven matching v0.5.0 judgments were added. The empty `if (true)` and pattern probes now expect acceptance in both checkers. The [earlier comparison](https://github.com/Saku0512/Kakoi/blob/dd5701a821b317219335eded17a5fe03c3dcc51a/tests/coq-differences.json) recorded four code differences and nine span differences. The earlier 91 additions exercise competing failures and successful controls. Before their follow-up fixes, 19 differed in primary code and two more differed only in span. The two v0.5.0 transition differences are pinned separately from matching obligations.

The checker records flow dependence on the failing obligation. It considers independent operands and arguments when an expression fails and retains failed bindings for duplicate detection. Registration errors use the same ordering key as body diagnostics. An occurrence within a statement identifies the operator or name even when its spelling repeats. For syntax errors the EBNF recognizer supplies the viable parse endpoints used to locate the first unexpected token.

[Pinned differences](../tests/coq-differences.json) bind the clause, input SHA-256 and exact primary results. The inventory digest also covers matching cases, including the clause, exact input, profile, ordered diagnostic expectations and expected primary loop ranks. A missing case, changed or missing difference, new difference or drift from the Rust fixtures fails verification. For an intentional inventory change, review the changed cases and update `inventory_sha256` with the digest printed by the inventory check. Candidate checks validate the complete recorded comparison and counts against these expectations. After a successful comparison, the script compiles 58 Coq examples that prove the pinned primary summaries for matching inputs and runs `coqchk` on their module. These finite example proofs do not establish Rust or LLVM correctness. Review the clause and both results before changing a baseline, even for an improvement. Keep the original source and expected judgment.

## Package and measure separately

```sh
python3 scripts/package.py "$(mktemp -d)"
python3 scripts/benchmark.py --repeats 5 --level 0
```

Standalone packaging uses the source installer. The candidate script uses `--installed` to package the tested prefix without rebuilding. The archive, its checksum and `sbom.spdx.json` appear in the destination only after the relocation test and SBOM validation pass. The [archive instructions](install.md) describe the consumer environment. The test checks the SHA-256, unpacks into a Unicode path with spaces, restricts PATH to the packaged binaries and native tools, checks versions and doctor, executes the clock, verifies the seed-2026 battle transcript in the interpreter and at all four native levels, emits four intermediate formats and runs the linked binary after removing the compiler. It also checks every [English](guide.md) and [Japanese](guide.ja.md) transcript against the relocated driver, including `fmt`, localized diagnostics, `explain` and `repl`, compares localized and default JSON results and resolves local links in the packaged guides and [matrix](compatibility.md). The historical [benchmark report](benchmarks.md) records the workloads; each successful candidate attaches its actual `benchmarks.md` with the installed compiler, platform, tool versions, input digest and measurements. The candidate also measures the function sum and recursive and early-return examples. Timings depend on load and hardware and have no pass threshold.

### SBOM coverage

`scripts/sbom.py` generator 1.2.0 emits SPDX JSON 2.3. Its vendored [SPDX 2.3 schema](../schemas/spdx-2.3.schema.json) is pinned by SHA-256 in the generator and checked locally with `python3-jsonschema`; [schema attribution](../schemas/README.md) identifies the upstream source and terms. The generator reads the exact archive, its file hashes, the locked Cargo graph for `x86_64-unknown-linux-gnu`, Cargo package metadata and both notice tables. CI also validates the Debian document from native packaging and the sealed release candidate, plus all seven transferred native documents when distribution metadata changes or a release is dispatched, with upstream `spdx-tools` 0.8.5; format fixtures are checked separately. Every archived file includes the SPDX-required SHA-1 and a SHA-256; archive integrity continues to use SHA-256. External registry crates have `pkg:cargo/NAME@VERSION` PURLs; workspace crates and Rust standard-library components do not claim crates.io identities. The archive digest and component file digests bind the document to the distribution. Native SBOMs now record direct target-resolved Cargo edges and a relative SPDX reference to their paired dependency inventory; that inventory carries the reciprocal SBOM and archive digests without a circular hash. It records release-profile feature selection and observed system tool/library baselines, explicitly leaving unobserved versions unknown. Normal dependencies enter the shipped product graph, while build helpers and qualification-only crates are identified separately; dead-code elimination may remove individual objects. The distribution has no single declared or concluded license because it combines Kakoi MIT code and separately licensed components. Workspace MIT conclusions follow the bundled LICENSE; external Cargo and Rust licenses remain declarations from reviewed notices. The Kakoi repository and exact source commit are recorded; unverified upstream suppliers and object-level attribution are not invented. The Rust standard-library inventory is drawn from reviewed notices for Rust 1.85.1. A changed Rust version requires a notice review. LLVM 19, GCC, glibc and libgcc are build tools or external system requirements, not packaged components. The generator and validator reject a missing notice component, altered archive or inconsistent relationship.

Release qualification scans the sealed Debian SBOM and seven native SBOMs with a
SHA-256-pinned Grype binary. Download the candidate evidence and `sca-native-*`
artifacts to inspect `index.json` and the raw per-target `*.grype.json` results.
The index records the scanner and database versions, SBOM digests and findings.
The scheduled published-SBOM scan repeats this check against the latest release
and verifies the published checksum inventory first. Scanner findings need a
separate impact review; `security/vex.json` holds only evidence-backed review
states. A database or network failure blocks qualification, while a finding
does not by itself establish whether released Kakoi code is affected.

This local Debian proof bundle has its own `SHA256SUMS` and installation hashes. Its archive and SBOM stay in CI. Each [native distribution](native_distribution.md) records its own toolchain, dependencies, file hashes and notices. Publication revalidates every package and checks each SPDX document against the pinned schema.

## GitHub release controls

For the public Saku0512/Kakoi repository, run `python3 -B scripts/release_policy.py` to check the live configuration. The distribution workflow checks it before transferring the Debian proof bundle and again after approval. A failed lookup or missing protection stops publication. Ordinary candidate checks run without GitHub administration access.

A repository administrator can provision missing settings from a reviewed checkout with `python3 -B scripts/release_policy.py --apply` and an authenticated GitHub CLI. This operation runs locally, never in Actions. It creates the following controls without replacing an existing ruleset of the same name or an existing reviewer list.

- Protect `main` and `release/v*` against deletion and force pushes. Require a PR with resolved discussions, an up-to-date branch and successful `linux` and `verify` checks from GitHub Actions (integration ID 15368). This personal repository requires zero approvals, with no mandatory code owner or last-push approval.
- Protect existing `v*` tags against updates and deletion. A maintainer may create a new tag. Specification tags have a separate namespace.
- Require manual approval from Saku0512 in `compiler-release` and restrict deployment to the `main` branch. The owner can approve their own dispatch. Administrator bypass must be disabled. The workflow receives no administrator credentials.

If an existing policy conflicts, review it in Settings. Rerunning the command fills in missing controls and verifies the result. The checks operate on the public rule and environment metadata. If the server leaves environment bypass enabled after creation, disable it in Settings before rerunning the check. Public ruleset responses can omit bypass actors. Review those lists separately with administrator access.

## Publication

1. The release maintainer reviews the candidate, checks the [MIT license](../LICENSE) and [third-party notices](../THIRD_PARTY_NOTICES.md) against the exact dependencies and Rust toolchain used for distribution. Review the [notes](RELEASE_NOTES.md) and [limits](KNOWN_LIMITS.md). Verify the compiler version in Cargo.toml, Cargo.lock and the packaged guide before the release PR. Merge `release/vX.Y.Z` into main only after verification.
2. Verify the [GitHub release controls](#github-release-controls) before enabling releases. A maintainer creates a protected compiler tag `vX.Y.Z` at the approved main revision. Specification tags use `spec-vX.Y.Z` and never publish compiler builds.
3. Dispatch **Compiler candidate** on main with that tag. A blank tag verifies only. Each native job hashes the five package files before and after the installation test. Windows builds the MSI from the exact tested archive and exercises its per-user installation and removal. The read-only gate rechecks all seven transfers and the separate MSI transfer against their receipts. A failed or skipped build, missing result, expired transfer, wrong revision or changed file blocks publication. Job outputs carry receipts and the separate Debian bundle checksum digest. Transfers are specific to this run and attempt.
4. After approval, only the protected publisher receives write and signing permissions. It checks the live v0.4.0 root installer against its pinned SHA-256 (`35be2423c7714dd9bee4f4419e38c5409e2df921f0a7e2704185ed81ac108ff4`) and the v0.4.0 site archive after normalizing that archive's version-qualified URL comment. It also checks live refs, the checkout, absence of a previous release or draft, proof evidence, all receipts and target metadata. It builds a fresh public inventory of seven packages, the MSI and its sidecars, and the reviewed `install.sh` without rebuilding binaries. It attests the inventory subjects and checksum manifest, attaches seven SPDX predicates and verifies provenance for all eight binary assets against the authorized workflow and main commit. The MSI metadata binds it to the Windows archive SBOM; it is unsigned unless the metadata explicitly changes in a reviewed release. It checks the stable release title, notes and prerelease flag against the tested candidate. It records the private draft ID and checks every uploaded asset ID, size and SHA-256 digest before and after downloading and comparing all bytes. Missing digests or changed IDs stop publication. It rechecks the tag and main and publishes that draft by ID in a single PATCH. GitHub does not combine those checks and publication in one transaction. Keep other writers off the draft and refs during this step.
5. If validation fails, inspect the evidence and resolve any incomplete draft explicitly before rerunning the entire workflow. Never overwrite published assets or move a released tag. Use a new patch release for corrections.

Merging the verified release branch leaves the v0.4.0 site live. After the v0.5.0 release is published, dispatch **Pages documentation** on `main` and confirm it deployed the stable site from the tagged `main` revision. The Pages gate rejects a missing, draft or prerelease v0.5.0 release, or a tag that does not point to the checked revision. Release branches and tags do not start Pages publication. The staged site keeps the published v0.3.0 and v0.4.0 archives available alongside the current pages.

## Verify a native release

Download all assets from the approved tag into a fresh directory. Expect five files per target (archive, checksum, SPDX document, dependency inventory and notices), the MSI, MSI checksum, MSI metadata, `install.sh`, six Debian evidence files, notes, limits, `candidate.json` and `SHA256SUMS`. The schema 2 index records the tag, full revision, per-target and installer SHA-256 values and digest-specific GitHub attestation links. Use the approved commit independently of the downloaded index.

From a trusted checkout at that commit, set `assets` to the absolute download directory, `sha` to the full commit and `tag` to the compiler tag. With Python 3.11+, GitHub CLI and GNU coreutils, verify before extraction.

```sh
(
    set -e
    export KAKOI_ASSETS="${assets:?}" KAKOI_SHA="${sha:?}" KAKOI_TAG="${tag:?}"
    PYTHONPATH=scripts python3 -B - <<'PY'
import json, os, subprocess
from pathlib import Path
import provenance
from native_release import SLOTS
from native_install import digest

root = Path(os.environ["KAKOI_ASSETS"])
repo, sha = "Saku0512/Kakoi", os.environ["KAKOI_SHA"]
def gh(*args):
    return subprocess.check_output(["gh", *args])
provenance.verified(root / "SHA256SUMS", repo, sha, provenance.PROVENANCE, gh)
subprocess.run(["sha256sum", "--strict", "-c", "SHA256SUMS"], cwd=root, check=True)
index = json.loads((root / "candidate.json").read_bytes())
if (index["revision"] != sha or index["tag"] != os.environ["KAKOI_TAG"]
        or set(index["targets"]) != set(SLOTS)):
    raise SystemExit("Wrong candidate")
for item in index["targets"].values():
    provenance.verify(root / item["archive"], root / item["sbom"], repo, sha, gh)
posix = index["installers"]["posix"]
windows = index["installers"]["windows_x64"]
msi = root / windows["msi"]
metadata = json.loads((root / windows["metadata"]).read_bytes())
if (posix["sha256"] != digest(root / posix["script"])
        or any(windows["sha256"][name] != digest(root / name)
               for name in windows["sha256"])
        or metadata["msi_sha256"] != digest(msi)
        or metadata["archive_sha256"] != digest(root / metadata["archive"])
        or metadata["revision"] != sha or metadata["version"] != index["compiler"]
        or metadata["target"] != "x86_64-pc-windows-msvc"
        or metadata["sbom"] != windows["sbom"]
        or metadata["code_signing"] != windows["code_signing"]):
    raise SystemExit("Wrong installer metadata")
provenance.verified(msi, repo, sha, provenance.PROVENANCE, gh)
PY
)
```

Stop on any failure. A signature establishes origin and integrity within the named workflow. It does not prove compiler correctness. The [v0.1.0 procedure](../SECURITY.md#release-verification) applies to the earlier single-archive format. Only an approved release can produce live publication attestations.
