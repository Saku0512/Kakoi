"""Run offline using real workflow files and a disposable bare Git remote."""
from copy import deepcopy
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import check_workflows as policy
import cleanup_branch as cleanup
import package
import site_publication


class SecurityDocs(unittest.TestCase):
    def setUp(self):
        self.pages = [(ROOT / name).read_text("utf-8")
                      for name in ("SECURITY.md", "SECURITY.ja.md")]
        manifest = tomllib.loads((ROOT / "Cargo.toml").read_text("utf-8"))
        self.version = manifest["workspace"]["package"]["version"]

    def test_reporting_and_navigation(self):
        repo = "https://github.com/Saku0512/Kakoi"
        form = repo + "/security/advisories/new"
        for page, readme, policy_name, translation in [
            (self.pages[0], "README.md", "SECURITY.md", "SECURITY.ja.md"),
            (self.pages[1], "README.ja.md", "SECURITY.ja.md", "SECURITY.md"),
        ]:
            for source in (readme, "CONTRIBUTING.md", "CHANGELOG.md"):
                self.assertIn(f"]({policy_name})", (ROOT / source).read_text("utf-8"), source)
            intro = page.split("## ", 1)[0]
            self.assertIn(f"]({form})", intro)
            self.assertIn(f"]({translation})", intro)
            self.assertIn("Security and quality → Advisories → Report a vulnerability", page)
            targets = re.findall(r"\]\(([^)]+)\)", page)
            self.assertCountEqual([t for t in targets if t.startswith("https://")],
                                  [form, repo + "/releases"])
            for target in targets:
                if target.startswith("https://"):
                    continue
                path, _, anchor = target.partition("#")
                file = (ROOT / path).resolve()
                self.assertTrue(file.is_relative_to(ROOT) and file.is_file(), target)
                if anchor:
                    # Policy links use simple English heading slugs.
                    doc = file.read_text("utf-8")
                    headings = re.findall(r"^#+ (.+)$", doc, re.M)
                    self.assertIn(anchor, [h.lower().replace(" ", "-") for h in headings], target)

    def test_policy_coverage(self):
        headings = [
            ["Supported Versions", "Reporting a Vulnerability", "Coordinated Vulnerability Disclosure",
             "Compiler Security Model", "Trust Boundaries", "Supply Chain Security",
             "Release Verification", "Security Limitations"],
            ["サポート対象のバージョン", "脆弱性の報告方法", "脆弱性情報の調整と公開",
             "コンパイラのセキュリティモデル", "信頼境界", "サプライチェーンの管理",
             "リリースの検証", "セキュリティ上の制約"],
        ]
        layers = [
            ["Language", "Coq", "Rust compiler", "LLVM backend", "Runtime", "Distribution"],
            ["言語仕様", "Coq モデル", "Rust コンパイラ", "LLVM バックエンド", "ランタイム", "配布物"],
        ]
        sections = []
        for page, titles, expected in zip(self.pages, headings, layers):
            self.assertEqual(re.findall(r"^## (.+)$", page, re.M), titles)
            parts = re.split(r"^## .+$", page, flags=re.M)[1:]
            self.assertTrue(all(part.strip() for part in parts))
            sections.append(parts)
            self.assertIn("v" + self.version, parts[0])
            self.assertIn("Saku0512", parts[2])
            for value in ("candidate.json", "revision", "compiler", "target", "0.1.0", package.TARGET):
                self.assertIn(f"`{value}`", parts[6])
            rows = re.findall(r"^\| ([^|]+) \| .+ \|$", parts[3], re.M)
            self.assertEqual(rows[2:], expected)
            for target in ("docs/type-safety.md#proof-boundaries", "docs/KNOWN_LIMITS.md",
                           "docs/install-v0.1.0.md", "docs/release.md#shared-checker-evidence"):
                self.assertIn(f"]({target})", page)
        for title, en, ja in zip(headings[0], *sections):
            with self.subTest(section=title):
                for pattern in (r"\]\(([^)]+)\)", r"`([^`\n]+)`", r"\bv\d+\.\d+\.\d+"):
                    self.assertCountEqual(re.findall(pattern, en), re.findall(pattern, ja))

    def test_release_commands(self):
        blocks = [re.findall(r"^```sh\n(.+?)^```$", page, re.M | re.S) for page in self.pages]
        self.assertEqual(blocks[0], blocks[1])
        self.assertEqual(len(blocks[0]), 2)
        for marker in ("--signer-workflow", "--source-digest", "--predicate-type", "sbom.spdx.json",
                       "Provenance and SBOM OK"):
            self.assertIn(marker, blocks[0][1])
        with tempfile.TemporaryDirectory(prefix="Kakoi verification ") as tmp:
            name = package.basename("0.1.0") + ".tar.gz"
            self.assertRegex(name, r"^kakoi-[a-zA-Z0-9_.+-]+\Z")
            archive = Path(tmp) / name
            sidecar = archive.with_suffix(".sha256")
            # Run only the reviewed recipe, never arbitrary shell text from Markdown.
            command = rf"""(
    actual=$(sha256sum {archive.name}) || exit 1
    printf '%s\n' "$actual" | cmp - {sidecar.name} || exit 1
    echo "Checksum OK"
)"""
            self.assertEqual(blocks[0][0], command + "\n")

            def check(success):
                # In an AND list the shell can ignore set -e in a subshell.
                for script in (command, command + " && :"):
                    run = subprocess.run(["sh", "-c", script], cwd=tmp, capture_output=True,
                                         env={"HOME": tmp, "PATH": "/usr/bin:/bin"}, timeout=5)
                    self.assertEqual(run.returncode == 0, success, run.stderr)
                    self.assertEqual(b"Checksum OK" in run.stdout, success)

            check(False)
            archive.write_bytes(b"test archive")
            check(False)
            record = package.checksum(archive)
            for invalid in (record.replace(archive.name, "other.tar.gz"), record + "\n",
                            "0" * 64 + record[64:]):
                sidecar.write_text(invalid, encoding="ascii")
                check(False)
            sidecar.write_text(record, encoding="ascii")
            check(True)
            archive.write_bytes(b"changed")
            check(False)
            archive.unlink()
            check(False)


class DependencyTool(unittest.TestCase):
    def test_corrupt_download_stops_before_extraction(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            curl = root / "curl"
            curl.write_text("""#!/bin/sh
set -eu
while [ "$1" != "-o" ]; do shift; done
printf 'wrong archive' > "$2"
""")
            tar = root / "tar"
            tar.write_text('#!/bin/sh\ntouch "$TMPDIR/extracted"\nexit 1\n')
            curl.chmod(0o755)
            tar.chmod(0o755)
            env = dict(os.environ, TMPDIR=tmp, PATH=f"{tmp}:{os.environ['PATH']}", LC_ALL="C")
            run = subprocess.run(["sh", "scripts/check_dependencies.sh"], cwd=ROOT, env=env,
                                 capture_output=True, text=True)
            self.assertNotEqual(run.returncode, 0)
            self.assertIn("tool.tar.gz: FAILED", run.stdout)
            self.assertFalse((root / "extracted").exists())
            self.assertEqual(set(root.iterdir()), {curl, tar})


class Workflows(unittest.TestCase):
    def setUp(self):
        self.candidate = policy.read(ROOT / ".github/workflows/candidate.yml")
        self.cleanup = policy.read(ROOT / ".github/workflows/cleanup.yml")

    def test_repository(self):
        policy.audit()
        security = policy.read(ROOT / ".github/workflows/security.yml")
        self.assertIn("schedule", security["on"])
        self.assertIn("workflow_call", security["on"])
        self.assertIn("sh scripts/check_dependencies.sh",
                      [s.get("run") for s in security["jobs"]["policy"]["steps"]])

    def test_native_and_release_paths_have_sbom_validator(self):
        compiler = policy.read(ROOT / ".github/workflows/compiler.yml")
        for steps in (compiler["jobs"]["linux"]["steps"],
                      self.candidate["jobs"]["evidence"]["steps"],
                      self.candidate["jobs"]["publish"]["steps"]):
            installs = [s.get("run", "") for s in steps if s.get("name", "").startswith("Install")]
            self.assertTrue(any("python3-jsonschema" in command for command in installs))

    def test_candidate_evidence_staging_keeps_all_metadata_without_archive(self):
        steps = self.candidate["jobs"]["evidence"]["steps"]
        stage = next(s for s in steps if s.get("name") == "Stage candidate evidence")
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp, "candidate")
            source.mkdir()
            expected = {"SHA256SUMS", "sbom.spdx.json", "candidate.json", "compare.json",
                        "benchmarks.md", "installation.sha256", "compiler.log", "proofs.log",
                        "package.log", "versions.log", "RELEASE_NOTES.md", "KNOWN_LIMITS.md",
                        "kakoi-0.1.0-x86_64-unknown-linux-gnu.tar.sha256"}
            for name in expected | {"kakoi-0.1.0-x86_64-unknown-linux-gnu.tar.gz"}:
                (source / name).write_text(name)
            script = stage["run"].replace("${{ steps.candidate.outcome }}", "success")
            subprocess.run(["sh", "-ec", script], env=dict(os.environ, RUNNER_TEMP=tmp), check=True)
            self.assertEqual({p.name for p in Path(tmp, "evidence").iterdir()}, expected)
            (source / "sbom.spdx.json").unlink()
            Path(tmp, "evidence", "sbom.spdx.json").unlink()
            self.assertNotEqual(subprocess.run(["sh", "-ec", script],
                                env=dict(os.environ, RUNNER_TEMP=tmp), capture_output=True).returncode, 0)

    def test_external_actions_and_reusable_workflows(self):
        for value in ["./.github/actions/build", "./.github/workflows/security.yml",
                      "org/repo/path@" + "b" * 40, "org/repo/.github/workflows/w.yml@" + "1" * 40]:
            policy.check_action({"uses": value})
        for value in ["owner/action@v4", "owner/action@abcdef0", "org/r@main",
                      "org/r/.github/workflows/w.yml@v1", "org/r@" + "z" * 40, "./../repo"]:
            with self.subTest(value=value), self.assertRaises(ValueError):
                policy.check_action({"uses": value})

    def test_new_files_and_nested_composites(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            shutil.copytree(ROOT / ".github", root / ".github")
            for file in ("Cargo.toml", "Cargo.lock", "deny.toml", "package-lock.json"):
                shutil.copy(ROOT / file, root)
            for manifest in (ROOT / "crates").glob("*/Cargo.toml"):
                dst = root / manifest.relative_to(ROOT)
                dst.parent.mkdir(parents=True)
                shutil.copy(manifest, dst)
            policy.audit(root)
            for path, body in [
                (".github/workflows/new.yaml", "permissions: {}\njobs:\n  call:\n    uses: org/repo/.github/workflows/x.yml@main"),
                ("tools/example/action.yml", "runs:\n  using: composite\n  steps:\n    - uses: org/action@v1"),
                (".github/workflows/duplicate.yml", "permissions: write-all\npermissions: {}\njobs: {}"),
            ]:
                new = root / path
                new.parent.mkdir(exist_ok=True, parents=True)
                new.write_text(body)
                with self.subTest(path=path), self.assertRaises(ValueError):
                    policy.audit(root)
                new.unlink()
            config = root / ".github/dependabot.yml"
            for old, new in [("cargo", "github-actions"), ("directory: /", "directory: /crates"),
                             ("weekly", "monthly"), ("release/v0.4.0", "main")]:
                config.write_text((ROOT / ".github/dependabot.yml").read_text().replace(old, new))
                with self.subTest(old=old), self.assertRaises(ValueError):
                    policy.audit(root)
            lock = root / "package-lock.json"
            lock.write_text(
                (ROOT / "package-lock.json").read_text().replace(
                    "https://registry.npmjs.org/", "https://mirror.example/", 1,
                ),
            )
            with self.assertRaises(ValueError):
                policy.audit(root)

    def test_required_checks_must_be_enforced(self):
        for file, job, index in [
            ("compiler", "linux", None), ("candidate", "verify", None),
            ("security", "policy", None), ("security", "policy", 1),
            ("security", "policy", 2), ("candidate", "evidence", 0),
        ]:
            for key, value in [("continue-on-error", "true"), ("if", "false")]:
                doc = policy.read(ROOT / f".github/workflows/{file}.yml")
                target = doc["jobs"][job]
                if index is not None:
                    target = target["steps"][index]
                target[key] = value
                with self.subTest(job=job, index=index, key=key), self.assertRaises(ValueError):
                    policy.workflow(file + ".yml", doc)

    def test_policy_result_belongs_to_this_revision(self):
        gate = self.candidate["jobs"]["evidence"]["steps"][0]
        for result, revision, ok in [
            ("success", "a" * 40, True), ("skipped", "a" * 40, False),
            ("cancelled", "a" * 40, False), ("failure", "a" * 40, False),
            ("success", "", False), ("success", "b" * 40, False),
        ]:
            env = dict(GITHUB_SHA="a" * 40, CHECKED_SHA=revision, POLICY_RESULT=result)
            run = subprocess.run(["sh", "-ec", gate["run"]], env=env, capture_output=True)
            with self.subTest(result=result, revision=revision):
                self.assertEqual(run.returncode == 0, ok)

    def test_desktop_build_stops_on_failed_workspace_tests(self):
        jobs = policy.read(ROOT / ".github/workflows/portability.yml")["jobs"]
        build = next(s for s in jobs["apple_windows"]["steps"] if s.get("id") == "build")
        self.assertEqual(build["shell"], "bash")
        command = 'cargo() { echo "$1"; [ "$1" != test ]; }\n' + build["run"]
        result = subprocess.run(["bash", "-eo", "pipefail", "-c", command], capture_output=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(result.stdout, b"fmt\ntest\n")

    def test_intel_desktop_skips_redundant_workspace_tests_but_builds_release(self):
        jobs = policy.read(ROOT / ".github/workflows/portability.yml")["jobs"]
        build = next(s for s in jobs["apple_windows"]["steps"] if s.get("id") == "build")
        command = 'cargo() { echo "$1"; }\n' + build["run"]
        cases = [
            ("macOS", "X64", b"build\n"),
            ("macOS", "ARM64", b"fmt\ntest\nbuild\n"),
            ("Windows", "X64", b"fmt\ntest\nbuild\n"),
        ]
        for os_name, arch, expected in cases:
            result = subprocess.run(
                ["bash", "-eo", "pipefail", "-c", command],
                env={**os.environ, "RUNNER_OS": os_name, "RUNNER_ARCH": arch},
                capture_output=True,
            )
            with self.subTest(os=os_name, arch=arch):
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stdout, expected)

    def test_install_example_stops_before_running_a_stale_version(self):
        guide = (ROOT / "docs/native-platforms.md").read_text("utf-8").split("## 日本語")[1]
        snippet = guide.split("```sh\n")[1].split("```")[0]
        expected = ('prefix="$HOME/kakoi-test"\npython3 install.py install --prefix "$prefix" &&\n'
                    '  "$prefix/bin/kakoi" doctor &&\n'
                    '  "$prefix/bin/kakoi" run "$prefix/examples/battle.koi" --seed 2026 -O3\n')
        self.assertEqual(snippet, expected)
        with tempfile.TemporaryDirectory() as tmp:
            stale = Path(tmp) / "kakoi-test/bin/kakoi"
            stale.parent.mkdir(parents=True)
            stale.write_text("#!/bin/sh\necho stale\n")
            stale.chmod(0o755)
            result = subprocess.run(["sh", "-c", "python3() { return 1; }\n" + expected],
                                    env={"HOME": tmp}, capture_output=True)
            self.assertEqual(result.returncode, 1)
            self.assertEqual(result.stdout, b"")

    def test_native_receipts_cannot_be_redirected_or_skipped(self):
        for mutate in (
            lambda j: j["apple_windows"]["outputs"].update(intel="${{ steps.archive.outputs.apple }}"),
            lambda j: j["linux_hosts"]["outputs"].pop("musl_arm"),
            lambda j: j["complete"]["steps"][0]["env"].update(LINUX="${{ needs.apple_windows.result }}"),
            lambda j: j["complete"]["steps"][-1].update({"if": "false"}),
            lambda j: j["complete"]["steps"][-1]["env"].update(KAKOI_NATIVE_RECEIPTS=""),
            lambda j: j["complete"]["outputs"].update(receipts="${{ steps.all.outputs.checked_sha }}"),
            lambda j: next(s for s in j["apple_windows"]["steps"] if s.get("id") == "archive")
                      .update({"if": "false"}),
        ):
            doc = policy.read(ROOT / ".github/workflows/portability.yml")
            mutate(doc["jobs"])
            with self.assertRaises(ValueError):
                policy.workflow("portability.yml", doc)

    def test_seven_native_results_are_required_for_one_revision(self):
        jobs = policy.read(ROOT / ".github/workflows/portability.yml")["jobs"]
        step = jobs["complete"]["steps"][0]
        sha = "a" * 40
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / "output"
            valid = dict(GITHUB_SHA=sha, GITHUB_OUTPUT=str(output), DESKTOP="success", LINUX="success")
            for job in ("apple_windows", "linux_hosts"):
                keys = {k: v for k, v in jobs[job]["outputs"].items() if k != "installer_receipt"}
                self.assertEqual(len(keys), len(jobs[job]["strategy"]["matrix"]["include"]))
                for key in keys:
                    self.assertEqual(step["env"][key.upper()], "${{ needs." + job + ".outputs." + key + " }}")
                    valid[key.upper()] = sha + ":" + f"{len(valid):064x}"
            self.assertEqual(len(valid), 11)
            valid["INSTALLER"] = sha + ":" + "e" * 64
            for key, value in [(None, None)] + [
                (key, bad) for key in step["env"] for bad in ("", "b" * 40, "skipped", "failure")
            ]:
                output.write_text("")
                env = {**valid, key: value} if key else valid
                result = subprocess.run(["bash", "-e", "-c", step["run"]], env={**env, "PATH": os.environ["PATH"]})
                with self.subTest(key=key, value=value):
                    self.assertEqual(result.returncode == 0, key is None)
                    if key:
                        self.assertEqual(output.read_text(), "")
                    else:
                        receipts, installer, revision = output.read_text().splitlines()
                        self.assertEqual(revision, f"checked_sha={sha}")
                        self.assertEqual(installer, f"installer_receipt={valid['INSTALLER']}")
                        self.assertEqual(json.loads(receipts.removeprefix("receipts=")),
                                         {k.lower(): valid[k] for k in step["env"]
                                          if k not in ("DESKTOP", "LINUX", "INSTALLER")})

    def test_candidate_cannot_substitute_other_results_for_native_checks(self):
        env = self.candidate["jobs"]["verify"]["steps"][0]["env"]
        for key, replacement in (("NATIVE", env["EVIDENCE"]), ("NATIVE_SHA", "${{ github.sha }}"),
                                 ("SITE", env["EVIDENCE"]),
                                 ("EVIDENCE", env["SCOPE"]), ("SCOPE", env["EVIDENCE"]),
                                 ("MODE", env["VERIFIED_MODE"]), ("VERIFIED_MODE", env["MODE"])):
            with self.subTest(key=key), patch.dict(env, {key: replacement}), self.assertRaisesRegex(
                    ValueError, "incorrect candidate gate inputs"):
                policy.workflow("candidate.yml", self.candidate)

    def test_candidate_requires_matching_native_or_explicit_docs_scope(self):
        gate = self.candidate["jobs"]["verify"]["steps"][0]
        valid = dict(GITHUB_SHA="a" * 40, SCOPE="success", MODE="full", EVIDENCE="success",
                     VERIFIED_MODE="full", NATIVE="success", NATIVE_SHA="a" * 40,
                     INSTALLER_RECEIPT="a" * 40 + ":" + "b" * 64,
                     SITE="success",
                     GITHUB_EVENT_NAME="pull_request")
        docs = dict(MODE="docs", VERIFIED_MODE="docs", NATIVE="skipped", NATIVE_SHA="")
        for changes, ok in [
            ({}, True), (docs, True), (dict(MODE="native", VERIFIED_MODE="native"), True),
            (dict(GITHUB_EVENT_NAME="workflow_dispatch"), True),
            (dict(**docs, GITHUB_EVENT_NAME="workflow_dispatch"), False),
            (dict(NATIVE="skipped"), False), (dict(NATIVE="failure"), False),
            (dict(NATIVE_SHA=""), False), (dict(NATIVE_SHA="b" * 40), False),
            (dict(SITE="failure"), False), (dict(SITE="skipped"), False),
            (dict(SCOPE="skipped"), False), (dict(EVIDENCE="cancelled"), False),
            (dict(VERIFIED_MODE="docs"), False), (dict(MODE="", VERIFIED_MODE=""), False),
        ]:
            result = subprocess.run(["bash", "-ec", gate["run"]], env={**valid, **changes})
            with self.subTest(changes=changes):
                self.assertEqual(result.returncode == 0, ok)

    def test_release_needs_every_sbom_and_receipt(self):
        steps = self.candidate["jobs"]["publish"]["steps"]
        for step in steps[6:-1]:
            with patch.dict(step["with"], {"subject-path": "another-archive"}), self.assertRaises(ValueError):
                policy.workflow("candidate.yml", self.candidate)
        for step in (steps[5], steps[-1]):
            with patch.dict(step["env"], {"KAKOI_NATIVE_RECEIPTS": ""}), self.assertRaises(ValueError):
                policy.workflow("candidate.yml", self.candidate)
        doc = policy.read(ROOT / ".github/workflows/portability.yml")
        doc["jobs"]["linux_hosts"]["strategy"]["matrix"]["include"].pop()
        with self.assertRaisesRegex(ValueError, "incomplete native matrix"):
            policy.workflow("portability.yml", doc)

    def test_workflow_events_and_cleanup_checkout(self):
        for event, value in [("pull_request", {"branches": ["main", "release/v*"], "paths": ["docs/*"]}),
                             ("push", {"branches": ["main"]})]:
            doc = deepcopy(self.candidate)
            doc["on"][event] = value
            with self.subTest(event=event), self.assertRaises(ValueError):
                policy.workflow("candidate.yml", doc)
        for option, value in [("repository", "other/repo"), ("persist-credentials", "true")]:
            doc = deepcopy(self.cleanup)
            doc["jobs"]["cleanup"]["steps"][0]["with"][option] = value
            with self.subTest(option=option), self.assertRaises(ValueError):
                policy.workflow("cleanup.yml", doc)
        doc = deepcopy(self.cleanup)
        doc["jobs"]["cleanup"]["steps"].append({"run": "echo extra"})
        with self.assertRaises(ValueError):
            policy.workflow("cleanup.yml", doc)

    def test_dependency_rules_and_inventory(self):
        from tomllib import loads
        policy_data = loads((ROOT / "deny.toml").read_text())
        for section, key, value in [
            ("advisories", "ignore", ["test"]), ("bans", "wildcards", "allow"),
            ("sources", "unknown-git", "warn"), ("sources", "allow-git", ["https://example.invalid"]),
            ("graph", "all-features", False), ("licenses", "allow", ["MIT", "GPL-3.0-only"]),
        ]:
            changed = deepcopy(policy_data)
            changed[section][key] = value
            with self.subTest(setting=key), self.assertRaises(ValueError):
                policy.dependencies(changed)

    def test_only_approved_jobs_can_write(self):
        for name, job, key, value in [
            ("candidate", None, "permissions", "write-all"),
            ("candidate", "verify", "permissions", {"contents": "write"}),
            ("candidate", "security", "permissions", {"id-token": "write"}),
            ("candidate", "security", "secrets", "inherit"),
            ("candidate", "publish", "if", "github.event_name == 'workflow_dispatch'"),
            ("candidate", "publish", "if", "always()"),
            ("candidate", "publish", "environment", "test"),
            ("candidate", "publish", "permissions", {"contents": "write", "attestations": "write"}),
            ("candidate", "verify", "needs", []),
            ("cleanup", "cleanup", "if", "true"),
            ("cleanup", None, "on", {"push": {}}),
        ]:
            doc = deepcopy(getattr(self, name))
            (doc["jobs"][job] if job else doc)[key] = value
            with self.subTest(job=job, value=value), self.assertRaises(ValueError):
                policy.workflow(name + ".yml", doc)

    def test_checks_cannot_be_silently_removed(self):
        for filename, key in [("security.yml", "schedule"), ("security.yml", "workflow_call"),
                              ("candidate.yml", "pull_request"), ("docs-site.yml", "workflow_call")]:
            doc = policy.read(ROOT / ".github/workflows" / filename)
            if key == "pull_request":
                doc["on"][key]["branches"] = ["main"]
            else:
                del doc["on"][key]
            with self.subTest(key=key), self.assertRaises(ValueError):
                policy.workflow(filename, doc)

    def test_site_build_is_part_of_the_required_candidate_gate(self):
        for change in ("missing job", "missing need", "missing check"):
            doc = deepcopy(self.candidate)
            if change == "missing job":
                del doc["jobs"]["site"]
            elif change == "missing need":
                doc["jobs"]["verify"]["needs"].remove("site")
            else:
                doc["jobs"]["verify"]["steps"][0]["run"] = "exit 0"
            with self.subTest(change=change), self.assertRaises(ValueError):
                policy.workflow("candidate.yml", doc)
        doc = policy.read(ROOT / ".github/workflows/docs-site.yml")
        doc["jobs"]["build"]["steps"][2]["run"] = "exit 0"
        with self.assertRaisesRegex(ValueError, "documentation build or preview was removed"):
            policy.workflow("docs-site.yml", doc)

    def test_pages_publish_only_from_main_after_checked_build(self):
        source = policy.read(ROOT / ".github/workflows/pages-preview.yml")
        self.assertEqual(source["on"], {"push": {"branches": ["main"]},
                                        "workflow_dispatch": {}})
        for change in ("pr trigger", "other branch", "release trigger", "missing manual trigger",
                       "skip build", "extra write", "unchecked artifact"):
            doc = deepcopy(source)
            if change == "pr trigger":
                doc["on"]["pull_request"] = {"branches": ["main"]}
            elif change == "other branch":
                doc["on"]["push"]["branches"] = ["release/v*"]
            elif change == "release trigger":
                doc["on"]["release"] = {"types": ["published"]}
            elif change == "missing manual trigger":
                del doc["on"]["workflow_dispatch"]
            elif change == "skip build":
                doc["jobs"]["deploy"]["needs"] = []
            elif change == "extra write":
                doc["jobs"]["build"]["permissions"] = {"contents": "write"}
            else:
                doc["jobs"]["build"]["steps"][2]["run"] = "exit 0"
            with self.subTest(change=change), self.assertRaises(ValueError):
                policy.workflow("pages-preview.yml", doc)

    def test_pages_wait_for_a_published_release_at_the_checked_revision(self):
        revision = "a" * 40
        release = {"tag_name": "v0.4.0", "draft": False, "prerelease": False,
                   "published_at": "2026-12-29T00:00:00Z"}
        tag = {"object": {"type": "commit", "sha": revision}}
        records = {"releases/tags/v0.4.0": release, "git/ref/tags/v0.4.0": tag}
        fetch = records.get

        self.assertEqual(site_publication.select_mode(revision, fetch), "release")
        self.assertEqual(site_publication.select_mode("b" * 40, fetch), "none")
        records["releases/tags/v0.4.0"] = None
        self.assertEqual(site_publication.select_mode(revision, fetch), "none")
        for state in ({"draft": True}, {"prerelease": True}):
            records["releases/tags/v0.4.0"] = release | state
            self.assertEqual(site_publication.select_mode(revision, fetch), "none")
        records["releases/tags/v0.4.0"] = release
        records["git/ref/tags/v0.4.0"] = {"object": {"type": "tag", "sha": "c" * 40}}
        records["git/tags/" + "c" * 40] = {"object": {"type": "commit", "sha": revision}}
        self.assertEqual(site_publication.select_mode(revision, fetch), "release")
        records["git/tags/" + "c" * 40] = {"object": {"type": "tree", "sha": revision}}
        with self.assertRaisesRegex(ValueError, "does not name a commit"):
            site_publication.select_mode(revision, fetch)

    def test_confirmation_records_only_the_checked_commit(self):
        security = policy.read(ROOT / ".github/workflows/security.yml")
        done = security["jobs"]["policy"]["steps"][-1]
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp, "results")
            head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
            for sha in ("0" * 40, head):
                output.write_text("")
                result = subprocess.run(["bash", "-ec", done["run"]], cwd=ROOT,
                                        env=dict(os.environ, GITHUB_SHA=sha, GITHUB_OUTPUT=str(output)))
                self.assertEqual(result.returncode == 0, sha == head)
                self.assertEqual(output.read_text(), f"checked_sha={head}\n" if sha == head else "")

    def test_pr_jobs_do_not_receive_publication_secrets(self):
        for placeholder in ["${{ secrets.RELEASE_KEY }}", "${{ secrets['RELEASE_KEY'] }}"]:
            for scope in ["workflow", "job", "step"]:
                doc = deepcopy(self.candidate)
                job = doc["jobs"]["evidence"]
                target = {"workflow": doc, "job": job, "step": job["steps"][1]}[scope]
                target["env"] = {"RELEASE": placeholder}
                with self.subTest(scope=scope, placeholder=placeholder), self.assertRaises(ValueError):
                    policy.workflow("candidate.yml", doc)

    def test_schedule_matches_documented_windows(self):
        bot = policy.read(ROOT / ".github/dependabot.yml")
        windows = {u["package-ecosystem"]: u["schedule"] for u in bot["updates"]}
        for ecosystem, time in (("cargo", "09:00"), ("github-actions", "09:30")):
            self.assertEqual(windows[ecosystem], dict(interval="weekly", day="monday",
                                                     time=time, timezone="Asia/Tokyo"))
        security = policy.read(ROOT / ".github/workflows/security.yml")
        self.assertEqual(security["on"]["schedule"], [{"cron": "17 21 * * *"}])

    def test_checkout_and_failure_propagation(self):
        for changes in [{}, {"persist-credentials": "true"}]:
            with self.assertRaises(ValueError):
                policy.check_action({"uses": "actions/checkout@" + "a" * 40, "with": changes})
        self.candidate["jobs"]["evidence"]["steps"][0]["run"] = "exit 0"
        with self.assertRaises(ValueError):
            policy.workflow("candidate.yml", self.candidate)
        self.cleanup["jobs"]["cleanup"]["steps"][0]["with"]["ref"] = "main"
        with self.assertRaises(ValueError):
            policy.workflow("cleanup.yml", self.cleanup)


REPO = "example/Kakoi"
SOURCE = "feature/a-test"
TARGET = "release/v0.1.0"
REF = "refs/heads/" + TARGET
EVENT = {
    "action": "closed", "repository": {"full_name": REPO, "default_branch": "trunk"},
    "pull_request": {
        "merged": True, "base": {"ref": TARGET, "repo": {"full_name": REPO}},
        "head": {"ref": SOURCE, "sha": "a" * 40, "repo": {"full_name": REPO}},
    },
}


class Eligibility(unittest.TestCase):
    def test_release_work_names_remain_eligible(self):
        for name in ["release/prep", "release-prep/v0.1.0-verification", "ci/release-security"]:
            event = deepcopy(EVENT)
            event["pull_request"]["head"]["ref"] = name
            self.assertEqual(cleanup.candidate(event, REPO, REF), (name, "a" * 40))

    def test_merged_release_only(self):
        self.assertEqual(cleanup.candidate(EVENT, REPO, REF), (SOURCE, "a" * 40))
        self.assertIsNone(cleanup.candidate(EVENT, REPO, "refs/pull/1/merge"))
        self.assertIsNone(cleanup.candidate({}, REPO, REF))
        for path, value in [
            ("action", "opened"), ("pull_request.merged", False),
            ("pull_request.head.repo.full_name", "fork/Kakoi"),
            ("pull_request.head.repo", None), ("pull_request.head.sha", "deadbeef"),
            ("pull_request.head.ref", "main"), ("pull_request.head.ref", "trunk"),
            ("pull_request.head.ref", TARGET), ("pull_request.head.ref", "release/v9.9.9"),
            ("pull_request.base.ref", "main"), ("pull_request.base.ref", "release/other"),
            ("pull_request.base.ref", "release/v1/nested"),
        ]:
            event = deepcopy(EVENT)
            parts = path.split(".")
            obj = event
            for key in parts[:-1]:
                obj = obj[key]
            obj[parts[-1]] = value
            ref = "refs/heads/" + event["pull_request"]["base"]["ref"]
            with self.subTest(path=path, value=value):
                self.assertIsNone(cleanup.candidate(event, REPO, ref))


class BranchDeletion(unittest.TestCase):
    def git(self, *args):
        return subprocess.check_output(["git", *args], text=True).strip()

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(tmp.name)
        git_env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        git_env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_ALLOW_PROTOCOL="file")
        isolated = patch.dict(os.environ, git_env, clear=True)
        isolated.start()
        self.addCleanup(isolated.stop)
        self.git("init", "-q", "--bare", "remote.git")
        self.git("init", "-q", "work")
        os.chdir("work")
        self.git("remote", "add", "origin", "../remote.git")
        for message in ("merged", "later"):
            self.git("-c", "user.name=Tester", "-c", "user.email=ci@example.invalid",
                     "commit", "--allow-empty", "-qm", message)
        self.head = self.git("rev-parse", "HEAD^")
        self.ref = "refs/heads/" + SOURCE
        self.git("push", "-q", "origin", self.head + ":" + self.ref)
        self.branch = {"name": SOURCE, "protected": False, "commit": {"sha": self.head}}

    def remote(self):
        return self.git("ls-remote", "--refs", "origin", self.ref).split("\t")[0]

    def test_workflow_entry_point_with_local_remote(self):
        # Only the metadata service is simulated. Use a temporary remote and
        # verify the API arguments without contacting GitHub.
        event = deepcopy(EVENT)
        event["pull_request"]["head"]["sha"] = self.head
        event["pull_request"]["merge_commit_sha"] = self.git("rev-parse", "HEAD")
        payload = Path("event.json").resolve()
        payload.write_text(json.dumps(event))
        gh = Path("gh").resolve()
        gh.write_text("""#!/bin/sh
set -eu
case "$*" in
    "api --method GET repos/example/Kakoi") echo '{"default_branch":"main"}' ;;
    "api --method GET repos/example/Kakoi/branches/feature%2Fa-test")
        echo "$BRANCH_JSON" ;;
    "api --method GET repos/example/Kakoi/pulls -f state=open -f head=example:feature/a-test -f per_page=1" | \
    "api --method GET repos/example/Kakoi/pulls -f state=open -f base=feature/a-test -f per_page=1")
        echo '[]' ;;
    *) exit 2 ;;
esac
""")
        gh.chmod(0o755)
        env = dict(os.environ, PATH=f"{gh.parent}:{os.environ['PATH']}", GITHUB_EVENT_NAME="pull_request",
                   GITHUB_EVENT_PATH=str(payload), GITHUB_REPOSITORY=REPO, GITHUB_REF=REF,
                   GITHUB_RUN_ATTEMPT="1", BRANCH_JSON=json.dumps(self.branch))
        command = [sys.executable, "-I", str(ROOT / "scripts/cleanup_branch.py")]
        subprocess.run(command, env=dict(env, GITHUB_EVENT_NAME="push"), check=True, capture_output=True)
        self.assertEqual(self.remote(), self.head)
        subprocess.run(command, env=dict(env, GITHUB_RUN_ATTEMPT="2"), check=True, capture_output=True)
        self.assertEqual(self.remote(), self.head)
        payload.write_text(json.dumps(dict(event, pull_request=dict(event["pull_request"], merge_commit_sha=self.head))))
        self.assertNotEqual(subprocess.run(command, env=env, capture_output=True).returncode, 0)
        self.assertEqual(self.remote(), self.head)
        payload.write_text(json.dumps(event))
        subprocess.run(command, env=env, check=True, capture_output=True)
        self.assertEqual(self.remote(), "")

    def test_exact_source_and_idempotent_retry(self):
        with patch.object(cleanup, "api", side_effect=[self.branch, [], [], {"default_branch": "main"}]):
            self.assertEqual(cleanup.delete_if_unchanged(REPO, SOURCE, self.head), "Removed merged branch")
            self.assertEqual(self.remote(), "")
            cleanup.delete_if_unchanged(REPO, SOURCE, self.head)

    def test_protected_open_pr_or_advanced(self):
        for responses in [[dict(self.branch, protected=True)], [self.branch, [1]], [self.branch, [], [1]]]:
            with patch.object(cleanup, "api", side_effect=responses):
                cleanup.delete_if_unchanged(REPO, SOURCE, self.head)
                self.assertEqual(self.remote(), self.head)
        self.git("push", "-q", "origin", "HEAD:" + self.ref)
        with patch.object(cleanup, "api", side_effect=AssertionError):
            cleanup.delete_if_unchanged(REPO, SOURCE, self.head)
            self.assertEqual(self.remote(), self.git("rev-parse", "HEAD"))

    def test_malformed_pr_lists_never_authorize_deletion(self):
        for response in (None, {}, False, "", 0):
            for position in (0, 1):
                replies = [self.branch] + [[]] * position + [response, []]
                with self.subTest(response=response, position=position):
                    with patch.object(cleanup, "api", side_effect=replies), self.assertRaises(ValueError):
                        cleanup.delete_if_unchanged(REPO, SOURCE, self.head)
                    self.assertEqual(self.remote(), self.head)

    def test_default_branch_changed_since_merge(self):
        with patch.object(cleanup, "api", side_effect=[self.branch, [], [], {"default_branch": SOURCE}]):
            cleanup.delete_if_unchanged(REPO, SOURCE, self.head)
        self.assertEqual(self.remote(), self.head)

    def test_incomplete_or_inconsistent_metadata_retains_the_ref(self):
        for changes in [{"protected": None}, {"name": "other"}, {"commit": {"sha": "f" * 40}}]:
            with patch.object(cleanup, "api", return_value=dict(self.branch, **changes)):
                cleanup.delete_if_unchanged(REPO, SOURCE, self.head)
                self.assertEqual(self.remote(), self.head)
        with patch.object(cleanup, "api", side_effect=OSError), self.assertRaises(OSError):
            cleanup.delete_if_unchanged(REPO, SOURCE, self.head)
        self.assertEqual(self.remote(), self.head)

    def test_lease_rejects_push_during_metadata_checks(self):
        def advance(repo, path="", **params):
            if not path:
                return {"default_branch": "main"}
            if path.startswith("branches/"):
                self.git("push", "-q", "origin", "HEAD:" + self.ref)
                return self.branch
            return []

        with patch.object(cleanup, "api", side_effect=advance), self.assertRaises(subprocess.CalledProcessError) as error:
            cleanup.delete_if_unchanged(REPO, SOURCE, self.head)
        self.assertIn("--force-with-lease=" + self.ref + ":" + self.head, error.exception.cmd)
        self.assertEqual(self.remote(), self.git("rev-parse", "HEAD"))


if __name__ == "__main__":
    unittest.main()
