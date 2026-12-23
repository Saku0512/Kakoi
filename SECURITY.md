# Kakoi security policy

[日本語](SECURITY.ja.md)

**[Report a vulnerability privately](https://github.com/Saku0512/Kakoi/security/advisories/new).** Keep sensitive details out of public issues, pull requests, discussions and CI logs.

## Supported Versions

Before the first compiler release (v0.1.0 for x86-64 Linux with glibc), all builds are unsupported development builds. We welcome reports against `main`, `release/v0.1.0` and candidate archives. Include the commit because development builds can share a version number.

Starting with v0.1.0, the security fix target is the latest published patch in the 0.1 series, excluding prereleases. We make no backport commitment for older patches. The [language edition v0.3.0](docs/language-specification.md) has separate versioning. A specification tag or CI artifact does not qualify as a compiler release.

## Reporting a Vulnerability

Sign in to GitHub and use the private link above or open **Security and quality → Advisories → Report a vulnerability** in **Saku0512/Kakoi**. If the form is unavailable, keep the details private. A public question should ask only how to contact the maintainer privately.

Include what you know, even if you cannot reproduce the problem reliably.

- Identify the affected component, compiler version or commit, download source and archive digest if relevant.
- Describe the impact, required conditions, expected result and observed behavior.
- Give the OS, architecture, tool versions, flags and minimal steps or a reduced input. Strip credentials, personal data and unrelated source from examples and logs.

## Coordinated Vulnerability Disclosure

The repository owner, Saku0512, monitors GitHub notifications and the private advisory queue, acknowledges reports there and leads triage. The owner checks reproducibility, impact and affected versions, explains the decision and discusses mitigations with the reporter. There is no fixed response deadline.

Keep discussion and fixes private during triage. Limit additional advisory and private fork access to people needed for investigation, repair or review. Coordinate a regression test, a fix or workaround, disclosure timing and credit with the reporter. Publish affected versions, impact, mitigation and any fixed version in a security advisory. Ship corrections as new releases and preserve published assets.

## Compiler Security Model

Type safety is a statement about the [formal model](docs/type-safety.md). Each step from source text to a running native program needs its own evidence.

| Layer | Evidence and limits |
| --- | --- |
| Language | For [accepted modules](docs/type-safety.md#checking-function-modules), the model preserves the machine invariant and avoids `Stuck` on every finite schedule. A diagnostic is a defined outcome. Termination is not guaranteed. |
| Coq | The checker soundness and finite-schedule results depend on the stated premises and the Coq kernel. The assumption audit and `coqchk` check the formal development. They do not discharge a theorem’s explicit premises. Some source judgments share scanning and elaboration with the checker. Full independent correspondence to the specification remains open. See the [proof boundaries](docs/type-safety.md#proof-boundaries). |
| Rust compiler | Tests and the [shared Rust/Coq comparison](docs/release.md#shared-checker-evidence) check selected inputs. Agreement on this corpus cannot establish equivalence on all inputs. |
| LLVM backend | IR verification and native output tests exercise lowering and optimization. Correct code generation through LLVM and the system linker remains unproved. |
| Runtime | The static runtime manages values in an arena. [Reviewed Rust boundaries](docs/unsafe-boundaries.md) record the private ABI contracts and tests for memory handling, output and failures. Memory safety across the private ABI and correctness of native execution remain unproved. |
| Distribution | Checksums bind the archive to a digest. They cannot authenticate its builder or prove that the executable implements the specification. |

## Trust Boundaries

Treat source files, build scripts and executables as separate inputs. Check the origin of the compiler, matching runtime, LLVM tools, linker and system libraries. Review `PATH`, `KAKOI_LLVM_BIN`, `CC` and `KAKOI_RUNTIME` before invoking native tools. Keep the compiler and runtime from the same build.

## Supply Chain Security

The [CI policy](docs/ci-security.md) covers locked dependencies, `cargo-deny`, pinned Action commits and job permissions. [Release controls](docs/release.md#github-release-controls) require checks and manual publication approval. Dependabot version updates and scheduled advisory checks start only after their respective configurations reach `main`. A passing PR check does not establish that either schedule has run. The [roadmap](ROADMAP.md#security-and-supply-chain) tracks SBOMs and build provenance attestations as planned work.

## Release Verification

Use the [GitHub release](https://github.com/Saku0512/Kakoi/releases) for the intended compiler tag in **Saku0512/Kakoi**. Compare the tag’s commit with `revision` in the attached `candidate.json`. For `v0.1.0`, check that `compiler` is `0.1.0` and `target` is `x86_64-unknown-linux-gnu`. Stop if anything differs or is missing.

Download the v0.1.0 archive and checksum below from that same release. Before extraction, run this block in the download directory with `sha256sum` and `cmp`.

```sh
(
    actual=$(sha256sum kakoi-0.1.0-x86_64-unknown-linux-gnu.tar.gz) || exit 1
    printf '%s\n' "$actual" | cmp - kakoi-0.1.0-x86_64-unknown-linux-gnu.tar.sha256 || exit 1
    echo "Checksum OK"
)
```

Proceed only if the block succeeds and prints `Checksum OK`. It compares the full checksum record, including the filename. Release metadata and matching files from one source cannot independently establish provenance. Only install from a trusted source.

Follow the [installation guide](docs/install.md) using a fresh prefix. The guide sets `prefix` and unsets `KAKOI_RUNTIME` for the checks. Before changing `PATH`, confirm that `"$prefix/bin/kakoi" doctor` succeeds and `"$prefix/bin/kakoi" run "$prefix/examples/clock.koi"` prints `Saku 0`. This tests the new installation even if an older compiler is already on the system.

## Security Limitations

The [compiler subset and work limits](docs/KNOWN_LIMITS.md) leave some programs unchecked. A resource limit gives no verdict on validity. Kakoi provides no sandbox. Both `kakoi run` and `kakoi run --interpret` execute program logic. Isolate untrusted inputs and programs from secrets and writable host files, restrict network access and limit CPU, memory and output even during compilation.
