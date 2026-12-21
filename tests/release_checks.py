"""Offline boundary tests. No remote, release, or tag is created."""
import json
import re
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import sys

import compare

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import benchmark
import package
import release


class Comparison(unittest.TestCase):
    def test_byte_transport_and_result_framing(self):
        rows = compare.inventory()
        self.assertTrue({"clock", "strict-write", "nominal", "scalar-length", "depth-limit"}
                        <= {r.name for r in rows})
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "Cases.v"
            compare.generate(rows, path)
            data = re.findall(r"map ascii_of_nat \[([^]]*)\]", path.read_text())
            self.assertEqual([bytes(map(int, block.split(";"))) for block in data],
                             [r.source for r in rows])
        accepted = '= "0:accept" : string'
        self.assertEqual(compare.parse_coq(accepted, rows[:1]), [compare.record("accept")])
        for result in ["", accepted, accepted + "\n" + accepted, '= "1:accept" : string',
                       '= "0:WrongType [3,2)" : string', '= "0:InvalidToken [1,500)" : string',
                       accepted + " junk", '= "0:unexpected-fragment" : string']:
            with self.subTest(result=result), self.assertRaises(ValueError):
                compare.parse_coq(result, rows[:2] if result in (accepted, accepted + "\n" + accepted) else rows[:1])

    def test_categories_are_disjoint(self):
        ref = compare.record("reject", "WrongType", 2, 3)
        for verdict, expected in [
            (ref, "match"), (compare.record("accept"), "verdict"),
            (compare.record("reject", "WrongType", 3, 4), "span"),
            (compare.record("reject", "InvalidOperation", 3, 4), "code"),
            (compare.record("unsupported"), "unsupported"), (compare.record("limit"), "limit"),
        ]:
            self.assertEqual(compare.classify(ref, verdict), expected)

    def test_benchmark_checks_each_expected_output(self):
        self.assertEqual(len(list(benchmark.inputs())), 4)
        with self.assertRaises(RuntimeError):
            benchmark.checked([sys.executable, "-c", "print(1)"], b"2\n")


class Release(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.out = self.root / "evidence"
        self.out.mkdir()
        self.sha = "a" * 40
        self.version = "0.1.0"
        self.tag = "v" + self.version
        self.archive = release.archive_path(self.out, self.version)
        self.env = dict(GITHUB_EVENT_NAME="workflow_dispatch", GITHUB_REF="refs/heads/main",
                        GITHUB_SHA=self.sha, GITHUB_REPOSITORY="example/kakoi")
        for attr, value in (("ROOT", self.root), ("revision", lambda: self.sha),
                            ("compiler_version", lambda: self.version)):
            override = patch.object(release, attr, value)
            override.start()
            self.addCleanup(override.stop)
        for name in package.REQUIRED | package.NOTICES:
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("fixture " + name)
        (self.root / "docs").mkdir()
        for name in release.DOCUMENTS:
            (self.root / "docs" / name).write_text("@SHA@ @VERSION@")
        for name in release.EVIDENCE:
            (self.out / name).write_text("fixture " + name)
        self.prepare()
        self.main = self.sha
        self.tag_sha = self.sha
        self.previous = ""
        self.calls = []

    def prepare(self):
        self.archive.unlink(missing_ok=True)
        package.archive(self.root, self.version, self.archive)
        self.archive.with_suffix(".sha256").write_text(package.checksum(self.archive))
        release.seal(self.out, self.sha)

    def gh(self, *args):
        if args[:2] == ("release", "create"):
            self.calls.append(args)
            return "simulated"
        if "--paginate" in args:
            return self.previous
        if args[1].endswith("/git/ref/heads/main"):
            return self.main
        if "/git/ref/tags/" in args[1]:
            return json.dumps({"object": {"type": "tag", "sha": "b" * 40}})
        if "/git/tags/" in args[1]:
            return json.dumps({"object": {"type": "commit", "sha": self.tag_sha}})
        self.fail(args)

    def reject(self, **changes):
        with self.assertRaises(ValueError):
            release.publish(self.out, changes.pop("tag", self.tag), {**self.env, **changes}, self.gh)
        self.assertFalse(self.calls)

    def test_only_stable_dispatch_on_unchanged_main(self):
        for tag in ("spec-v0.1.0", "v0.1.0-dev", "v0.1.0-rc.1", "v00.1.0", "v0.1.1", ""):
            self.reject(tag=tag)
        with patch.object(release, "compiler_version", return_value="0.1.0-dev"):
            self.reject()
        self.reject(GITHUB_EVENT_NAME="pull_request")
        self.reject(GITHUB_EVENT_NAME="push")
        self.reject(GITHUB_REF="refs/heads/release/v0.1.0")
        self.reject(GITHUB_SHA="b" * 40)
        self.tag_sha = "b" * 40
        self.reject()
        self.tag_sha = self.sha
        self.main = "c" * 40
        self.reject()
        self.main = self.sha
        self.previous = "v0.0.1\nv0.1.0"
        self.reject()
        self.previous = ""
        release.publish(self.out, self.tag, self.env, self.gh)
        cmd, = self.calls
        self.assertIn("--verify-tag", cmd)
        self.assertNotIn("--clobber", cmd)
        for asset in self.out.iterdir():
            self.assertIn(str(asset), cmd)

    def test_archive_notices_and_evidence_are_bound(self):
        self.archive.write_bytes(b"corruption")
        self.reject()
        with self.assertRaises(ValueError):
            package.verify_checksum(self.archive)
        self.prepare()
        (self.root / "LICENSE").write_text("different")
        self.reject()
        (self.root / "LICENSE").unlink()
        self.prepare()
        self.reject()
        (self.root / "LICENSE").write_text("approved test data")
        self.prepare()
        (self.out / "compare.json").write_text("changed")
        self.reject()
        with self.assertRaises(ValueError):
            release.seal(self.out, "b" * 40)

    def test_archive_layout_and_duplicate_publication(self):
        with self.assertRaises(FileExistsError):
            package.archive(self.root, self.version, self.archive)
        with self.assertRaises(ValueError):
            package.unpack(self.archive, "0.2.0", self.out / "bad version")
        for name in ("../outside", "extra", "bin/kakoi"):
            with tarfile.open(self.archive, "w:gz") as tar:
                entry = tarfile.TarInfo(f"{package.basename(self.version)}/{name}")
                entry.type = tarfile.SYMTYPE
                entry.linkname = "/tmp"
                tar.addfile(entry)
            with self.assertRaises(ValueError):
                package.unpack(self.archive, self.version, self.out / "bad")
        self.assertFalse((self.out / "outside").exists())


if __name__ == "__main__":
    unittest.main()
