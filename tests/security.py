"""Run offline using real workflow files and a disposable bare Git remote."""
from copy import deepcopy
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import check_workflows as policy
import cleanup_branch as cleanup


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
            for file in ("Cargo.toml", "Cargo.lock"):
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
                             ("weekly", "monthly"), ("release/v0.1.0", "main")]:
                config.write_text((ROOT / ".github/dependabot.yml").read_text().replace(old, new))
                with self.subTest(old=old), self.assertRaises(ValueError):
                    policy.audit(root)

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
                              ("candidate.yml", "pull_request")]:
            doc = policy.read(ROOT / ".github/workflows" / filename)
            if key == "pull_request":
                doc["on"][key]["branches"] = ["main"]
            else:
                del doc["on"][key]
            with self.subTest(key=key), self.assertRaises(ValueError):
                policy.workflow(filename, doc)

    def test_checkout_and_failure_propagation(self):
        for changes in [{}, {"persist-credentials": "true"}]:
            with self.assertRaises(ValueError):
                policy.check_action({"uses": "actions/checkout@" + "a" * 40, "with": changes})
        self.candidate["jobs"]["verify"]["steps"][0]["run"] = "exit 0"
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
        payload = Path("event.json").resolve()
        payload.write_text(json.dumps(event))
        gh = Path("gh").resolve()
        gh.write_text("""#!/bin/sh
set -eu
case "$*" in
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
                   BRANCH_JSON=json.dumps(self.branch))
        command = [sys.executable, "-I", str(ROOT / "scripts/cleanup_branch.py")]
        subprocess.run(command, env=dict(env, GITHUB_EVENT_NAME="push"), check=True, capture_output=True)
        self.assertEqual(self.remote(), self.head)
        subprocess.run(command, env=env, check=True, capture_output=True)
        self.assertEqual(self.remote(), "")

    def test_exact_source_and_idempotent_retry(self):
        with patch.object(cleanup, "api", side_effect=[self.branch, [], []]):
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

    def test_incomplete_or_inconsistent_metadata_retains_the_ref(self):
        for changes in [{"protected": None}, {"name": "other"}, {"commit": {"sha": "f" * 40}}]:
            with patch.object(cleanup, "api", return_value=dict(self.branch, **changes)):
                cleanup.delete_if_unchanged(REPO, SOURCE, self.head)
                self.assertEqual(self.remote(), self.head)
        with patch.object(cleanup, "api", side_effect=OSError), self.assertRaises(OSError):
            cleanup.delete_if_unchanged(REPO, SOURCE, self.head)
        self.assertEqual(self.remote(), self.head)

    def test_lease_rejects_push_during_metadata_checks(self):
        def advance(repo, path, **params):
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
