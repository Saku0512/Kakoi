"""Exercise distribution integrity and a native installation outside the checkout."""
import io
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import native_dist as dist
import native_install as install


class DistributionTests(unittest.TestCase):
    def test_all_targets_and_rejection_cases(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "日本語"
            root.mkdir()
            products = root / "products"
            products.mkdir()
            native_target = install.host_target()
            for filename in ("kakoi", "kakoic", "libkakoi_runtime.a",
                             "kakoi.exe", "kakoic.exe", "kakoi_runtime.lib"):
                (products / filename).write_bytes(b"fixture-" + filename.encode())
            rows = [{"name": name, "version": "1.0.0", "license": "MIT",
                     "copyright": "Copyright fixture", "source_sha256": "a" * 64, "scope": scope}
                    for name, scope in (("ordinary", "normal"), ("build-helper", "build-only"))]
            rows.append({"name": "unicode-width", "version": "0.2.3", "license": "MIT OR Apache-2.0",
                         "copyright": "Copyright fixture", "source_sha256": "b" * 64,
                         "scope": "normal"})
            with (mock.patch.object(dist, "cargo_inventory", side_effect=lambda _: (rows, {"0.1.0"})),
                  mock.patch.object(dist, "banner")):
                for target in dist.SYSTEM:
                    def rustc(args, **_kwargs):
                        if "rev-parse" in args:
                            return "a" * 40 + "\n"
                        return f"host: {target}\n" if "-vV" in args else "rustc 1.99.0 (test)"
                    with (self.subTest(target=target),
                          mock.patch.object(install, "host_target", return_value=target),
                          mock.patch.object(dist.subprocess, "check_output", side_effect=rustc)):
                        with (io.TextIOWrapper(io.BytesIO(), encoding="cp1252") as stdout,
                              mock.patch("sys.stdout", stdout)):
                            directory = dist.build(root / "packages", products)
                        self.assertIn("0.1.0+g" + "a" * 12, directory.name)
                        self.assertEqual(dist.verify(directory, target)["target"], target)
                        if target == native_target:
                            subprocess.run([sys.executable, "-B", str(dist.ROOT / "scripts/native_dist.py"),
                                            "verify", str(directory)],
                                           env={**os.environ, "PYTHONIOENCODING": "cp1252"},
                                           check=True, timeout=30)
                        self.assertIn(target, dist.accepted_rust_hosts(target))
                        if "-linux-musl" in target:
                            self.assertIn(target.replace("-unknown-", "-alpine-"),
                                          dist.accepted_rust_hosts(target))
                        document = json.loads((directory / (directory.name + ".sbom.spdx.json")).read_bytes())
                        self.assertEqual({p["name"] for p in document["packages"]},
                                         {directory.name, "rust-std", "ordinary", "build-helper",
                                          "unicode-width"} | dist.WORKSPACE)
                        notice = (directory / (directory.name + ".NOTICES.md")).read_text("utf-8")
                        self.assertIn("UNICODE LICENSE V3", notice)
                        self.assertIn("Permission is hereby granted", notice)
                        self.assertIn("HAS_PREREQUISITE",
                                      {r["relationshipType"] for r in document["relationships"]})
                        self.assertEqual(len([r for r in document["relationships"]
                                              if r["relationshipType"] == "GENERATED_FROM"]), 3)
                        archive = next(p for p in directory.iterdir() if p.suffix in (".zip", ".gz"))
                        extracted = root / "extract" / directory.name
                        for path, data in dist.archive_contents(archive, directory.name, target).items():
                            destination = extracted / path
                            destination.parent.mkdir(parents=True, exist_ok=True)
                            destination.write_bytes(data)
                        with mock.patch.object(install, "host_target", side_effect=ValueError("unsupported host")):
                            with self.assertRaisesRegex(ValueError, "unsupported host"):
                                install.install(extracted, root / "wrong host")
                        self.assertFalse((root / "wrong host").exists())
                        other_target = ("aarch64-apple-darwin" if target != "aarch64-apple-darwin"
                                        else "x86_64-apple-darwin")
                        with mock.patch.object(install, "host_target", return_value=other_target):
                            with self.assertRaisesRegex(ValueError, "invalid distribution manifest|missing or extra distribution files"):
                                install.install(extracted, root / "wrong target")
                        self.assertFalse((root / "wrong target").exists())
                        extra = directory / "extra"
                        extra.write_text("unlisted")
                        with self.assertRaisesRegex(ValueError, "extra distribution metadata"):
                            dist.verify(directory, target)
                        extra.unlink()
                        checksum = directory / (directory.name + ".sha256")
                        expected = checksum.read_bytes()
                        checksum.write_bytes(b"0" * 64 + b"  wrong\n")
                        with self.assertRaisesRegex(ValueError, "SHA-256"):
                            dist.verify(directory, target)
                        checksum.write_bytes(expected)
                        metadata = directory / (directory.name + ".dependencies.json")
                        original = metadata.read_bytes()
                        content = json.loads(original)
                        content["system"]["runtime"] = "wrong host"
                        metadata.write_bytes(dist.json_bytes(content))
                        with self.assertRaisesRegex(ValueError, "dependency inventory"):
                            dist.verify(directory, target)
                        metadata.write_bytes(original)
                        notices = directory / (directory.name + ".NOTICES.md")
                        notices.write_bytes(b"wrong notice")
                        with self.assertRaisesRegex(ValueError, "notice does not match"):
                            dist.verify(directory, target)
                        notices.write_bytes(dist.archive_contents(archive, directory.name, target)["NOTICES.md"])
                        sbom = directory / (directory.name + ".sbom.spdx.json")
                        original = sbom.read_bytes()
                        content = json.loads(original)
                        content["packages"][0]["checksums"][0]["checksumValue"] = "0" * 64
                        sbom.write_bytes(dist.json_bytes(content))
                        with self.assertRaisesRegex(ValueError, "SBOM digest mismatch"):
                            dist.verify(directory, target)
                        content = json.loads(original)
                        content["creationInfo"]["creators"] = ["Tool: modified"]
                        sbom.write_bytes(dist.json_bytes(content))
                        with self.assertRaisesRegex(ValueError, "SBOM digest mismatch"):
                            dist.verify(directory, target)
                        sbom.write_bytes(original)
                        self.assertEqual(dist.verify(directory, target)["target"], target)

    def test_install_refuses_changed_files_and_symlinks(self):
        target = install.host_target()
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "extracted"
            root.mkdir()
            files = {}
            for name in install.expected_files(target):
                contents = b"test-" + name.encode()
                files[name] = install.hashlib.sha256(contents).hexdigest()
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(contents)
            (root / "manifest.json").write_text(json.dumps({"schema": 1, "version": "0.1.0",
                                                             "revision": "a" * 40,
                                                             "target": target, "files": files}))
            prefix = Path(tmp) / "installed"
            install.install(root, prefix)
            self.assertEqual(install.verify(prefix, target)["files"], files)
            (prefix / "extra").write_bytes(b"foreign")
            with self.assertRaisesRegex(ValueError, "extra distribution files"):
                install.uninstall(prefix)
            (prefix / "extra").unlink()
            (prefix / "extra directory").mkdir()
            with self.assertRaisesRegex(ValueError, "unexpected directory"):
                install.uninstall(prefix)
            (prefix / "extra directory").rmdir()
            (prefix / "LICENSE").write_bytes(b"modified")
            with self.assertRaisesRegex(ValueError, "modified distribution file"):
                install.uninstall(prefix)
            (prefix / "LICENSE").write_bytes(root.joinpath("LICENSE").read_bytes())
            install.uninstall(prefix)
            self.assertFalse(prefix.exists())
            if os.name != "nt":
                alias = Path(tmp) / "linked parent"
                alias.symlink_to(Path(tmp), target_is_directory=True)
                install.install(root, alias / "via alias")
                self.assertTrue((Path(tmp) / "via alias" / "manifest.json").is_file())
                with self.assertRaisesRegex(ValueError, "symlink in installation path"):
                    install.uninstall(alias)
                install.uninstall(alias / "via alias")

    def test_cli_handles_non_encodable_prefix(self):
        target = install.host_target()
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "extracted"
            root.mkdir()
            files = {}
            for name in install.expected_files(target):
                data = (dist.ROOT / "scripts/native_install.py").read_bytes() if name == "install.py" else b"fixture"
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)
                files[name] = dist.sha(data)
            (root / "manifest.json").write_bytes(dist.json_bytes(
                {"schema": 1, "version": "0.1.0", "revision": "a" * 40,
                 "target": target, "files": files}))
            prefix = Path(tmp) / "installed 日本語"
            env = {**os.environ, "PYTHONIOENCODING": "cp1252"}
            for action in ("install", "uninstall"):
                subprocess.run([sys.executable, str(root / "install.py"), action,
                                "--prefix", str(prefix)], env=env, check=True, timeout=30)
            self.assertFalse(prefix.exists())


def native_smoke(products):
    target = install.host_target()
    with tempfile.TemporaryDirectory(prefix="Kakoi package test ") as tmp:
        place = Path(tmp)
        if dist.ROOT in place.resolve().parents:
            raise ValueError("package smoke must run outside checkout")
        directory = dist.build(place / "release", products)
        manifest = dist.verify(directory, target)
        name = directory.name
        suffix = ".zip" if target.endswith("windows-msvc") else ".tar.gz"
        archive = directory / (name + suffix)
        dist.archive_contents(archive, name, target)
        root = place / "extract" / name
        if os.name == "nt":
            root.parent.mkdir(parents=True)
            escaped_archive = str(archive).replace("'", "''")
            escaped_parent = str(root.parent).replace("'", "''")
            command = (f"Expand-Archive -LiteralPath '{escaped_archive}' "
                       f"-DestinationPath '{escaped_parent}' -ErrorAction Stop")
            subprocess.run(["pwsh", "-NoProfile", "-Command", command], check=True, timeout=90)
        else:
            root.mkdir(parents=True)
            subprocess.run(["tar", "-xzf", str(archive), "--strip-components=1", "-C", str(root)],
                           check=True, timeout=90)
            for binary in ("kakoi", "kakoic"):
                assert stat.S_IMODE((root / "bin" / binary).stat().st_mode) == 0o755
        install.verify(root, target)
        prefix = place / "installed Unicode 日本語"
        subprocess.run([sys.executable, str(root / "install.py"), "install", "--prefix", str(prefix)],
                       cwd=place, check=True, timeout=90)
        exe = ".exe" if target.endswith("windows-msvc") else ""
        driver = prefix / "bin" / ("kakoi" + exe)
        environment = os.environ.copy()
        environment.pop("KAKOI_RUNTIME", None)
        environment.pop("KAKOI_TEST_RANKS", None)
        def run(*arguments):
            result = subprocess.run([str(driver), *map(str, arguments)], cwd=place,
                                    env=environment, capture_output=True, timeout=90)
            if result.returncode != 0:
                raise RuntimeError(f"{arguments}: {result.stdout!r} {result.stderr!r}")
            return result.stdout
        assert f"| {target} |" in run("--version").decode()
        assert b"Native link check passed" in run("doctor")
        source = prefix / "examples" / "clock.koi"
        run("check", source)
        assert run("run", source, "-O2") == b"Saku 0\n"
        assert run("run", source, "--interpret") == b"Saku 0\n"
        subprocess.run([sys.executable, str(prefix / "install.py"), "uninstall", "--prefix", str(prefix)],
                       cwd=place, check=True, timeout=90)
        assert not prefix.exists() and manifest["target"] == target
    print(f"Verified native archive, metadata and installation for {target}")


if __name__ == "__main__":
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(DistributionTests)
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    if not result.wasSuccessful():
        sys.exit(1)
    if len(sys.argv) > 1:
        native_smoke(Path(sys.argv[1]).resolve())
