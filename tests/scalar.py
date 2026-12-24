"""Exercise independent specification judgments through the installed CLI."""
from dataclasses import asdict
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from expanded_cases import PROBES, expanded
from scalar_cases import CASES, UNTESTED
from function_cases import EXECUTION, SHARED


# Pin the whole executable inventory separately from the shared checker corpus.
# A deleted case must fail before it can disappear from the success count.
INVENTORY_SHA256 = "80020cb5ed5991843b70e3c78ccff41b393056be2e6120ae7646a02cdc44406b"


FUNCTIONS = [c for c in SHARED if c.mode == "executable"] + list(EXECUTION)


def inventory():
    cases = [*CASES, *expanded(), *PROBES, *FUNCTIONS]
    if len({case.name for case in cases}) != len(cases):
        raise ValueError("duplicate scalar case name")
    rows = [asdict(c) for c in sorted(cases, key=lambda c: c.name)]
    raw = json.dumps([rows, UNTESTED], default=bytes.hex, sort_keys=True, separators=(",", ":"))
    digest = hashlib.sha256(raw.encode()).hexdigest()
    if digest != INVENTORY_SHA256:
        raise ValueError(f"review executable fixture inventory (SHA-256 {digest})")
    return cases


def diagnostics(raw, filename, size, loop_rank=None):
    """Validate JSON Lines framing and v1 source records before comparing them."""
    if not raw.endswith(b"\n"):
        raise ValueError("missing line terminator")

    def bounds(span):
        start, end = span["start"], span["end"]
        if type(start) is not int or type(end) is not int or not 0 <= start <= end <= size:
            raise ValueError("invalid byte span")
        return start, end

    records = []
    for line in raw[:-1].split(b"\n"):
        d = json.loads(line.decode("utf-8"))
        if (type(d["version"]) is not int or d["version"] != 1 or d["severity"] != "error"
                or d["file"] != filename or not isinstance(d["message"], str) or not d["message"]
                or not isinstance(d["code"], str) or not isinstance(d["related"], list)
                or (d["phase"] is not None and type(d["phase"]) is not int)):
            raise ValueError("invalid v1 record")
        for note in d["related"]:
            bounds(note["span"])
            if not isinstance(note["message"], str):
                raise ValueError("invalid related message")
        if not records and loop_rank is not None:
            expected = {"span": d["span"], "message": f"zero-based loop ranks {list(loop_rank)}"}
            if d["related"] != [expected]:
                raise ValueError(f"expected primary loop note {expected!r}")
        if d["evidence"] is not None:
            for key in ("destination", "expected", "actual"):
                if not isinstance(d["evidence"][key], str):
                    raise ValueError("invalid evidence")
        records.append((d["phase"], d["code"], *bounds(d["span"])))
    return tuple(records)


def verify(case, path):
    # A deterministic empty stream also catches unexpected draws in pure cases.
    if case.seed is not None and case.ranks is not None:
        return "fixture", "ambiguous draw configuration"
    env = dict(os.environ, KAKOI_TEST_RANKS=case.ranks or "")
    flags = [] if case.seed is None else ["--seed", str(case.seed)]

    def run(*args):
        return subprocess.run(["kakoi", *args], cwd=path.parent, env=env,
                              capture_output=True, timeout=30)

    if (case.mode, case.extensions) != ("executable", ()):
        return "fixture", "unexpected mode or extensions"
    path.write_bytes(case.source)
    result = run("check", path.name, "--diagnostic-format=json")
    if result.stdout:
        return "driver", f"check wrote {result.stdout!r}"
    if case.verdict == "accept":
        if result.returncode or result.stderr:
            return "compiler", f"expected acceptance, got {result.returncode} {result.stderr!r}"
        if case.diagnostics or case.stdout is None or case.exit_status is None:
            return "fixture", "missing execution expectation or unexpected diagnostic"
        modes = [("interpreter", ["--interpret"]), ("native", [])]
        if case in FUNCTIONS:
            modes[1:] = [(f"native -O{i}", [f"-O{i}"]) for i in range(4)]
        for backend, mode in modes:
            result = run("run", path.name, *mode, *flags)
            got = (result.returncode, result.stdout, result.stderr)
            expected = (case.exit_status, case.stdout, b"")
            if got != expected:
                return backend, f"expected {expected!r}, got {got!r}"
    else:
        status = {"reject": 1, "unsupported": 3, "limit": 4}[case.verdict]
        if result.returncode != status:
            return "compiler", f"expected status {status}, got {result.returncode} {result.stderr!r}"
        if not case.diagnostics or case.stdout is not None or case.exit_status is not None:
            return "fixture", "missing diagnostics or unexpected execution expectation"
        try:
            got = diagnostics(result.stderr, path.name, len(case.source), case.loop_rank)
        except (ValueError, KeyError, TypeError) as exc:
            return "driver", f"invalid diagnostics ({exc}): {result.stderr!r}"
        if got != case.diagnostics:
            return "compiler", f"expected {case.diagnostics!r}, got {got!r}"
    return None


def main():
    spec = (Path(__file__).resolve().parents[1] / "docs/language-specification.md").read_text("utf-8")
    headings = {line.lstrip("# ") for line in spec.splitlines() if line.startswith("##")}
    passed = unsupported = limits = failures = 0
    with tempfile.TemporaryDirectory() as tmp:
        for case in inventory():
            label = f"{case.clause} / {case.name}"
            if case.clause not in headings:
                sys.exit(f"Unknown specification clause in {label}")
            failure = verify(case, Path(tmp) / f"{case.name}.koi")
            if failure:
                failures += 1
                cause, reason = failure
                print(f"DISAGREEMENT [{cause}] {label}: {reason}, source={case.source!r}, "
                      f"seed={case.seed!r}, ranks={case.ranks!r}")
            elif case.verdict == "limit":
                limits += 1
                print(f"LIMIT {label} ({case.diagnostics[0][1]})")
            elif case.verdict == "unsupported":
                unsupported += 1
                print(f"UNSUPPORTED {label} ({case.diagnostics[0][1]})")
            else:
                passed += 1
                print(f"PASS {label} ({case.verdict})")
    for row in EXECUTION:
        print(f"EXECUTION ONLY {row.name} (outside shared Coq comparisons)")
    for clause, obligation in UNTESTED:
        if clause not in headings:
            sys.exit(f"Unknown specification clause {clause}")
        print(f"UNTESTED {clause} / {obligation}")
    print(f"Kakoi v0.3.0 executable, extensions none: {passed} passed, "
          f"{unsupported} unsupported, {limits} limit, {len(UNTESTED)} untested, {failures} disagreements")
    return int(bool(failures))


if __name__ == "__main__":
    sys.exit(main())
