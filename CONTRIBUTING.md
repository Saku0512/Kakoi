# Contributing to Kakoi

English is the primary language for code, diagnostics and documentation. Keep the [Japanese quick start](README.ja.md) synchronized with the [English README](README.md). Kakoi's original code, proofs, documentation, examples and artwork, including the logo and mascot, use the [MIT license](LICENSE). Keep third-party attribution intact.

For a suspected security issue, follow the [private reporting instructions](SECURITY.md) or [日本語の報告手順](SECURITY.ja.md). Keep sensitive examples, logs and regression cases out of public contributions until disclosure is coordinated.

## Start a change

The active compiler line is `release/v0.5.0`. Create a work branch from its current tip. For example, from a clean checkout with the project as `origin`, run the following commands.

```sh
git fetch origin release/v0.5.0
git switch -c fix/strict-write-span FETCH_HEAD
```

Keep a change focused on its issue. For a defect, preserve the smallest failing input, its expected result and the relevant specification clause. For generated cases, record the seed and iteration. Confirm the failure before changing the implementation. A compiler change does not change the [language edition](docs/language-specification.md).

## Verify before review

Use the [Debian 13 prerequisites](docs/compiler.md#install-from-source) and Python 3.9 or later. Run from the repository root.

```sh
sh scripts/check.sh
git diff --check
git diff --cached --check
```

The suite checks formatting, Rust tests, the installed commands, [tutorial examples](docs/tutorial.md), the scalar coverage map, release checks and generated native cases. For longer runs see [reproducible checks](docs/compiler.md#reproducible-generated-checks). Run `cargo clippy --locked --workspace --all-targets -- -D warnings` with Clippy installed for Rust changes.

When changing the specification or proofs, run `sh proofs/check.sh` with Coq 8.20.1 and its standard library. For shared checker changes, run the [Rust and Coq comparison](docs/release.md#shared-checker-evidence). Retain changed outcomes for review. Do not update an expectation just to make a test pass.

See [CI security and branch retention](docs/ci-security.md) for dependency checks, Action updates and automatic cleanup of merged work branches.

For a dependency change, review Cargo.lock, the Linux target graph and [third-party notices](THIRD_PARTY_NOTICES.md). The release checks compare the active Cargo package names, versions and license expressions against the notice table. Review the Rust standard library and bundled objects separately when the distribution toolchain changes.

The package checks the complete bytes of both notice files. When a notice needs to change, compare the upstream license texts, copyright lines and dependency versions before updating the corresponding `NOTICE_SHA256` entry in [the packaging script](scripts/package.py) with the output of `sha256sum LICENSE THIRD_PARTY_NOTICES.md`. Include the reason and the sources reviewed in the PR. A matching digest only confirms the reviewed bytes were preserved.

## Review the security policies

Update both policies together. Run `python3 -B tests/security.py SecurityDocs -v` with the [security check prerequisites](docs/ci-security.md#checks). CI checks the reporting destination, local links and heading anchors, version and target, and both copies of the checksum command. It runs the reviewed command against valid, missing and mismatched files. A bilingual reviewer should compare the support window, requested information, triage and disclosure duties, all six assurance boundaries, limitations and the status of planned controls. Check each link and run the verification instructions against the matching test archive and a mismatched checksum.

For changes to the reporting route, confirm that private reporting is enabled in the repository settings. With an account without admin or security permissions, open **Security and quality → Advisories → Report a vulnerability** and follow the private link in each policy. Confirm the same repository and report form on all three paths. Stop before submitting. An administrator sees the draft advisory editor instead. Record only the date and outcome in the related PR or the [active release tracker](https://github.com/Saku0512/Kakoi/issues/254). Omit report contents and private screenshots.

## Open a pull request

Push your work branch and select **release/v0.5.0** as the base. Link the issue, describe the behavior before and after the change, identify affected commands and list the checks you ran. Include any remaining limits and relevant proof boundaries. Review the complete diff for unintended changes, error handling and stale examples. Address findings with regression tests and repeat the affected checks.

Update the active candidate entry in the [compiler changelog](CHANGELOG.md) for user-visible changes. Keep it marked as a candidate until publication and use the actual publication date when finalizing the release notes. Follow the [compiler roadmap](ROADMAP.md#versioning-and-compatibility) for compatibility and versioning.

## Release handoff

Once the candidate satisfies the release checklist, a maintainer opens the release PR from `release/v0.5.0` to `main`. The [release guide](docs/release.md) covers candidate verification, the approval process and the separate publication workflow. Ordinary contributions do not publish releases.
