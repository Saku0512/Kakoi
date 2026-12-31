"""Scanner inventory, fixture control, and separate impact-review tests."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import scan_sboms as sca


def report(purl=sca.FIXTURE_PURL):
    return {"matches": [{"vulnerability": {"id": "GHSA-c38w-74pg-36hr", "severity": "Medium"},
                         "artifact": {"purl": purl}}]}


class SCA(unittest.TestCase):
    def test_fixture_detection_and_target_inventory(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source, output = root / "sboms", root / "results"
            source.mkdir()
            target = source / "target.sbom.spdx.json"
            target.write_text("{}", encoding="utf-8")

            def command(*args):
                if args[1:4] == ("version", "-o", "json"):
                    return json.dumps({"version": "0.124.0"})
                if args[1:3] == ("db", "update"):
                    return ""
                if args[1:4] == ("db", "status", "-o"):
                    return json.dumps({"valid": True, "schemaVersion": "v6.test"})
                raise AssertionError(args)

            first = report()
            second = report("pkg:cargo/example@1.0.0")
            with patch.object(sca, "command", side_effect=command), \
                    patch.object(sca, "scan", side_effect=[(first, sca.findings(first, {})),
                                                           (second, sca.findings(second, {}))]):
                sca.run("grype", source, output, 1)
            result = json.loads((output / "index.json").read_text())
            self.assertEqual(result["scanner"]["version"], "0.124.0")
            self.assertEqual(result["database"]["schemaVersion"], "v6.test")
            self.assertEqual(result["documents"][0]["path"], target.name)
            self.assertIsNone(result["documents"][0]["findings"][0]["impact_status"])
            with patch.object(sca, "command", side_effect=command), \
                    patch.object(sca, "scan", return_value=({"matches": []}, [])):
                with self.assertRaisesRegex(ValueError, "Cargo PURL was not detected"):
                    sca.run("grype", source, output, 1)
            with self.assertRaisesRegex(ValueError, "expected 2 regular SPDX"):
                sca.run("grype", source, output, 2)
            sealed = source / "sbom.spdx.json"
            sealed.write_text("{}", encoding="utf-8")
            self.assertEqual(sca.sbom_paths(source), [sealed, target])

    def test_impact_states_require_independent_evidence(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "vex.json"
            base = {"id": "GHSA-c38w-74pg-36hr", "purl": sca.FIXTURE_PURL,
                    "sbom_sha256": "a" * 64,
                    "justification": "Reviewed call path and affected code",
                    "evidence": ["https://example.org/review/1"], "reviewed_at": "2026-12-31"}
            for status in ("affected", "not affected", "under investigation"):
                path.write_text(json.dumps({"schema": 1, "statements": [{**base, "status": status}]}))
                reviews = sca.vex_statements(path)
                self.assertEqual(sca.findings(report(), reviews, "a" * 64)[0]["impact_status"], status)
                self.assertIsNone(sca.findings(report(), reviews, "b" * 64)[0]["impact_status"])
            path.write_text(json.dumps({"schema": 1, "statements": [{**base, "status": status,
                                                                       "evidence": []}]}))
            with self.assertRaisesRegex(ValueError, "requires a reason and HTTPS evidence"):
                sca.vex_statements(path)

    def test_cli_retains_failure_record_for_missing_scanner(self):
        with tempfile.TemporaryDirectory() as directory:
            result = subprocess.run([sys.executable, str(ROOT / "scripts/scan_sboms.py"),
                                     str(ROOT / "tests/fixtures"), directory, "--count", "1",
                                     "--grype", str(ROOT / "tests/fixtures/absent-grype")],
                                    capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("SBOM scan failed", result.stderr)
            self.assertTrue((Path(directory) / "failure.json").is_file())


if __name__ == "__main__":
    unittest.main()
