"""Exercise the archive inspection used for seven-target LTO evidence."""

import importlib.util
import json
import os
from pathlib import Path
import tempfile
from unittest.mock import patch
import unittest


ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("lto_compat_v050", ROOT / "scripts/lto_compat_v050.py")
LTO = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(LTO)


def member(name, payload):
    header = f"{name:<16}{0:<12}{0:<6}{0:<6}{100644:<8}{len(payload):<10}`\n".encode()
    return header + payload + (b"\n" if len(payload) % 2 else b"")


class ArchiveInspection(unittest.TestCase):
    def test_gnu_and_bsd_members(self):
        data = (b"!<arch>\n" + member("/", b"symbols") +
                member("//", b"longname/\n") +
                member("#1/12", b"__.SYMDEF\x00\x00\x00symbols") +
                member("object.o/", b"\x7fELFbody") +
                member("#1/6", b"file.oBC\xc0\xdebody") +
                member("object2.o/", b"\x64\x86native"))
        self.assertEqual([LTO.classify(value) for value in LTO.archive_members(data)],
                         ["native_object", "llvm_bitcode", "native_object"])

    def test_rejects_malformed_and_thin_archives(self):
        valid = b"!<arch>\n" + member("x.o/", b"BC\xc0\xde")
        for data in (b"!<thin>\n", valid[:-1], valid[:66] + b"??" + valid[68:],
                     valid[:56] + f"{-1:<10}".encode() + valid[66:],
                     b"!<arch>\n" + member("#1/0", b"BC\xc0\xde"),
                     b"!<arch>\n" + member("#1/-1", b"short"),
                     b"!<arch>\n" + member("#1/99", b"short")):
            with self.subTest(data=data), self.assertRaises(ValueError):
                list(LTO.archive_members(data))

    def test_toolchain_major_is_reported_conservatively(self):
        self.assertEqual(LTO.llvm_major("LLVM version: 23.1.8"), 23)
        self.assertEqual(LTO.llvm_major("Debian LLVM version 19.1.7"), 19)
        self.assertIsNone(LTO.llvm_major("unavailable"))

    def test_unversioned_opt_name_is_supported_on_alpine(self):
        with patch.dict(os.environ):
            os.environ.pop("KAKOI_LLVM_BIN", None)
            with patch.object(LTO.shutil, "which",
                              side_effect=lambda name: "/usr/bin/opt" if name == "opt" else None), \
                 patch.object(LTO, "tool_version", return_value="LLVM version: 19.1.7"):
                self.assertEqual(LTO.opt_tool(), "/usr/bin/opt")

    def test_opt_tool_selects_the_compilers_required_version(self):
        with tempfile.TemporaryDirectory() as directory:
            suffix = ".exe" if LTO.os.name == "nt" else ""
            for name in ("opt", "opt-19"):
                (Path(directory) / (name + suffix)).touch()
            with patch.dict(os.environ, {"KAKOI_LLVM_BIN": directory}), \
                 patch.object(LTO, "tool_version", side_effect=lambda command:
                              "LLVM version: 18.1.0" if Path(command[0]).stem == "opt"
                              else "LLVM version: 19.1.7"):
                self.assertEqual(LTO.opt_tool(), str(Path(directory) / ("opt-19" + suffix)))

    def test_retained_archive_audits_match_the_measured_runtime(self):
        evidence = ROOT / "docs/performance"
        default = json.loads((evidence / "v0.5.0-lto-gnu-x64.json").read_text())
        thin = json.loads((evidence / "v0.5.0-lto-thin-gnu-x64.json").read_text())
        performance = json.loads((evidence / "v0.5.0-candidate-1.json").read_text())
        thin_performance = json.loads((evidence / "v0.5.0-thin-1.json").read_text())
        self.assertEqual(default["runtime_sha256"], performance["runtime_sha256"])
        self.assertEqual(thin["runtime_sha256"], thin_performance["runtime_sha256"])
        self.assertNotEqual(thin["runtime_sha256"], default["runtime_sha256"])
        for report in (default, thin):
            self.assertEqual(report["target"], "x86_64-unknown-linux-gnu")
            self.assertEqual(report["members"], {
                "llvm_bitcode": 0, "native_object": 273, "other": 0,
            })
            self.assertEqual((report["rust_llvm_major"], report["kakoi_llvm_major"]), (19, 19))
            self.assertFalse(report["cross_module_lto_archive_prerequisite"])


if __name__ == "__main__":
    unittest.main()
