"""Validate generated SPDX 2.3 documents with the upstream spdx-tools parser."""
import io
import json
from pathlib import Path
import sys
import tarfile
import tempfile
import tomllib
import unittest
from unittest.mock import patch

from packageurl import PackageURL

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import native_dist
import package
import sbom
from spdx_upstream import validate_documents
from spdx_inventory import (CRATES_IO_SOURCE, cargo_external_refs, check_cargo_purls,
                            check_file_checksums, file_checksums, cargo_key,
                            spdx_license_expression)


class Compatibility(unittest.TestCase):
    def validate_upstream(self, document, directory):
        path = directory / "fixture.sbom.spdx.json"
        path.write_text(json.dumps(document), encoding="utf-8")
        self.assertEqual(validate_documents(directory, 1), [path])
        with self.assertRaisesRegex(ValueError, "expected 2 regular SPDX documents"):
            validate_documents(directory, 2)

    def test_native_targets_and_rejected_components(self):
        row = {"name": "serde_json", "version": "1.0.157", "license": "MIT",
               "copyright": "NOASSERTION", "source_sha256": "a" * 64, "scope": "normal"}
        files = {"bin/kakoi": b"fixture bytes"}
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for target in native_dist.SYSTEM:
                with self.subTest(target=target):
                    target_dir = root / target
                    target_dir.mkdir()
                    roots = sorted(cargo_key(name, "0.5.0") for name in native_dist.WORKSPACE)
                    crate = cargo_key(row["name"], row["version"])
                    graph = {"target": target, "profile": "release", "roots": roots,
                             "features": {key: [] for key in [*roots, crate]},
                             "edges": [{"from": cargo_key("kakoi-cli", "0.5.0"), "to": crate,
                                        "kind": "normal"}]}
                    document = native_dist.sbom("kakoi-fixture", target, "0.5.0", "a" * 40,
                                                "1.85.1", b"archive", files, [row], graph)
                    self.validate_upstream(document, target_dir)
                    check_file_checksums(document["files"],
                                         {name: file_checksums(data) for name, data in files.items()})
                    check_cargo_purls(document["packages"], {(row["name"], row["version"])},
                                      "kakoi-fixture")
                    self.assertEqual(next(p for p in document["packages"]
                                          if p["name"] == row["name"])["externalRefs"],
                                     cargo_external_refs(row["name"], row["version"]))
                    parsed = PackageURL.from_string(next(p for p in document["packages"]
                        if p["name"] == row["name"])["externalRefs"][0]["referenceLocator"])
                    self.assertEqual((parsed.type, parsed.name, parsed.version),
                                     ("cargo", row["name"], row["version"]))
                    self.assertTrue(all("externalRefs" not in p for p in document["packages"]
                                        if p["name"] in native_dist.WORKSPACE or p["name"] == "rust-std"))
            self.assertEqual(len(validate_documents(root, 7)), 7)

            entry = document["files"][0]
            original = json.loads(json.dumps(entry["checksums"]))
            for invalid in (original[:1], original + original[:1],
                            [dict(original[0], checksumValue="0" * 40), original[1]],
                            [original[0], dict(original[1], checksumValue="0" * 64)]):
                entry["checksums"] = invalid
                with self.assertRaisesRegex(ValueError, "checksums"):
                    check_file_checksums(document["files"],
                                         {name: file_checksums(data) for name, data in files.items()})
            entry["checksums"] = original
            crate = next(p for p in document["packages"] if p["name"] == row["name"])
            for invalid in ([], cargo_external_refs(row["name"], "0.0.0"),
                            cargo_external_refs(row["name"], row["version"]) * 2):
                crate["externalRefs"] = invalid
                with self.assertRaisesRegex(ValueError, "PURL"):
                    check_cargo_purls(document["packages"], {(row["name"], row["version"])},
                                      "kakoi-fixture")

    def test_legacy_cargo_license_spelling_in_windows_spdx(self):
        self.assertEqual(spdx_license_expression("MIT/Apache-2.0"), "MIT OR Apache-2.0")
        with self.assertRaisesRegex(ValueError, "unreviewed Cargo SPDX license"):
            spdx_license_expression("unknown/license")
        self.assertEqual(native_dist.reviewed_cargo()[("winapi", "0.3.9")][0],
                         "MIT/Apache-2.0")
        rows = [{"name": name, "version": version, "license": "MIT/Apache-2.0",
                 "copyright": "Copyright (c) upstream", "source_sha256": "a" * 64,
                 "scope": "normal"} for name, version in (("fs2", "0.4.3"),
                                                    ("winapi", "0.3.9"))]
        roots = sorted(cargo_key(name, "0.5.0") for name in native_dist.WORKSPACE)
        fs2, winapi = (cargo_key(row["name"], row["version"]) for row in rows)
        graph = {"target": "x86_64-pc-windows-msvc", "profile": "release", "roots": roots,
                 "features": {key: [] for key in [*roots, fs2, winapi]},
                 "edges": [{"from": fs2, "to": winapi, "kind": "normal"},
                           {"from": cargo_key("kakoi-cli", "0.5.0"), "to": fs2,
                            "kind": "normal"}]}
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            document = native_dist.sbom("kakoi-fixture", graph["target"], "0.5.0", "a" * 40,
                                        "1.85.1", b"archive", {"bin/kakoi.exe": b"fixture"},
                                        rows, graph)
            self.validate_upstream(document, root)
            self.assertEqual({p["licenseDeclared"] for p in document["packages"]
                              if p["name"] in ("fs2", "winapi")}, {"MIT OR Apache-2.0"})

    def test_debian_bundle(self):
        version = "0.5.0"
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            archive = root / "fixture.tar.gz"
            with tarfile.open(archive, "w:gz") as tar:
                for name in sorted(package.REQUIRED):
                    contents = name.encode()
                    info = tarfile.TarInfo(f"{package.basename(version)}/{name}")
                    info.size = len(contents)
                    tar.addfile(info, io.BytesIO(contents))
            rows = {(name, version): "MIT" for name in package.WORKSPACE}
            rows.update(sbom.notices("Cargo dependencies"))
            locked = {(p["name"], p["version"]): p["checksum"] for p in
                      tomllib.loads((package.ROOT / "Cargo.lock").read_text())["package"]
                      if "checksum" in p}
            selected = {f"{name}@{ver}": {"name": name, "version": ver, "license": license,
                        "source": None if name in package.WORKSPACE else CRATES_IO_SOURCE,
                        "checksum": None if name in package.WORKSPACE else locked[(name, ver)]}
                        for (name, ver), license in rows.items()}

            def output(args, **kwargs):
                return "rustc 1.85.1" if args[0] == "rustc" else "1797990000"

            with patch.object(sbom, "cargo_graph", return_value=(selected, set(), set(selected))), \
                    patch.object(sbom.subprocess, "check_output", side_effect=output):
                document = sbom.generate(archive, version)
            self.validate_upstream(document, root)
            self.assertEqual(next(p for p in document["packages"] if p["name"] == "fs2")
                             ["licenseDeclared"], "MIT OR Apache-2.0")
            self.assertEqual(len(document["files"]), len(package.REQUIRED))
            self.assertEqual(sum("externalRefs" in p for p in document["packages"]),
                             len(sbom.notices("Cargo dependencies")))
            for row in document["packages"]:
                if "externalRefs" in row:
                    parsed = PackageURL.from_string(row["externalRefs"][0]["referenceLocator"])
                    self.assertEqual((parsed.type, parsed.name, parsed.version),
                                     ("cargo", row["name"], row["versionInfo"]))


if __name__ == "__main__":
    unittest.main()
