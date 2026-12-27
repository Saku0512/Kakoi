"""Offline checks for event scope and the fast compiler contract."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import native_contract

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import ci_scope


class Selection(unittest.TestCase):
    def test_complete_input_sets(self):
        for mode, files in [
            ("docs", {"ROADMAP.md", "docs/benchmarks.md"}),
            ("docs", {"site/en/learn/index.html", "site/ja/learn/index.html", "site/style.css"}),
            ("full", {".github/workflows/docs-site.yml", "site/assets/site.js"}),
            ("native", {"README.ja.md", "docs/tutorial.md", "docs/install.md"}),
            ("native", {"docs/guide.md", "docs/guide.ja.md", "docs/compatibility.md"}),
            ("full", {"scripts/walkthrough.py"}),
            ("native", {"ROADMAP.md", "crates/core/src/lib.rs", "Cargo.lock"}),
            ("full", {"docs/language-specification.md", "README.md"}),
            ("full", {"proofs/Grammar.v", "crates/core/src/lib.rs"}),
            ("full", {"examples/clock.koi"}), ("full", {"tests/compare.py"}),
            ("full", {"tests/scalar_cases.py"}), ("full", {"tests/diagnostic_cases.py"}),
            ("full", {"tests/coq-differences.json"}), ("full", {"scripts/check.sh"}),
            ("full", {".github/workflows/candidate.yml"}), ("full", {"unknown.md"}),
            ("full", {"site/unknown.sh"}),
            ("full", set()),
        ]:
            with self.subTest(files=files):
                self.assertEqual(ci_scope.classify(files, "pull_request", "release/v0.1.0"), mode)

    def test_publication_and_release(self):
        for event, ref in [("push", ""), ("pull_request", "main")]:
            self.assertEqual(ci_scope.classify({"Cargo.lock"}, event, ref), "full")
            self.assertEqual(ci_scope.classify({"ROADMAP.md"}, event, ref), "docs")
        for event in ("workflow_dispatch", "unknown"):
            self.assertEqual(ci_scope.classify({"ROADMAP.md"}, event, ""), "full")

    def test_git_range_includes_earlier_changes_and_both_sides_of_renames(self):
        def git(*args):
            return subprocess.check_output(["git", *args], text=True).strip()

        def save(path, content):
            Path(path).write_text(content, encoding="utf-8")
            git("add", "-A")
            git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                "commit", "-qm", "fixture")
            return git("rev-parse", "HEAD")

        with tempfile.TemporaryDirectory() as directory:
            previous = os.getcwd()
            try:
                os.chdir(directory)
                git("init", "-q")
                first = save("proof.v", "original")
                code = save("proof.v", "new")
                docs = save("ROADMAP.md", "text")
                self.assertEqual(ci_scope.changed_paths(code), {"ROADMAP.md"})
                self.assertEqual(ci_scope.changed_paths(first), {"proof.v", "ROADMAP.md"})
                self.assertFalse(ci_scope.changed_paths("0" * 40))
                self.assertFalse(ci_scope.changed_paths("HEAD^"))
                Path("proof.v").rename("SECURITY.md")
                renamed = save("SECURITY.md", "new")
                self.assertFalse(ci_scope.changed_paths(docs))
                unusual = save("x\nROADMAP.md", "value")
                self.assertEqual(ci_scope.changed_paths(renamed), {"x\nROADMAP.md"})
                Path("ROADMAP.md").unlink()
                Path("ROADMAP.md").symlink_to("SECURITY.md")
                save("SECURITY.md", "changed")
                self.assertFalse(ci_scope.changed_paths(unusual))
            finally:
                os.chdir(previous)


class Contract(unittest.TestCase):
    def test_every_pinned_input_and_ordered_diagnostics(self):
        compare = native_contract.compare
        cases = compare.expected_report()["cases"]

        def exact(row, directory):
            return cases[row.name]["rust"], cases[row.name]["rust_diagnostics"]

        with patch.object(compare, "rust", side_effect=exact) as run:
            native_contract.check()
            self.assertEqual([c.args[0].name for c in run.call_args_list], list(cases))
        first = next(iter(cases.values()))
        for wrong in [([], first["rust_diagnostics"]), (first["rust"], ("extra",))]:
            with patch.object(compare, "rust", return_value=wrong), self.assertRaises(ValueError):
                native_contract.check()


if __name__ == "__main__":
    unittest.main()
