# CI security and merged branches

## Dependency updates

[Dependabot](../.github/dependabot.yml) reads its configuration from the default branch, `main`.
Until that file reaches main, the release-branch copy is a proposed configuration.
Weekly version updates target `release/v0.4.0` on Mondays in Japan.
Cargo runs at 09:00 for the root workspace and lockfile. GitHub Actions runs at 09:30
for workflows and supported Action references. Update both targets on main when
the active release line changes. [Security updates](https://docs.github.com/en/code-security/reference/supply-chain-security/dependabot-options-reference#target-branch)
are configured separately on the default branch. Review affected release branches
and backport fixes through their own PRs.

After activation, open **Insights → Dependency graph → Dependabot** on GitHub.
For each ecosystem, inspect recent job logs and record the target, successful
resolution and next scheduled run in #62. A successful check may find no updates.
Check security alerts and security update settings separately.

Review updates like other PRs. Require the normal branch checks and review the
manifest, lockfile, license expressions, feature changes and [notices](../THIRD_PARTY_NOTICES.md).
For external Actions, inspect the upstream release notes and diff. Resolve the
version in the intended repository with `git ls-remote --tags`, peeling annotated
tags to the commit. Verify the upstream commit, then update the full 40-character
SHA and adjacent version comment together. Apply the same review to nested
composite actions, reusable workflows and any future attestation step.
Local references stay relative to the checkout.

## Checks

On Linux x86-64 use Cargo, Git, curl, GNU tar, sha256sum, Python 3.11+ and PyYAML.
From the repository root run the following commands.

```sh
python3 -B scripts/check_workflows.py
python3 -B tests/security.py -v
sh scripts/check_dependencies.sh
```

The [dependency script](../scripts/check_dependencies.sh) downloads the upstream
cargo-deny 0.22.3 Linux musl archive into a temporary directory. It checks the
pinned SHA-256 before extraction. When upgrading, review the release and confirm
the exact asset digest independently before changing both values. The script invokes the
verified executable directly with `--workspace --locked check advisories bans licenses sources`
and isolated controls. The MIT fixture must pass. A GPL-only fixture and a local
Git dependency must fail with the expected license and source diagnostics.
The workspace policy covers normal, build and development
dependencies with all features on x86_64-unknown-linux-gnu. It checks RustSec,
yanked crates, duplicate versions, wildcard dependencies, allowed licenses and
crates.io sources. The private local path exception is documented in
[deny.toml](../deny.toml). Record the reason, scope and review date for any exception.
The separate package checks still validate exact Linux notices and shipped assets.

## Released SBOM vulnerability scans

The full Debian candidate and each of the seven transferred native packages are
scanned with Grype 0.124.0 after their SPDX checks. The scanner archive is pinned
by SHA-256 in `scripts/install_grype.sh`. A separate read-only workflow scans all
seven SBOMs from the latest published release daily. Both paths retain the raw
Grype JSON, target SBOM hashes, scanner version, database version and build time.
The scheduled artifact also records the release tag. Candidate/native reports are
retained for 30/90 days; scheduled published reports for 90 days.

`scripts/scan_sboms.py` first scans a known-vulnerable Cargo PURL fixture. It fails
if that finding disappears, if the scanner or advisory database is unavailable,
if the expected SBOM inventory is incomplete, or if any scan errors. Network and
database failures therefore block qualification and leave a failure record.
Detected vulnerabilities remain findings, not claims that Kakoi is affected.
Inspect the retained report, trace the package's shipped code and call path,
and document the impact review in `security/vex.json` with the advisory ID,
exact PURL, SBOM SHA-256, reviewed date, justification and HTTPS evidence.
The digest scopes a review to a specific release artifact. Supported states
are `affected`, `not affected`, and `under investigation`. A review without
evidence is rejected; unreviewed findings have no impact status. The SBOM and
a scan with no findings do not prove that the product has no vulnerabilities.
Older published SBOMs may lack PURLs; inspect the reported package ecosystem
and advisory namespace before making an impact claim.

## Events and token permissions

| Workflow and job | Events | Grants and purpose |
| --- | --- | --- |
| Native compiler / linux | Push and PR | Contents read for checkout and installed tests |
| Security / policy | Called by Compiler candidate, push to main, manual and daily at 21:17 UTC on main | Contents read for source and dependency checks. Scheduled refresh starts when the workflow reaches main. |
| Published SBOM vulnerability scan | Daily at 22:43 UTC on main, or manual | Contents read to fetch released SBOMs and retain scanner results. |
| Compiler candidate / verify | PR to main or a release branch, release push, manual | Contents read for verification. The security job must succeed and report the exact SHA under test. |
| Compiler candidate / publish | Manual dispatch on main with a tag, after verification and compiler-release approval | Contents write, identity, attestations and artifact metadata write for the exact tested distribution. Empty tags run verification only. |
| Remove merged release work branch / cleanup | Closed and merged same-repository PR into release/v* | Contents write for the exact source ref and pull requests read to check for other open work. No permissions by default. |

The security workflow reports its checkout SHA after both the workflow checks
and dependency checks succeed. The required verify job rejects missing, failed,
skipped or mismatched results. Read-only jobs cannot inherit secrets or reference
repository secrets in expressions. The policy checker also rejects ignored failures
in the required jobs.

Checkouts disable persisted credentials. Only the protected publication job requests identity or attestation
grants, after a successful full candidate run. It attests and verifies all seven transferred archives, their SBOMs and the release checksum inventory before publication. Other jobs cannot sign release artifacts.
The protected publication environment and tag checks are described in the
[release guide](release.md). Inspect failures in the Security job under the
candidate run, or the scheduled Security workflow, before retrying.

## Source branch cleanup

Keep repository-wide auto-delete disabled. The [cleanup workflow](../.github/workflows/cleanup.yml)
only processes future merged PRs into a matching release branch. Only the original run is eligible.
Rerunning an old cleanup cannot delete a newly recreated branch. The script
verifies that HEAD matches the merge commit recorded in the event. It never uses the source branch as a checkout input.
Fork branches, main, the default branch, `release/v*` branches, protected branches and
branches involved in other open PRs are retained. Missing or advanced branches
are skipped. The current default branch is checked again at cleanup time.
Only two successful, empty PR lists (as head and as base) allow deletion.
Missing or malformed responses stop cleanup. GitHub metadata and the Git ref
update are separate operations. The deletion uses an explicit Git lease for the original PR head.
If the branch moves during the checks, the push is rejected and the job reports
the failure. Inspect the new tip before deciding what to do. Old merged branches
are outside this event-driven cleanup.
