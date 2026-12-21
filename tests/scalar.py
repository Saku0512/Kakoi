"""Exercise independent specification judgments through the installed CLI."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from scalar_cases import CASES, UNTESTED


def verify(case, path):
    def run(*args):
        return subprocess.run(["kakoi", *args], cwd=path.parent, capture_output=True, timeout=30)

    if (case.mode, case.extensions) != ("executable", ()):
        return "fixture", "unexpected mode or extensions"
    path.write_bytes(case.source)
    result = run("check", path.name, "--diagnostic-format=json")
    if result.stdout:
        return "driver", f"check wrote {result.stdout!r}"
    if case.verdict == "accept":
        if result.returncode or result.stderr:
            return "compiler", f"expected acceptance, got {result.returncode} {result.stderr!r}"
        if case.code or case.span or case.stdout is None or case.exit_status is None:
            return "fixture", "missing execution expectation or unexpected diagnostic"
        for backend, mode in [("interpreter", ["--interpret"]), ("native", [])]:
            result = run("run", path.name, *mode)
            got = (result.returncode, result.stdout, result.stderr)
            expected = (case.exit_status, case.stdout, b"")
            if got != expected:
                return backend, f"expected {expected!r}, got {got!r}"
    else:
        status = {"reject": 1, "unsupported": 3}[case.verdict]
        if result.returncode != status:
            return "compiler", f"expected status {status}, got {result.returncode} {result.stderr!r}"
        try:
            primary = [json.loads(line) for line in result.stderr.split(b"\n") if line][0]
            got = (primary["code"], (primary["span"]["start"], primary["span"]["end"]))
        except (ValueError, KeyError, IndexError, TypeError):
            return "driver", f"invalid diagnostics {result.stderr!r}"
        if got != (case.code, case.span):
            return "compiler", f"expected {(case.code, case.span)!r}, got {got!r}"
    return None


def main():
    spec = (Path(__file__).resolve().parents[1] / "docs/language-specification.md").read_text("utf-8")
    headings = {line.lstrip("# ") for line in spec.splitlines() if line.startswith("##")}
    if len({case.name for case in CASES}) != len(CASES):
        sys.exit("Duplicate scalar case name")
    passed = unsupported = failures = 0
    with tempfile.TemporaryDirectory() as tmp:
        for case in CASES:
            label = f"{case.clause} / {case.name}"
            if case.clause not in headings:
                sys.exit(f"Unknown specification clause in {label}")
            failure = verify(case, Path(tmp) / f"{case.name}.koi")
            if failure:
                failures += 1
                cause, reason = failure
                print(f"DISAGREEMENT [{cause}] {label}: {reason}, source={case.source!r}")
            elif case.verdict == "unsupported":
                unsupported += 1
                print(f"UNSUPPORTED {label} ({case.code})")
            else:
                passed += 1
                print(f"PASS {label} ({case.verdict})")
    for clause, obligation in UNTESTED:
        if clause not in headings:
            sys.exit(f"Unknown specification clause {clause}")
        print(f"UNTESTED {clause} / {obligation}")
    print(f"Kakoi v0.3.0 executable, extensions none: {passed} passed, "
          f"{unsupported} unsupported, {len(UNTESTED)} untested, {failures} disagreements")
    return int(bool(failures))


if __name__ == "__main__":
    sys.exit(main())
