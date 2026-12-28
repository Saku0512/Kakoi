#!/usr/bin/env python3
"""Run independent candidate prerequisites concurrently."""
from dataclasses import dataclass
import os
from pathlib import Path
import subprocess
import sys
import time
from typing import Mapping, Sequence


@dataclass(frozen=True)
class Check:
    log: Path
    command: Sequence[str]
    env: Mapping[str, str] | None = None


class CheckFailure(RuntimeError):
    def __init__(self, check: Check, returncode: int):
        super().__init__(f"{check.log.name} failed with exit status {returncode}")
        self.check = check
        self.returncode = returncode


def run_parallel(checks: Sequence[Check]) -> None:
    running: list[tuple[Check, subprocess.Popen[bytes], object]] = []
    try:
        for check in checks:
            stream = check.log.open("xb")
            try:
                process = subprocess.Popen(
                    list(check.command), stdout=stream, stderr=subprocess.STDOUT,
                    env=check.env,
                )
            except BaseException:
                stream.close()
                raise
            running.append((check, process, stream))

        pending = list(running)
        while pending:
            for entry in tuple(pending):
                check, process, _ = entry
                returncode = process.poll()
                if returncode is None:
                    continue
                pending.remove(entry)
                if returncode != 0:
                    for _, sibling, _ in pending:
                        sibling.terminate()
                    for _, sibling, _ in pending:
                        sibling.wait()
                    raise CheckFailure(check, returncode)
            if pending:
                time.sleep(0.01)
    finally:
        for _, process, stream in running:
            if process.poll() is None:
                process.terminate()
                process.wait()
            stream.close()


def main(argv: Sequence[str]) -> int:
    if len(argv) != 4:
        print("Usage: candidate_checks.py OUTPUT_DIRECTORY INSTALLED_PREFIX PROOF_BUILD_DIRECTORY",
              file=sys.stderr)
        return 2
    output, installed, proof_build = map(Path, argv[1:])
    proof_env = os.environ.copy()
    proof_env["KAKOI_PROOF_BUILD_DIR"] = str(proof_build)
    checks = [
        Check(output / "compiler.log",
              ["sh", "scripts/check.sh", "--keep-install", str(installed)]),
        Check(output / "proofs.log", ["sh", "proofs/check.sh"], proof_env),
    ]
    try:
        run_parallel(checks)
    except CheckFailure as failure:
        sys.stderr.write(failure.check.log.read_text(encoding="utf-8", errors="replace"))
        print(failure, file=sys.stderr)
        return failure.returncode or 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
