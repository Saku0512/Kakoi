"""Exercise distribution integrity and a native installation outside the checkout."""
import io
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

import installed_archive

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import native_dist as dist
from spdx_inventory import cargo_key, paired_dependencies_ref
from native_release import SLOTS as OUTPUTS, receipt
import native_install as install


def fixture_graph(rows, version, target):
    roots = sorted(cargo_key(name, version) for name in dist.WORKSPACE)
    features = {key: [] for key in roots}
    edges = []
    for row in rows:
        key = cargo_key(row["name"], row["version"])
        features[key] = []
        edges.append({"from": cargo_key("kakoi-cli", version), "to": key,
                      "kind": "normal" if row["scope"] == "normal" else "build"})
    return {"target": target, "profile": "release", "roots": roots, "features": features,
            "edges": sorted(edges, key=lambda e: (e["from"], e["to"], e["kind"]))}


def fixture_system():
    return {key: {"version": None, "evidence": "fixture: version not observed"}
            for key in ("llvm", "linker", "sdk", "runtime_libraries", "linkage")}


class DistributionTests(unittest.TestCase):
    def test_windows_toolchain_uses_clang_link_path_instead_of_path_link(self):
        with tempfile.TemporaryDirectory() as tmp:
            linker = Path(tmp) / "Visual Studio" / "link.exe"
            linker.parent.mkdir()
            linker.write_bytes(b"fixture")
            commands = []

            def run(command, **kwargs):
                commands.append(command)
                if command[0] == "clang.exe":
                    self.assertEqual(kwargs["input"], "")
                    return subprocess.CompletedProcess(command, 0, "",
                        f'"{linker}" "-libpath:C:\\Program Files (x86)\\Windows Kits\\10\\Lib\\10.0.26100.0\\ucrt\\x64"')
                self.assertEqual(command, [str(linker), "/?"])
                return subprocess.CompletedProcess(command, 1,
                    "Microsoft (R) Incremental Linker Version 14.52.37032.0\n usage: LINK", "")

            with mock.patch.object(dist.subprocess, "run", side_effect=run):
                observed_linker, sdk = dist.windows_toolchain_observations()
            self.assertEqual(commands[1], [str(linker), "/?"])
            self.assertEqual(observed_linker["version"], "14.52.37032.0")
            self.assertEqual(sdk["version"], "10.0.26100.0")
            dist.check_system_observations({**fixture_system(), "linker": observed_linker, "sdk": sdk})

            with mock.patch.object(dist.subprocess, "run", return_value=
                                   subprocess.CompletedProcess([], 1, "link: error Version 1.0.0", "")):
                wrong = dist.observed_version([str(linker), "/?"],
                    r"^Microsoft \(R\) Incremental Linker Version\s+(\d+(?:\.\d+)+)",
                    accept_nonzero=True)
            self.assertIsNone(wrong["version"])

    def test_windows_toolchain_does_not_guess_when_link_path_is_missing(self):
        output = '"link.exe" "-libpath:C:\\Windows Kits\\10\\Lib\\10.0.26100.0\\ucrt\\x64"'
        with mock.patch.object(dist.subprocess, "run", return_value=
                               subprocess.CompletedProcess([], 0, "", output)) as run:
            linker, sdk = dist.windows_toolchain_observations()
        self.assertEqual(run.call_count, 1)
        self.assertIsNone(linker["version"])
        self.assertEqual(sdk["version"], "10.0.26100.0")

    def test_function_text_requires_exactly_one_primary_diagnostic(self):
        for source, label, prefix in (("関数 fragment.koi", "バイト", "エラー "), ("<repl>", "bytes", "")):
            header = f"{source}:1:6: {prefix}WrongArity [{label} 5..7]: bad call\n"
            details = "  | id()\n  | ^^\n  = hint\n"

            def check(stderr, code="WrongArity"):
                result = subprocess.CompletedProcess([], 1, b"", stderr.encode("utf-8"))
                installed_archive.check_text(result, source, label, 5, 7, code)

            check(header + details)
            check(header.replace("WrongArity", "MissingEvidence") + details, "MissingEvidence")
            other = header.replace("WrongArity", "WrongType")
            for bad in (header + details + other, other + "  | " + header,
                        header.replace("5..7", "3..5"), header.replace(source, "other.koi")):
                with self.subTest(source=source, stderr=bad), self.assertRaises(RuntimeError):
                    check(bad)

    def test_installed_diagnostic_requires_one_json_record_for_the_source(self):
        source = Path("範囲 error.koi")
        record = {"version": 1, "severity": "error", "code": "ConstraintViolation", "file": str(source)}
        data = json.dumps(record).encode() + b"\n"
        result = subprocess.CompletedProcess([], 1, b"", data)
        installed_archive.check_diagnostic(result, source)
        for bad in (b'{"code":"ConstraintViolation"', data * 2, data.rstrip(),
                    json.dumps(dict(record, file="other.koi")).encode() + b"\n"):
            with self.assertRaises((ValueError, RuntimeError)):
                installed_archive.check_diagnostic(subprocess.CompletedProcess([], 1, b"", bad), source)

    def test_replay_records_actual_product_directory(self):
        for directory in ("target/release", "target/x86_64-unknown-linux-gnu/release", "new dir/日本語"):
            self.assertEqual(replay_command(dist.ROOT / directory),
                             [sys.executable, "-B", "tests/native_distribution.py", str(Path(directory))])

    def test_matrix_receipt_matches_host_and_revision(self):
        self.assertEqual(set(OUTPUTS), set(dist.SYSTEM))
        self.assertEqual(len(set(OUTPUTS.values())), 7)
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / "receipt"
            for target, key in OUTPUTS.items():
                with mock.patch.dict(os.environ, KAKOI_EXPECT_TARGET=target,
                                     GITHUB_SHA="a" * 40, GITHUB_OUTPUT=str(output)):
                    output.write_text("")
                    for wrong, revision in (("other", "a" * 40), (target, "b" * 40)):
                        with self.assertRaisesRegex(ValueError, "unexpected"):
                            record_success({"target": wrong, "revision": revision}, Path(tmp))
                    self.assertEqual(output.read_text(), "")
                    expected = receipt(Path(tmp))
                    record_success({"target": target, "revision": "a" * 40}, Path(tmp))
                    self.assertEqual(output.read_text(), f"{key}={'a' * 40}:{expected}\n")

    def test_all_targets_and_rejection_cases(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "日本語"
            root.mkdir()
            products = root / "products"
            products.mkdir()
            for filename in ("kakoi", "kakoic", "libkakoi_runtime.a",
                             "kakoi.exe", "kakoic.exe", "kakoi_runtime.lib"):
                (products / filename).write_bytes(b"fixture-" + filename.encode())
            rows = [{"name": name, "version": "1.0.0", "license": "MIT",
                     "copyright": "Copyright fixture", "source_sha256": "a" * 64, "scope": scope}
                    for name, scope in (("ordinary", "normal"), ("build-helper", "build-only"))]
            rows.append({"name": "unicode-width", "version": "0.2.3", "license": "MIT OR Apache-2.0",
                         "copyright": "Copyright fixture", "source_sha256": "b" * 64,
                         "scope": "normal"})
            with (mock.patch.object(dist, "cargo_inventory", side_effect=lambda target:
                                    (rows, {"0.1.0"}, fixture_graph(rows, "0.1.0", target))),
                  mock.patch.object(dist, "system_observations", return_value=fixture_system()),
                  mock.patch.object(dist, "check_reviewed_cargo"),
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
                        self.assertIn(target, dist.accepted_rust_hosts(target))
                        if "-linux-musl" in target:
                            self.assertIn(target.replace("-unknown-", "-alpine-"),
                                          dist.accepted_rust_hosts(target))
                        document = json.loads((directory / (directory.name + ".sbom.spdx.json")).read_bytes())
                        self.assertEqual(document["packages"][0]["externalRefs"],
                                         paired_dependencies_ref(directory.name))
                        self.assertEqual(document["packages"][0]["licenseConcluded"], "NOASSERTION")
                        self.assertIn("exact source commit " + "a" * 40,
                                      document["packages"][0]["sourceInfo"])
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
                        original_metadata = metadata.read_bytes()
                        content = json.loads(original_metadata)
                        content["system"]["runtime"] = "wrong host"
                        metadata.write_bytes(dist.json_bytes(content))
                        with self.assertRaisesRegex(ValueError, "dependency inventory"):
                            dist.verify(directory, target)
                        metadata.write_bytes(original_metadata)
                        content = json.loads(original_metadata)
                        content["cargo_graph"]["edges"].pop()
                        metadata.write_bytes(dist.json_bytes(content))
                        with self.assertRaisesRegex(ValueError, "Cargo"):
                            dist.verify(directory, target)
                        metadata.write_bytes(original_metadata)
                        content = json.loads(original_metadata)
                        content["system_observations"]["llvm"]["version"] = "18.0.0"
                        content["system_observations"]["llvm"]["evidence"] = "LLVM version 18.0.0"
                        metadata.write_bytes(dist.json_bytes(content))
                        with self.assertRaisesRegex(ValueError, "LLVM"):
                            dist.verify(directory, target)
                        metadata.write_bytes(original_metadata)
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
                        for field, replacement in (("sourceInfo", "wrong source"),
                                                   ("supplier", "Person: invented"),
                                                   ("licenseDeclared", "MIT"),
                                                   ("externalRefs", [])):
                            content = json.loads(original)
                            content["packages"][0][field] = replacement
                            changed = dist.json_bytes(content)
                            sbom.write_bytes(changed)
                            inventory = json.loads(metadata.read_bytes())
                            inventory["sbom_sha256"] = dist.sha(changed)
                            metadata.write_bytes(dist.json_bytes(inventory))
                            with self.assertRaisesRegex(ValueError, "SBOM"):
                                dist.verify(directory, target)
                            sbom.write_bytes(original)
                            metadata.write_bytes(original_metadata)
                        self.assertEqual(dist.verify(directory, target)["target"], target)

    def test_cli_verifies_companion_metadata_with_portable_output(self):
        target = install.host_target()
        with tempfile.TemporaryDirectory() as tmp:
            products = Path(tmp) / "products"
            products.mkdir()
            for filename in ("kakoi", "kakoic", "libkakoi_runtime.a",
                             "kakoi.exe", "kakoic.exe", "kakoi_runtime.lib"):
                (products / filename).write_bytes(b"fixture-" + filename.encode())
            def rustc(args, **_kwargs):
                if "rev-parse" in args:
                    return "a" * 40 + "\n"
                return f"host: {target}\n" if "-vV" in args else "rustc 1.99.0 (test)"
            with (mock.patch.object(dist, "cargo_inventory", return_value=(
                    [], {"0.1.0"}, fixture_graph([], "0.1.0", target))),
                  mock.patch.object(dist, "system_observations", return_value=fixture_system()),
                  mock.patch.object(dist, "banner"),
                  mock.patch.object(dist.subprocess, "check_output", side_effect=rustc)):
                directory = dist.build(Path(tmp) / "packages", products)
            subprocess.run([sys.executable, "-B", str(dist.ROOT / "scripts/native_dist.py"),
                            "verify", str(directory)],
                           env={**os.environ, "PYTHONIOENCODING": "cp1252"},
                           check=True, timeout=30)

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


def record_success(manifest, directory):
    if "KAKOI_EXPECT_TARGET" in os.environ:
        target = manifest["target"]
        revision = manifest["revision"]
        dist.require(target == os.environ["KAKOI_EXPECT_TARGET"], "unexpected native host")
        dist.require(revision == os.environ["GITHUB_SHA"], "unexpected source revision")
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as stream:
            print(f"{OUTPUTS[target]}={revision}:{receipt(directory)}", file=stream)


def reject_foreign(root, place, manifest):
    path = root / "manifest.json"
    original = path.read_bytes()
    target = manifest["target"]
    arch = "aarch64" if target.startswith("x86_64-") else "x86_64"
    foreign = arch + "-" + target.split("-", 1)[1]
    prefix = place / "foreign"
    try:
        path.write_bytes(dist.json_bytes({**manifest, "target": foreign}))
        result = subprocess.run([sys.executable, str(root / "install.py"), "install",
                                 "--prefix", str(prefix)], cwd=place, capture_output=True, timeout=90)
        dist.require(result.returncode == 1 and b"invalid distribution manifest" in result.stderr
                     and not prefix.exists(), f"expected rejection of {foreign}: {result}")
    finally:
        path.write_bytes(original)


def replay_command(products):
    directory = products.relative_to(dist.ROOT) if products.is_relative_to(dist.ROOT) else products
    return [sys.executable, "-B", "tests/native_distribution.py", str(directory)]


def native_smoke(products):
    target = install.host_target()
    with tempfile.TemporaryDirectory(prefix="Kakoi package test ") as tmp:
        place = Path(tmp)
        if dist.ROOT in place.resolve().parents:
            raise ValueError("package smoke must run outside checkout")
        directory = dist.build(place / "release", products)
        manifest = dist.verify(directory, target)
        tested = receipt(directory)
        name = directory.name
        suffix = ".zip" if target.endswith("windows-msvc") else ".tar.gz"
        archive = directory / (name + suffix)
        print(json.dumps({"revision": manifest["revision"], "target": target,
                          "archive": archive.name, "sha256": install.digest(archive),
                          "reproduce": replay_command(products)}),
              flush=True)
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
                dist.require(stat.S_IMODE((root / "bin" / binary).stat().st_mode) == 0o755,
                             f"incorrect executable permissions: {binary}")
        dist.require(install.verify(root, target) == manifest, "extracted manifest changed")
        reject_foreign(root, place, manifest)
        prefix = place / "installed Unicode 日本語"
        subprocess.run([sys.executable, str(root / "install.py"), "install", "--prefix", str(prefix)],
                       cwd=place, check=True, timeout=90)
        shutil.rmtree(root.parent)
        dist.require(install.verify(prefix, target) == manifest, "installed manifest changed")
        fixture = place / "installed_archive.py"
        shutil.copyfile(Path(__file__).with_name(fixture.name), fixture)
        work = place / "空 directory"
        work.mkdir()
        subprocess.run([sys.executable, "-I", str(fixture), str(prefix), target],
                       cwd=work, check=True, timeout=600)
        subprocess.run([sys.executable, str(prefix / "install.py"), "uninstall", "--prefix", str(prefix)],
                       cwd=place, check=True, timeout=90)
        dist.require(not prefix.exists(), "uninstall left a package behind")
        if "KAKOI_STAGE" in os.environ:
            directory = Path(os.environ["KAKOI_STAGE"]) / name
            shutil.copytree(archive.parent, directory)
        dist.require(receipt(directory) == tested, "tested package changed during staging")
        record_success(manifest, directory)
    print(f"Verified native archive, metadata and installation for {target}")


if __name__ == "__main__":
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(DistributionTests)
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    if not result.wasSuccessful():
        sys.exit(1)
    if len(sys.argv) > 1:
        native_smoke(Path(sys.argv[1]).resolve())
