"""Validate the repository's Actions and Dependabot policy with Python 3.11+ and PyYAML."""
from pathlib import Path
import json
import re
import tomllib
from urllib.parse import urlsplit

import yaml

from native_release import SLOTS

ROOT = Path(__file__).resolve().parents[1]
READ = {"contents": "read"}
ATTEST = {"contents": "write", "id-token": "write", "attestations": "write",
          "artifact-metadata": "write"}
ATTEST_ACTION = "actions/attest@1e69f48acb82d1966a394da916b4c1698aa569d6"
PUBLISH = ("github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/main' "
           "&& inputs.publish_tag != ''")
PAGES_TRIGGER = ("(github.event_name == 'push' || github.event_name == 'workflow_dispatch') "
                 "&& github.ref == 'refs/heads/main'")
PAGES_BUILD = "needs.publication.outputs.mode != 'none'"
PAGES_DEPLOY = "needs.publication.outputs.mode != 'none' && needs.build.result == 'success'"
PAGES_PERMISSIONS = {"pages": "write", "id-token": "write"}
CLEANUP = ("github.run_attempt == '1' && github.event.pull_request.merge_commit_sha != '' && "
           "github.event.pull_request.merged == true && "
           "github.event.pull_request.head.repo.full_name == github.repository && "
           "github.event.pull_request.head.ref != github.event.repository.default_branch && "
           "github.event.pull_request.head.ref != 'main' && "
           "!startsWith(github.event.pull_request.head.ref, 'release/v')")
CLOSE_RELEASE = ("github.event.pull_request.merged == true && "
                 "github.event.pull_request.merge_commit_sha != ''")


def require(condition, message):
    if not condition:
        raise ValueError(message)


class UniqueKeys(yaml.BaseLoader):
    # BaseLoader keeps 'on' and Boolean-like values as strings.
    def construct_mapping(self, node, deep=False):
        names = [key.value.casefold() for key, _ in node.value]
        require(len(set(names)) == len(names) and "<<" not in names, "duplicate or merged keys")
        return super().construct_mapping(node, deep)


def read(path):
    require(not path.is_symlink(), f"unexpected symlink {path}")
    return yaml.load(path.read_text(encoding="utf-8"), Loader=UniqueKeys)


def check_action(step):
    for key in step:
        if key.lower() in {"uses", "with", "permissions", "steps", "secrets"}:
            require(key == key.lower(), f"noncanonical key {key}")
    if "uses" not in step:
        return
    uses = step["uses"]
    if uses.startswith("./"):
        require(".." not in Path(uses).parts and "@" not in uses, f"invalid local path {uses}")
        return
    require(re.fullmatch(r"[\w.-]+/[\w./-]+@[0-9a-fA-F]{40}", uses),
            f"expected full commit SHA for {uses}")
    if uses.lower().startswith("actions/checkout@"):
        require(step.get("with", {}).get("persist-credentials") == "false",
                "checkout must disable persisted credentials")


def require_enforced(job, label):
    require("continue-on-error" not in job and
            all("continue-on-error" not in s for s in job.get("steps", [])),
            f"{label} must propagate failures")


def checkout(step):
    require(step.get("uses", "").startswith("actions/checkout@")
            and step.get("with", {}).get("persist-credentials") == "false",
            "expected checkout without persisted credentials")


def cleanup(job, triggers, defaults):
    require(job.get("permissions") == {"contents": "write", "pull-requests": "read"}
            and job.get("if") == CLEANUP and defaults == {}
            and triggers == {"pull_request": {"types": ["closed"], "branches": ["release/v*"]}},
            "cleanup must be limited to a merged release PR")
    first, remove = job["steps"]
    checkout(first)
    require(first["with"] == {"ref": "${{ github.event.pull_request.merge_commit_sha }}",
                              "persist-credentials": "false"}
            and "if" not in first and remove.get("run") == "python3 -I scripts/cleanup_branch.py"
            and remove.get("env") == {"GH_TOKEN": "${{ github.token }}"},
            "cleanup must use only the merged revision")


def close_release_issues(job, triggers, defaults):
    require(defaults == {} and
            triggers == {"pull_request_target": {"types": ["closed"],
                                                 "branches": ["release/v*"]}} and
            job.get("if") == CLOSE_RELEASE and
            job.get("permissions") == {"contents": "read", "issues": "write",
                                       "pull-requests": "read"} and
            len(job.get("steps", [])) == 2,
            "issue closure must be limited to merged release PRs")
    first, close = job["steps"]
    checkout(first)
    require(first["with"] == {"ref": "${{ github.event.repository.default_branch }}",
                              "persist-credentials": "false"} and
            close.get("run") == "python3 -I scripts/close_release_issues.py" and
            close.get("env") == {"GH_TOKEN": "${{ github.token }}"} and
            "if" not in first and "if" not in close,
            "issue closure must run only trusted default-branch code")


def candidate(doc):
    jobs = doc["jobs"]
    verify = jobs["evidence"]
    gate = jobs["verify"]
    require(jobs.get("native") == {"needs": "scope", "if": "needs.scope.outputs.mode != 'docs'",
                                   "uses": "./.github/workflows/portability.yml",
                                   "with": {"transfer": "${{ needs.scope.outputs.transfer == 'true' }}"}}
            and jobs.get("site") == {"uses": "./.github/workflows/docs-site.yml"}
            and gate.get("needs") == ["scope", "evidence", "native", "site"]
            and gate.get("if") == "${{ !cancelled() }}"
            and len(gate["steps"]) == 1 and "if" not in gate["steps"][0]
            and gate["outputs"] == {"verified_sums": "${{ needs.evidence.outputs.verified_sums }}",
                                    "receipts": "${{ needs.native.outputs.receipts }}",
                                    "installer_receipt": "${{ needs.native.outputs.installer_receipt }}"},
            "required verification must include native qualification")
    require(gate["steps"][0].get("env") == {
        "SCOPE": "${{ needs.scope.result }}", "MODE": "${{ needs.scope.outputs.mode }}",
        "EVIDENCE": "${{ needs.evidence.result }}", "VERIFIED_MODE": "${{ needs.evidence.outputs.mode }}",
        "NATIVE": "${{ needs.native.result }}", "NATIVE_SHA": "${{ needs.native.outputs.checked_sha }}",
        "INSTALLER_RECEIPT": "${{ needs.native.outputs.installer_receipt }}",
        "SITE": "${{ needs.site.result }}",
    }, "incorrect candidate gate inputs")
    require('test "$SITE" = success' in gate["steps"][0].get("run", "").splitlines(),
            "candidate gate must require a successful documentation build")
    guard = verify["steps"][0]
    tools = next((s for s in verify["steps"] if s.get("name") == "Install checkout tools"), None)
    require(tools is not None and
            "apt-get install -y --no-install-recommends ca-certificates curl git python3" in
            tools.get("run", "").splitlines(),
            "candidate scanner needs curl in the Debian container")
    require(jobs["security"] == {"uses": "./.github/workflows/security.yml"}
            and verify.get("needs") == "security" and verify.get("if") == "${{ !cancelled() }}"
            and guard.get("if") == "${{ !cancelled() }}"
            and guard.get("env") == {"POLICY_RESULT": "${{ needs.security.result }}",
                                     "CHECKED_SHA": "${{ needs.security.outputs.checked_sha }}"}
            and guard.get("run", "").splitlines() == [
                'test "$POLICY_RESULT" = success',
                'test -n "$CHECKED_SHA" && test "$CHECKED_SHA" = "$GITHUB_SHA"']
            and "publish" in jobs, "required verification must enforce the checked revision")
    events = doc["on"]
    require(events.get("pull_request") == {"branches": ["main", "release/v*"]}
            and events.get("push") == {"branches": ["release/v*"]}
            and "workflow_dispatch" in events, "missing candidate coverage")
    stage, retain = (next((s for s in verify["steps"] if s.get("name") == name), None)
                     for name in ("Stage candidate evidence", "Retain evidence even on failure"))
    sca = next((s for s in verify["steps"] if s.get("name") ==
                "Scan the sealed Debian SBOM for known vulnerabilities"), None)
    require(sca is not None and sca.get("if") ==
            "steps.scope.outputs.mode == 'full' && steps.candidate.outcome == 'success'" and
            "scripts/install_grype.sh" in sca.get("run", "") and
            "scripts/scan_sboms.py" in sca.get("run", "") and
            "--count 1" in sca.get("run", ""),
            "full candidate must scan its sealed SBOM")
    require(stage is not None and retain is not None and
            stage.get("if") == retain.get("if") == "always() && steps.scope.outputs.mode == 'full'" and
            retain.get("with", {}).get("path") == "${{ runner.temp }}/evidence/" and
            "candidate/*.json" in stage.get("run", "") and
            "candidate/SHA256SUMS" in stage["run"],
            "candidate evidence must be staged as one directory")
    publish = jobs["publish"]
    steps = publish["steps"]
    checkout(steps[0])
    require(len(steps) == 10 + len(SLOTS) and all("if" not in step for step in steps)
            and steps[1]["uses"].startswith("actions/download-artifact@")
            and steps[1]["with"] == {"name": "distribution-${{ github.sha }}-${{ github.run_attempt }}",
                                     "path": "${{ runner.temp }}/candidate"}
            and steps[2]["uses"].startswith("actions/download-artifact@")
            and steps[2]["with"] == {"pattern": "native-${{ github.sha }}-${{ github.run_attempt }}-*",
                                     "path": "${{ runner.temp }}/native"}
            and steps[3]["with"] == {"name": "installer-${{ github.sha }}-${{ github.run_attempt }}",
                                     "path": "${{ runner.temp }}/installer"},
            "expected both verified transfers")
    preflight = steps[5]
    for step in (preflight, steps[-1]):
        require(step.get("env") == {"TAG": "${{ inputs.publish_tag }}",
                                    "KAKOI_NATIVE_RECEIPTS": "${{ needs.verify.outputs.receipts }}",
                                    "KAKOI_INSTALLER_RECEIPT": "${{ needs.verify.outputs.installer_receipt }}",
                                    "KAKOI_VERIFIED_SUMS": "${{ needs.verify.outputs.verified_sums }}",
                                    "GH_TOKEN": "${{ github.token }}"},
                "publication must receive independent digests")
    require(preflight.get("id") == "preflight" and preflight["run"].splitlines() == [
                "python3 -B scripts/release_policy.py",
                "curl -fsSL --proto '=https' --tlsv1.2 --retry 3 https://saku0512.github.io/Kakoi/install.sh -o \"$RUNNER_TEMP/public-install.sh\"",
                "sed '2s@/Kakoi/v0.4.0/install.sh@/Kakoi/install.sh@' site/v0.4.0/install.sh | cmp - \"$RUNNER_TEMP/public-install.sh\"",
                "printf '%s  %s\\n' '35be2423c7714dd9bee4f4419e38c5409e2df921f0a7e2704185ed81ac108ff4' \"$RUNNER_TEMP/public-install.sh\" | sha256sum --check --status",
                'python3 -B scripts/release.py preflight "$RUNNER_TEMP/candidate" "$TAG"']
            and steps[-1].get("run") == 'python3 -B scripts/release.py publish "$RUNNER_TEMP/candidate" "$TAG"',
            "publication must validate before attestation and verify before release")
    sums = "${{ runner.temp }}/manifests/SHA256SUMS"
    expected = [{"subject-checksums": sums}, {"subject-path": sums}]
    for key in SLOTS.values():
        expected.append({"subject-path": "${{ steps.preflight.outputs." + key + " }}",
                         "sbom-path": "${{ steps.preflight.outputs." + key + "_sbom }}"})
    expected.append({"subject-path": "${{ steps.preflight.outputs.msi }}"})
    require(all(step.get("uses") == ATTEST_ACTION for step in steps[6:-1])
            and [step.get("with") for step in steps[6:-1]] == expected,
            "publication provenance path changed")


def security(doc):
    events = doc["on"]
    require("workflow_call" in events and events.get("schedule")
            and events.get("push") == {"branches": ["main"]}
            and "workflow_dispatch" in events and "policy" in doc["jobs"],
            "missing scheduled or callable security job")
    job = doc["jobs"]["policy"]
    require("if" not in job and job.get("outputs", {}).get("checked_sha") ==
            "${{ steps.complete.outputs.checked_sha }}" and
            events["workflow_call"]["outputs"]["checked_sha"]["value"] ==
            "${{ jobs.policy.outputs.checked_sha }}", "missing checked revision")
    first, workflows, deps, done = job["steps"]
    checkout(first)
    require(all("if" not in step for step in (first, workflows, deps))
            and workflows.get("id") == "workflows" and deps.get("id") == "dependencies"
            and "/usr/bin/python3 -B scripts/check_workflows.py" in workflows["run"].splitlines()
            and "/usr/bin/python3 -B tests/security.py -v" in workflows["run"].splitlines()
            and "/usr/bin/python3 -B tests/sbom_sca.py -v" in workflows["run"].splitlines()
            and "/usr/bin/python3 -B tests/close_release_issues.py -v" in workflows["run"].splitlines()
            and deps.get("run") == "sh scripts/check_dependencies.sh"
            and done.get("id") == "complete" and done.get("if") ==
            "success() && steps.workflows.outcome == 'success' && steps.dependencies.outcome == 'success'",
            "security checks must complete before recording a revision")


def documentation_site(doc):
    require(doc["on"] == {"workflow_call": {}} and set(doc["jobs"]) == {"build"},
            "documentation build must be called by the candidate gate")
    job = doc["jobs"]["build"]
    require("if" not in job and job.get("timeout-minutes") == "30" and len(job["steps"]) == 4,
            "documentation build must run and retain its preview")
    first, install, build, preview = job["steps"]
    checkout(first)
    require("if" not in install and "if" not in build
            and install.get("run", "").splitlines() == [
                "npm ci --ignore-scripts",
                "rustup target add wasm32-unknown-unknown",
                "cargo install wasm-bindgen-cli --version 0.2.131 --locked"]
            and build.get("run", "").splitlines() == [
                "npm run build:site",
                "cargo build --locked -p kakoi-cli",
                'PATH="$PWD/target/debug:$PATH" python3 -B tests/docs_site.py -v',
                "python3 -B tests/public_install.py -v"]
            and preview.get("if") == "github.event_name == 'pull_request'"
            and preview.get("uses", "").startswith("actions/upload-artifact@")
            and preview.get("with", {}).get("path") == "site/"
            and preview["with"].get("if-no-files-found") == "error",
            "documentation build or preview was removed")


def pages_preview(doc):
    require(doc["on"] == {"push": {"branches": ["main"]}, "workflow_dispatch": {}}
            and doc.get("concurrency") == {"group": "kakoi-pages", "cancel-in-progress": "false"}
            and set(doc["jobs"]) == {"publication", "build", "deploy"},
            "Pages must publish only from main")
    publication, build, deploy = (doc["jobs"][name] for name in ("publication", "build", "deploy"))
    require(publication.get("if") == PAGES_TRIGGER
            and publication.get("outputs") == {"mode": "${{ steps.mode.outputs.mode }}"}
            and "permissions" not in publication and len(publication.get("steps", [])) == 2,
            "Pages publication state must gate preview deployment")
    source, mode = publication["steps"]
    checkout(source)
    require(source.get("with") == {
                "ref": "${{ github.sha }}",
                "persist-credentials": "false"},
            "Pages gate must check the main revision")
    require(mode.get("id") == "mode"
            and mode.get("env") == {"GH_TOKEN": "${{ github.token }}"}
            and mode.get("run") == "python3 -B scripts/site_publication.py",
            "Pages publication gate must verify the published main revision")
    require(build.get("needs") == "publication" and build.get("if") == PAGES_BUILD
            and "permissions" not in build
            and build.get("timeout-minutes") == "30" and len(build["steps"]) == 4,
            "Pages build must run before deployment without write access")
    first, install, render, upload = build["steps"]
    checkout(first)
    require(first.get("with") == {
                "ref": "${{ github.sha }}",
                "persist-credentials": "false"}
            and "if" not in install and "if" not in render and "if" not in upload
            and install.get("run", "").splitlines() == [
                "npm ci --ignore-scripts",
                "rustup target add wasm32-unknown-unknown",
                "cargo install wasm-bindgen-cli --version 0.2.131 --locked"]
            and render.get("env") == {
                "PUBLICATION_MODE": "${{ needs.publication.outputs.mode }}"}
            and render.get("run", "").splitlines() == [
                "npm run build:site",
                "cargo build --locked -p kakoi-cli",
                'PATH="$PWD/target/debug:$PATH" python3 -B tests/docs_site.py -v',
                "python3 -B tests/public_install.py -v",
                ('python3 -B scripts/prepare_site.py --source site '
                 '--output "$RUNNER_TEMP/kakoi-site" --mode "$PUBLICATION_MODE"')]
            and upload.get("uses") == "actions/upload-pages-artifact@184611a949513b20f61dfa428290541c8711cfdf"
            and upload.get("with") == {"path": "${{ runner.temp }}/kakoi-site/"},
            "Pages artifact must contain the checked site")
    require(deploy.get("needs") == ["publication", "build"] and deploy.get("if") == PAGES_DEPLOY
            and deploy.get("environment") == {
                "name": "github-pages", "url": "${{ steps.deployment.outputs.page_url }}"}
            and deploy.get("permissions") == PAGES_PERMISSIONS
            and deploy.get("steps") == [{
                "id": "deployment",
                "uses": "actions/deploy-pages@368f82528645a54fb793d4d04e342629a3f51346"}],
            "Pages write access must be isolated to the checked release deployment")


def secret_reference(value):
    """Inspect expression-bearing inputs, including step env and action inputs."""
    if isinstance(value, dict):
        return any(secret_reference(v) for v in value.values())
    if isinstance(value, list):
        return any(secret_reference(v) for v in value)
    return any(re.search(r"\bsecrets\b", expr, re.IGNORECASE)
               for expr in re.findall(r"\$\{\{(.*?)\}\}", value, re.DOTALL))


def native_outputs(doc, slots):
    jobs = doc["jobs"]
    env = {"DESKTOP": "${{ needs.apple_windows.result }}", "LINUX": "${{ needs.linux_hosts.result }}"}
    for job in ("apple_windows", "linux_hosts"):
        keys = [SLOTS[target] for target in slots if slots[target] == job]
        expected = {key: "${{ steps.archive.outputs." + key + " }}" for key in keys}
        if job == "apple_windows":
            expected["installer_receipt"] = "${{ steps.installer.outputs.receipt }}"
        require(jobs[job].get("outputs") == expected, "incorrect archive output")
        for key in keys:
            env[key.upper()] = "${{ needs." + job + ".outputs." + key + " }}"
    complete = jobs["complete"]
    env["INSTALLER"] = "${{ needs.apple_windows.outputs.installer_receipt }}"
    gate = complete["steps"][0]
    require(gate.get("id") == "all" and "if" not in gate and gate.get("env") == env,
            "incorrect native gate inputs")
    for key in ("checked_sha", "receipts", "installer_receipt"):
        require(complete["outputs"].get(key) == "${{ steps.all.outputs." + key + " }}"
                and doc["on"]["workflow_call"]["outputs"].get(key, {}).get("value") ==
                "${{ jobs.complete.outputs." + key + " }}", "incorrect native gate output")
    validate = complete["steps"][-1]
    sca = next((s for s in complete["steps"] if s.get("name") ==
                "Scan all seven tested native SBOMs"), None)
    retained = next((s for s in complete["steps"] if s.get("name") ==
                     "Retain native SBOM scan reports"), None)
    require(sca is not None and sca.get("if") == "inputs.transfer" and
            "scripts/install_grype.sh" in sca.get("run", "") and
            "scripts/scan_sboms.py" in sca.get("run", "") and
            "--count 7" in sca.get("run", "") and
            retained is not None and retained.get("if") == "always() && inputs.transfer" and
            retained.get("uses", "").startswith("actions/upload-artifact@"),
            "every transferred target SBOM must be scanned and retained")
    require(validate.get("if") == "inputs.transfer"
            and validate.get("env") == {"KAKOI_NATIVE_RECEIPTS": "${{ steps.all.outputs.receipts }}",
                                        "KAKOI_INSTALLER_RECEIPT": "${{ steps.all.outputs.installer_receipt }}"}
            and validate.get("run") == "python3 -B scripts/native_release.py",
            "missing native transfer validation")


def workflow(name, doc):
    require(not secret_reference(doc.get("env", {})), "no workflow-wide secret injection")
    defaults = doc.get("permissions")
    require(defaults in ({}, READ), f"{name} needs explicit read-only defaults")
    for job_id, job in doc["jobs"].items():
        check_action(job)
        permissions = job.get("permissions", defaults)
        label = (name, job_id)
        if name in {"candidate.yml", "cleanup.yml", "close-release-issues.yml",
                    "security.yml", "compiler.yml", "portability.yml", "docs-site.yml",
                    "pages-preview.yml", "sbom-sca.yml"}:
            require_enforced(job, label)
        if label == ("candidate.yml", "publish"):
            require(permissions == ATTEST and job.get("if") == PUBLISH
                    and job.get("needs") == "verify" and job.get("environment") == "compiler-release",
                    "publication requires approved main dispatch, successful verification and a tag")
        elif label == ("pages-preview.yml", "deploy"):
            require(permissions == PAGES_PERMISSIONS and job.get("if") == PAGES_DEPLOY
                    and job.get("needs") == ["publication", "build"] and "secrets" not in job
                    and not secret_reference(job), "Pages deployment must follow a checked release build")
        elif label == ("cleanup.yml", "cleanup"):
            cleanup(job, doc["on"], defaults)
        elif label == ("close-release-issues.yml", "close"):
            close_release_issues(job, doc["on"], defaults)
        else:
            require(permissions in ({}, READ), f"unexpected grant in {name}/{job_id}")
            require("secrets" not in job and not secret_reference(job), f"unexpected secrets in {name}/{job_id}")
            require(not any(step.get("uses", "").startswith("actions/attest@") for step in job.get("steps", [])),
                    f"unexpected attestation in {name}/{job_id}")
        for step in job.get("steps", []):
            check_action(step)
    if name == "portability.yml":
        jobs = doc["jobs"]
        require(jobs["complete"].get("needs") == ["apple_windows", "linux_hosts"]
                and jobs["complete"].get("if") == "${{ !cancelled() }}", "missing native result")
        slots = {}
        for key in ("apple_windows", "linux_hosts"):
            entries = jobs[key]["strategy"]["matrix"]["include"]
            for row in entries:
                target = row["target"]
                require(target not in slots and target in SLOTS, "unexpected native slot")
                slots[target] = key
            transfer = next((s for s in jobs[key]["steps"]
                             if s.get("with", {}).get("name") ==
                             "native-${{ github.sha }}-${{ github.run_attempt }}-${{ matrix.target }}"), {})
            require(transfer.get("uses", "").startswith("actions/upload-artifact@")
                    and transfer.get("if") == "inputs.transfer && steps.archive.outcome == 'success'"
                    and transfer["with"]["if-no-files-found"] == "error"
                    and transfer["with"]["path"] == "${{ runner.temp }}/delivery/packages/"
                    and transfer["with"]["name"] == "native-${{ github.sha }}-${{ github.run_attempt }}-${{ matrix.target }}",
                    "missing native transfer")
            steps = {s["id"]: s for s in jobs[key]["steps"] if "id" in s}
            archive = steps["archive"]
            build = steps.get("build", archive)
            smoke = steps.get("smoke", archive)
            condition = ("success() && steps.build.outcome == 'success' && steps.smoke.outcome == 'success'"
                         if key == "apple_windows" else None)
            workspace_checks = (
                build["run"].splitlines() == [
                    'if [ "${RUNNER_OS:-}" != macOS ] || [ "${RUNNER_ARCH:-}" != X64 ]; then',
                    "  cargo fmt --all -- --check",
                    "  cargo test --locked --workspace",
                    "fi",
                    "cargo build --locked --workspace --release",
                ] if key == "apple_windows" else
                "cargo test --locked --workspace" in build["run"].splitlines()
            )
            require("if" not in jobs[key] and "if" not in build and "if" not in smoke
                    and archive.get("if") == condition
                    and workspace_checks
                    and "tests/platform_smoke.py target/release" in smoke["run"]
                    and "tests/native_distribution.py target/release" in archive["run"]
                    and archive["env"]["KAKOI_EXPECT_TARGET"] == "${{ matrix.target }}",
                    "native source and archive checks are required")
            if key == "apple_windows":
                installer = steps.get("installer")
                require(installer is not None and "tests/msi_install.py" in installer.get("run", "")
                        and installer.get("if") == "runner.os == 'Windows' && steps.archive.outcome == 'success'"
                        and any(s.get("with", {}).get("name") ==
                                "installer-${{ github.sha }}-${{ github.run_attempt }}"
                                for s in jobs[key]["steps"]), "Windows MSI must be qualified and transferred")
                actual = next((s for s in jobs[key]["steps"] if s.get("name") ==
                               "Exercise the public one-liner against the qualified native archive"), None)
                require(actual is not None and actual.get("if") ==
                        "runner.os == 'macOS' && steps.archive.outcome == 'success'"
                        and actual.get("run") ==
                        'python3 -B tests/public_native_install.py "$RUNNER_TEMP/delivery/packages"',
                        "macOS public installer must exercise the tested native package")
                public = next((s for s in jobs[key]["steps"]
                               if s.get("name") == "Test POSIX public installer on macOS"), None)
                require(public is not None and public.get("if") == "runner.os == 'macOS'"
                        and public.get("run") == "python3 -B tests/public_install.py -v",
                        "macOS public installer test is required")
            else:
                require("python3 -B tests/public_install.py -v" in archive["run"].splitlines(),
                        "Linux native container must test the public installer")
                require("python3 -B tests/public_native_install.py \"$KAKOI_STAGE\"" in
                        archive["run"].splitlines(),
                        "Linux native container must exercise the tested native package via the public installer")
        require(set(slots) == set(SLOTS), "incomplete native matrix")
        native_outputs(doc, slots)
    if name == "candidate.yml":
        candidate(doc)
    if name == "docs-site.yml":
        documentation_site(doc)
    if name == "pages-preview.yml":
        pages_preview(doc)
    if name == "cleanup.yml":
        require(set(doc["jobs"]) == {"cleanup"}, "unexpected cleanup jobs")
    if name == "close-release-issues.yml":
        require(set(doc["jobs"]) == {"close"}, "unexpected issue closure jobs")
    if name == "security.yml":
        security(doc)
    if name == "compiler.yml":
        require("linux" in doc["jobs"] and "if" not in doc["jobs"]["linux"]
                and set(doc["on"]) == {"push", "pull_request"}, "missing required linux job")
    if name == "sbom-sca.yml":
        require(doc["on"] == {"workflow_dispatch": "", "schedule": [{"cron": "43 22 * * *"}]}
                and set(doc["jobs"]) == {"published"},
                "published SBOMs need a scheduled scan")
        steps = doc["jobs"]["published"]["steps"]
        checkout(steps[0])
        require(len(steps) == 4 and
                "gh release download" in steps[1].get("run", "") and
                "scripts/scan_sboms.py" in steps[2].get("run", "") and
                "--count 7" in steps[2]["run"] and
                steps[3].get("if") == "always()" and
                steps[3].get("uses", "").startswith("actions/upload-artifact@"),
                "published SBOM scan and retained reports are required")


def dependencies(config):
    graph = config["graph"]
    require(graph.get("all-features") is True and not graph.get("exclude")
            and graph.get("targets") == ["x86_64-unknown-linux-gnu"], "incomplete dependency graph")
    require(config["advisories"].get("yanked") == "deny"
            and config["advisories"].get("unmaintained") == "all"
            and not config["advisories"].get("ignore"), "unexpected advisory exception")
    require(set(config["licenses"]["allow"]) == {"MIT", "Apache-2.0", "Unicode-3.0"}
            and not config["licenses"].get("exceptions"), "unexpected license policy")
    require(all(config["bans"].get(k) == "deny" for k in ("multiple-versions", "wildcards")),
            "unexpected dependency bans")
    sources = config["sources"]
    require(sources.get("unknown-git") == sources.get("unknown-registry") == "deny"
            and sources.get("allow-registry") == ["https://github.com/rust-lang/crates.io-index"]
            and not sources.get("allow-git") and not sources.get("allow-org"),
            "expected only crates.io registry sources")


def dependabot(root):
    config = read(root / ".github/dependabot.yml")
    updates = config["updates"]
    require(config["version"] == "2" and len(updates) == 3
            and {u["package-ecosystem"] for u in updates} ==
            {"cargo", "github-actions", "npm"},
            "all dependency ecosystems must be covered")
    for update in updates:
        require(update["directory"] == "/" and update["target-branch"] == "release/v0.5.0"
                and update["schedule"]["interval"] == "weekly"
                and update.get("open-pull-requests-limit") != "0", "invalid update scope")
    workspace = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]
    members = workspace["members"]
    require(not workspace.get("exclude"), "review workspace exclusions against Dependabot coverage")
    manifests = {d / "Cargo.toml" for pattern in members for d in root.glob(pattern) if d.is_dir()}
    require((root / "Cargo.lock").is_file() and manifests
            and manifests == set((root / "crates").rglob("Cargo.toml")), "workspace coverage changed")
    lock = json.loads((root / "package-lock.json").read_text(encoding="utf-8"))
    resolved = [entry["resolved"] for entry in lock.get("packages", {}).values()
                if "resolved" in entry]
    require(lock.get("lockfileVersion") == 3 and resolved
            and all(urlsplit(url).scheme == "https"
                    and urlsplit(url).netloc == "registry.npmjs.org" for url in resolved),
            "npm lockfile must use only the official registry")


def audit(root=ROOT):
    dependabot(root)
    dependencies(tomllib.loads((root / "deny.toml").read_text(encoding="utf-8")))
    directory = root / ".github/workflows"
    files = {p.name: p for p in directory.iterdir() if p.suffix.lower() in (".yaml", ".yml")}
    require({"compiler.yml", "candidate.yml", "security.yml", "cleanup.yml", "portability.yml",
             "docs-site.yml", "pages-preview.yml", "close-release-issues.yml", "sbom-sca.yml"} <= files.keys(),
            "missing workflow")
    for name, path in files.items():
        workflow(name, read(path))
    for pattern in ("action.yml", "action.yaml"):
        for path in root.rglob(pattern):
            for step in read(path)["runs"].get("steps", []):
                check_action(step)


if __name__ == "__main__":
    audit()
    print("Workflow permissions, Action pins and dependency coverage passed")
