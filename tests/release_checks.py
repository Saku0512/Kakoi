"""Offline boundary tests. No remote, release, or tag is created."""
from io import BytesIO
import json
import os
import subprocess
import hashlib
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


    def test_matching_cases_cannot_disappear_or_change_silently(self):
        rows = compare.inventory()
        with patch.object(compare, "CASES", [c for c in compare.CASES if c.name != "scalar-length"]):
            with self.assertRaises(ValueError):
                compare.inventory()
        from dataclasses import replace
        changed = [replace(c, source=c.source + b" ") if c.name == "nominal" else c
                   for c in compare.CASES]
        with patch.object(compare, "CASES", changed), self.assertRaises(ValueError):
            compare.inventory()
        self.assertEqual(rows, compare.inventory())

    def test_report_preserves_differences_and_their_expected_diagnostics(self):
        for field in ("missing", "span", "code", "counts", "secondary", "verdict"):
            data = compare.expected_report()
            cases = data["cases"]
            if field == "missing":
                del cases["clock"]
            elif field == "span":
                cases["strict-write"]["coq"] = ["reject", "ConstraintViolation", 0, 1]
            elif field == "code":
                cases["unknown-type"]["coq"] = cases["unknown-type"]["rust"]
            elif field == "counts":
                data["counts"]["match"] += 1
            elif field == "secondary":
                cases["phase-order"]["rust_diagnostics"] = cases["phase-order"]["rust_diagnostics"][:1]
            else:
                cases["clock"]["coq"] = ["reject", "WrongType", 0, 1]
            with self.subTest(field=field), self.assertRaises(ValueError):
                compare.verify_report(data)

    def test_rss_samples_must_be_fresh(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(benchmark, "checked", return_value=1):
            work = Path(tmp)
            (work / "rss").write_text("123")
            with self.assertRaises((FileNotFoundError, ValueError)):
                benchmark.measure(["unused"], b"", 1, work)

    def test_comparison_never_overwrites_a_report(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "result.json"
            path.write_bytes(b"previous")
            with self.assertRaises(FileExistsError):
                compare.write_report(path, {})
            result = subprocess.run(["sh", "proofs/check.sh", "--compare", path],
                                    cwd=compare.ROOT, capture_output=True, timeout=5)
            self.assertEqual(result.returncode, 2)
            self.assertEqual(path.read_bytes(), b"previous")


class Packaging(unittest.TestCase):
    def test_workspace_licenses_and_linux_notices(self):
        package.verify_notices(package.ROOT, package.ROOT)
        text = (package.ROOT / "THIRD_PARTY_NOTICES.md").read_text("utf-8")
        package.verify_cargo_notices(text)
        with self.assertRaisesRegex(ValueError, "review Cargo notices"):
            package.verify_cargo_notices(text.replace("| `autocfg`", "| `other`"))

    def test_reviewed_notices_survive_packaging(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in package.NOTICES:
                (root / name).write_bytes((package.ROOT / name).read_bytes())
            package.verify_notices(root, root)
            for name, removed in [
                ("LICENSE", "The above copyright notice and this permission notice"),
                ("THIRD_PARTY_NOTICES.md", "Copyright (c) 2018 Josh Stone"),
                ("THIRD_PARTY_NOTICES.md", "| `addr2line`"),
                ("THIRD_PARTY_NOTICES.md", "UNICODE LICENSE V3"),
            ]:
                with self.subTest(removed=removed):
                    source = root / name
                    data = source.read_bytes()
                    self.assertIn(removed.encode(), data)
                    # Even a byte-for-byte copy of a damaged checkout must fail.
                    source.write_bytes(data.replace(removed.encode(), b""))
                    with self.assertRaisesRegex(ValueError, "unreviewed notice"):
                        package.verify_notices(root, root)
                    source.write_bytes(data)

    def test_documented_install_stops_on_failure(self):
        guide = (package.ROOT / "docs/install.md").read_text("utf-8")
        commands, = [s for s in re.findall(r"^```sh\n(.*?)^```$", guide, re.M | re.S)
                     if "sha256sum" in s]
        version = re.search(r"^version=(\S+)$", commands, re.M)[1]
        name = package.basename(version)
        with tempfile.TemporaryDirectory(prefix="Kakoi install ") as tmp:
            root = Path(tmp)
            prefix = root / ".local/opt" / name
            archive = root / (name + ".tar.gz")
            sidecar = archive.with_suffix(".sha256")
            log = root / "runs"
            driver = b'#!/bin/sh\necho "$1" >> "$HOME/runs"\nexit "$STATUS"\n'
            with tarfile.open(archive, "w:gz") as tar:
                entry = tarfile.TarInfo(name + "/bin/kakoi")
                entry.size, entry.mode = len(driver), 0o755
                tar.addfile(entry, BytesIO(driver))

            def install(status=0):
                return subprocess.run(["sh", "-c", commands], cwd=root, capture_output=True,
                                      env=dict(HOME=tmp, PATH="/usr/bin:/bin", STATUS=str(status)),
                                      timeout=20).returncode

            # A checksum for another file can pass sha256sum -c on its own.
            other = root / "other"
            other.write_bytes(b"other")
            for invalid in ("0" * 64 + "  " + archive.name + "\n", package.checksum(other)):
                sidecar.write_text(invalid)
                self.assertNotEqual(install(), 0)
                self.assertFalse(prefix.exists())
                self.assertFalse(log.exists())
            sidecar.write_text(package.checksum(archive))
            self.assertEqual(install(), 0)
            self.assertEqual(log.read_text().splitlines(), ["doctor", "run"])
            log.unlink()
            self.assertNotEqual(install(), 0)
            self.assertFalse(log.exists())
            prefix.rename(root / "previous")
            self.assertNotEqual(install(1), 0)
            self.assertEqual(log.read_text().splitlines(), ["doctor"])

    def test_archive_requires_both_notice_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for missing in ("THIRD_PARTY_NOTICES.md", "LICENSE"):
                path = root / (missing + ".tar.gz")
                with tarfile.open(path, "w:gz") as tar:
                    for name in sorted(package.REQUIRED - {missing}):
                        entry = tarfile.TarInfo(package.basename("0.1.0") + "/" + name)
                        entry.mode = 0o755 if name in package.BIN else 0o644
                        entry.size = 1
                        tar.addfile(entry, BytesIO(b"x"))
                with self.assertRaisesRegex(ValueError, "missing archive"):
                    package.unpack(path, "0.1.0", root / ("out-" + missing))

    def test_stale_host_output_is_never_installed(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            target = root / "custom target"
            prefix = root / "prefix"
            tools = root / "tools"
            tools.mkdir()
            # A configured target moves Cargo's products into a triple subdirectory.
            for subdir, data in [("release", b"stale"), (package.TARGET + "/release", b"current")]:
                dest = target / subdir
                dest.mkdir(parents=True)
                for name in ("kakoi", "kakoic", "libkakoi_runtime.a"):
                    (dest / name).write_bytes(data)
            cargo = tools / "cargo"
            cargo.write_text('#!/bin/sh\nexit 0\n')
            cargo.chmod(0o755)
            env = dict(os.environ, PATH=str(tools) + ":" + os.environ["PATH"],
                       PREFIX=str(prefix), CARGO_BUILD_TARGET=package.TARGET, CARGO_TARGET_DIR=str(target))
            subprocess.run(["sh", "scripts/install.sh"], cwd=package.ROOT, env=env, check=True)
            for name in package.BIN | {package.RUNTIME}:
                self.assertEqual((prefix / name).read_bytes(), b"current")

    def test_failed_smoke_does_not_publish_or_block_retry(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            installed, out = root / "installed", root / "out"
            for name in package.BIN | {package.RUNTIME}:
                path = installed / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b"build")
            with patch.object(package, "smoke", side_effect=RuntimeError("failed")):
                with self.assertRaises(RuntimeError):
                    package.package(out, installed)
            self.assertEqual(list(out.iterdir()), [])
            with patch.object(package, "smoke"):
                package.package(out, installed)
                original = {p.name: p.read_bytes() for p in out.iterdir()}
                self.assertEqual(len(original), 2)
                with self.assertRaises(FileExistsError):
                    package.package(out, installed)
                self.assertEqual(original, {p.name: p.read_bytes() for p in out.iterdir()})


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
        for name in package.REQUIRED:
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            if name in package.NOTICES:
                path.write_bytes((package.ROOT / name).read_bytes())
            else:
                path.write_text("fixture " + name)
        (self.root / "docs").mkdir()
        (self.root / "docs/install.md").write_bytes((self.root / "INSTALL.md").read_bytes())
        for name in release.DOCUMENTS:
            (self.root / "docs" / name).write_text("@SHA@ @VERSION@")
        for name in release.EVIDENCE:
            (self.out / name).write_text("fixture " + name)
        (self.out / "compare.json").write_text(json.dumps(compare.expected_report()))
        self.tested = "".join(package.checksum(self.root / name, name)
                              for name in sorted(package.BIN | {package.RUNTIME}))
        self.prepare()
        self.main = self.sha
        self.tag_sha = self.sha
        self.previous = ""
        self.calls = []

    def prepare(self):
        for name in ("candidate.json", "SHA256SUMS", *release.DOCUMENTS):
            (self.out / name).unlink(missing_ok=True)
        (self.out / "installation.sha256").write_text(self.tested)
        self.archive.unlink(missing_ok=True)
        package.archive(self.root, self.version, self.archive)
        self.archive.with_suffix(".sha256").write_text(package.checksum(self.archive))
        release.seal(self.out, self.sha)
        self.env["KAKOI_VERIFIED_SUMS"] = hashlib.sha256((self.out / "SHA256SUMS").read_bytes()).hexdigest()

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
        for name in package.NOTICES:
            path = self.root / name
            original = path.read_bytes()
            path.write_text("different")
            self.reject()
            path.unlink()
            self.reject()
            path.write_bytes(original)
        (self.out / "compare.json").write_text("changed")
        self.reject()
        with self.assertRaises(ValueError):
            release.seal(self.out, "b" * 40)

    def test_blank_notices_prevent_sealing(self):
        for name in package.NOTICES:
            source = self.root / name
            original = source.read_bytes()
            source.write_text("  \n")
            with self.assertRaisesRegex(ValueError, "empty or changed notice"):
                self.prepare()
            source.write_bytes(original)

    def test_changed_notice_prevents_sealing_even_with_valid_checksum(self):
        (self.out / "SHA256SUMS").unlink()
        for name in package.NOTICES:
            source = self.root / name
            original = source.read_bytes()
            source.write_text("updated after packaging")
            with self.assertRaisesRegex(ValueError, "empty or changed notice"):
                release.seal(self.out, self.sha)
            self.assertFalse((self.out / "SHA256SUMS").exists())
            source.write_bytes(original)

    def test_seal_rejects_stale_instructions_and_example(self):
        for name in ("INSTALL.md", "examples/clock.koi"):
            with self.subTest(name=name):
                for file in ("candidate.json", "SHA256SUMS", *release.DOCUMENTS):
                    (self.out / file).unlink(missing_ok=True)
                path = self.root / name
                original = path.read_bytes()
                path.write_text("stale")
                self.archive.unlink()
                package.archive(self.root, self.version, self.archive)
                self.archive.with_suffix(".sha256").write_text(package.checksum(self.archive))
                path.write_bytes(original)
                with self.assertRaisesRegex(ValueError, "changed packaged file"):
                    release.seal(self.out, self.sha)

    def test_seal_rejects_missing_cases_and_mixed_binaries(self):
        report = self.out / "compare.json"
        original = report.read_bytes()
        report.write_text("{}")
        with self.assertRaisesRegex(ValueError, "unexpected comparison"):
            self.prepare()
        report.write_bytes(original)
        (self.root / "bin/kakoi").write_bytes(b"another build")
        with self.assertRaisesRegex(ValueError, "tested installation"):
            self.prepare()

    def test_substituted_manifest_and_evidence_do_not_change_verified_digest(self):
        self.reject(KAKOI_VERIFIED_SUMS="")
        (self.out / "compiler.log").write_text("different build")
        (self.out / "SHA256SUMS").write_text(release.inventory(release.assets(self.out, self.version)))
        self.reject()

    def test_candidate_cannot_be_resealed(self):
        with self.assertRaises((FileExistsError, ValueError)):
            release.seal(self.out, self.sha)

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
