"""Behavioral tests for parallel candidate prerequisites."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import candidate_checks
sys.path.insert(0, str(ROOT / "proofs"))
import shard_audit


class ParallelChecks(unittest.TestCase):
    def test_each_check_starts_before_the_other_can_finish(self):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            commands = []
            for own, other in (("compiler.started", "proofs.started"),
                               ("proofs.started", "compiler.started")):
                code = (
                    "from pathlib import Path\n"
                    "import sys, time\n"
                    "own, other = map(Path, sys.argv[1:])\n"
                    "own.write_text('started')\n"
                    "for _ in range(100):\n"
                    "    if other.exists():\n"
                    "        print('overlapped')\n"
                    "        raise SystemExit(0)\n"
                    "    time.sleep(0.01)\n"
                    "raise SystemExit(9)\n"
                )
                commands.append(candidate_checks.Check(
                    work / f"{own}.log",
                    [sys.executable, "-c", code, str(work / own), str(work / other)],
                ))

            candidate_checks.run_parallel(commands)
            self.assertEqual(
                [(work / "compiler.started.log").read_text().strip(),
                 (work / "proofs.started.log").read_text().strip()],
                ["overlapped", "overlapped"],
            )

    def test_failure_preserves_the_failing_log(self):
        with tempfile.TemporaryDirectory() as tmp:
            log = Path(tmp) / "failed.log"
            check = candidate_checks.Check(
                log, [sys.executable, "-c", "print('diagnostic'); raise SystemExit(7)"])
            with self.assertRaisesRegex(candidate_checks.CheckFailure, "failed.log.*7"):
                candidate_checks.run_parallel([check])
            self.assertEqual(log.read_text().strip(), "diagnostic")


class ProofBuildDirectory(unittest.TestCase):
    def test_nonempty_reusable_directory_is_rejected_before_coq_runs(self):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            build = work / "proof-build"
            build.mkdir()
            (build / "sentinel").write_text("keep")
            tools = work / "bin"
            tools.mkdir()
            marker = work / "coqc-ran"
            fake = tools / "coqc"
            fake.write_text(f"#!/bin/sh\ntouch '{marker}'\nexit 91\n")
            fake.chmod(0o755)
            env = os.environ.copy()
            env["PATH"] = f"{tools}:{env['PATH']}"
            env["KAKOI_PROOF_BUILD_DIR"] = str(build)

            result = subprocess.run(
                ["sh", "proofs/check.sh"], cwd=ROOT, env=env,
                text=True, capture_output=True, timeout=10,
            )
            self.assertEqual(result.returncode, 2, result.stderr)
            self.assertIn("must be empty", result.stderr)
            self.assertFalse(marker.exists())
            self.assertEqual((build / "sentinel").read_text(), "keep")


class AssumptionShards(unittest.TestCase):
    def test_each_assumption_is_checked_once_across_balanced_shards(self):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            requires = ["Require Alpha.\n", "Require Beta.\n"]
            assumptions = [f"Print Assumptions Alpha.fact{i}.\n" for i in range(5)]

            names = shard_audit.write(work, requires, assumptions, 2)

            self.assertEqual(names, ["Audit1", "Audit2"])
            self.assertEqual(
                (work / "Audit1.v").read_text().splitlines(),
                ["Require Alpha.", "Require Beta.",
                 "Print Assumptions Alpha.fact0.",
                 "Print Assumptions Alpha.fact2.",
                 "Print Assumptions Alpha.fact4."],
            )
            self.assertEqual(
                (work / "Audit2.v").read_text().splitlines(),
                ["Require Alpha.", "Require Beta.",
                 "Print Assumptions Alpha.fact1.",
                 "Print Assumptions Alpha.fact3."],
            )


if __name__ == "__main__":
    unittest.main()
