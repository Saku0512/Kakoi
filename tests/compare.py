"""Compare the installed Rust checker and the audited Coq executable interface."""
from collections import Counter
from contextlib import redirect_stdout
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from diagnostic_cases import DIAGNOSTIC_CASES
from expanded_cases import expanded
from function_cases import EXECUTION, SHARED
from reservation_cases import SHARED as RESERVATION_SHARED
from scalar import diagnostics
from scalar_cases import CASES, Case
from v040_cases import CASES as V040_SHARED, NAMES as V040_NAMES
from v050_cases import MATCHING as V050_SHARED, BOUNDARIES as V050_BOUNDARIES, NAMES as V050_NAMES

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from candidate_checks import Check, CheckFailure, run_parallel
sys.path.insert(0, str(ROOT / "proofs"))
from source_input import emit_input, example

BASELINE = ROOT / "tests/coq-differences.json"

# Named executable obligations from the curated shared maps. Keep the original
# source and independent Rust expectations in their fixture modules.
# Each feature here is compared as a primary verdict/code/byte span, not as
# an execution trace; draw seeds and ranks do not affect either checker.
EXPANDED_NAMES = (
    "branches-positive", "branches-negative", "short-circuit-negative",
    "enumeration-positive", "loop-state-negative", "integer-sets-positive",
    "metadata-negative", "membership-positive", "clamp-positive",
    "clamp-negative", "bounce-positive", "guarded-draw-negative",
    "loop-diagnostics-negative", "integer-draw-negative",
    "boolean-draw-positive", "characters-positive", "utf8-bytes-negative",
    *(row.name for row in SHARED),
    *(row.name for row in RESERVATION_SHARED),
    *V040_NAMES,
    *V050_NAMES,
)


def expanded_inventory():
    rows = [*expanded(), *SHARED, *RESERVATION_SHARED, *V040_SHARED, *V050_SHARED]
    cases = {row.name: row for row in rows}
    if len(cases) != len(rows) or any(name not in cases for name in EXPANDED_NAMES):
        raise ValueError("missing or duplicate expanded shared fixture")
    return [cases[name] for name in EXPANDED_NAMES]


def fingerprint(rows):
    # A regression can also remove a previously matching case. Pin the whole
    # shared input and diagnostic contract, independently of known exceptions.
    data = sorted((r.name, r.clause, r.mode, r.extensions, r.source.hex(), r.verdict,
                   r.diagnostics, r.loop_rank) for r in rows)
    return hashlib.sha256(json.dumps(data, separators=(",", ":")).encode()).hexdigest()


def inventory():
    clock = example()
    if clock != (ROOT / "examples/clock.koi").read_bytes():
        raise ValueError("clock bytes differ from the specification")
    rows = [Case("clock", "Source and execution", clock, "accept", stdout=b"Saku 0\n", exit_status=0),
            *CASES, Case("depth-limit", "Conformance and limits",
                         b"fn main(){let a:string=" + b"!" * 64 + b"true;}", "limit",
                         ((None, "ResourceLimit", 87, 91),)), *DIAGNOSTIC_CASES,
            *V050_BOUNDARIES, *expanded_inventory()]
    if len({row.name for row in rows}) != len(rows):
        raise ValueError("duplicate fixture name")
    if any(row.mode not in ("executable", "fragment") or row.extensions for row in rows):
        raise ValueError("unmapped language profile")
    digest = fingerprint(rows)
    if digest != json.loads(BASELINE.read_text("utf-8"))["inventory_sha256"]:
        raise ValueError(f"review changes to shared fixture inventory (SHA-256 {digest})")
    return rows


def judgment(i, row):
    mode = "true" if row.mode == "fragment" else "false"
    profile = "Checking.allFeatures" if row.name.startswith("v050-") else "Checking.core"
    return f"summary {mode} {profile} input{i}"


def generate_prelude(path):
    with path.open("w", encoding="ascii") as stream, redirect_stdout(stream):
        print("""From Coq Require Import Ascii String List.
Require Import Verdicts Modules Checking.
Import ListNotations.
Open Scope string_scope.
Set Printing Width 10000.
Definition summary (fragment : bool) (profile : features) s :=
  match check03 (if fragment then Fragment else Executable) profile None s with
  | Ready _ => if fragment then "unexpected-executable" else "accept"
  | Refused d span => stableCode (cause d) ++ " " ++ positionText span
  | Incomplete c span _ _ => stableCode c ++ " " ++ positionText span
  | CheckedFragment => if fragment then "accept" else "unexpected-fragment"
  end.""")


def generate(rows, path, offset=0, shared_prelude=False):
    with path.open("w", encoding="ascii") as stream, redirect_stdout(stream):
        if shared_prelude:
            print("""From Coq Require Import Ascii String List.
Require Import SharedPrelude Checking.
Import ListNotations.
Open Scope string_scope.""")
        else:
            print("""From Coq Require Import Ascii String List.
Require Import Verdicts Modules Checking.
Import ListNotations.
Open Scope string_scope.
Set Printing Width 10000.
Definition summary (fragment : bool) (profile : features) s :=
  match check03 (if fragment then Fragment else Executable) profile None s with
  | Ready _ => if fragment then "unexpected-executable" else "accept"
  | Refused d span => stableCode (cause d) ++ " " ++ positionText span
  | Incomplete c span _ _ => stableCode c ++ " " ++ positionText span
  | CheckedFragment => if fragment then "accept" else "unexpected-fragment"
  end.""")
        for i, row in enumerate(rows, offset):
            emit_input(f"input{i}", row.source)
            print(f'Eval vm_compute in ("{i}:" ++ {judgment(i, row)}).')


def generate_obligations(rows, path, modules=("SharedCases",)):
    """Prove the pinned primary result for each newly shared obligation."""
    with path.open("w", encoding="ascii") as stream, redirect_stdout(stream):
        print("From Coq Require Import String.")
        print(f"Require Import SharedPrelude Checking {' '.join(modules)}.")
        print("Open Scope string_scope.")
        for i, row in enumerate(rows):
            if row.name not in EXPANDED_NAMES:
                continue
            if row.verdict == "accept":
                summary = "accept"
            else:
                _, code, start, end = row.diagnostics[0]
                summary = f"{code} [{start},{end})"
            name = row.name.replace("-", "_")
            print(f'Example expanded_{name} : {judgment(i, row)} = "{summary}".')
            print("Proof. vm_compute. reflexivity. Qed.")


def generate_obligation_cases(rows, path):
    """Emit only the input definitions referenced by expanded obligations."""
    with path.open("w", encoding="ascii") as stream, redirect_stdout(stream):
        print("""From Coq Require Import Ascii String List.
Require Import SharedPrelude.
Import ListNotations.
Open Scope string_scope.""")
        for i, row in enumerate(rows):
            if row.name in EXPANDED_NAMES:
                emit_input(f"input{i}", row.source)


def shared_case_shards(rows, count):
    """Return contiguous, balanced shards with their global row offsets."""
    count = min(count, len(rows))
    width, extra = divmod(len(rows), count)
    result = []
    offset = 0
    for index in range(count):
        size = width + (index < extra)
        result.append((offset, rows[offset:offset + size]))
        offset += size
    return result


def compile_shared_cases(scratch, modules, env=None):
    """Compile independent case shards together and return ordered output."""
    checks = [Check(scratch / f"{module}.log",
                    ["coqc", "-q", f"{module}.v"], env=env, cwd=scratch)
              for module in modules]
    try:
        run_parallel(checks)
    except CheckFailure as failure:
        sys.stderr.write(failure.check.log.read_text(encoding="utf-8", errors="replace"))
        raise
    return "".join((scratch / f"{module}.log").read_text() for module in modules)


def check_generated_modules(scratch, case_modules, env=None):
    """Kernel-check generated modules after the audited dependencies passed."""
    modules = ["SharedPrelude", *case_modules,
               "SharedObligationCases", "SharedObligations"]
    command = ["coqchk", "-silent"]
    for module in modules:
        command.extend(("-norec", module))
    subprocess.run(command, cwd=scratch, env=env, check=True, timeout=300)


def record(verdict, code=None, start=None, end=None):
    return [verdict, code, start, end]


def parse_coq(text, rows):
    answers = []
    pattern = r'\s*= "(\d+):(accept|[A-Z][A-Za-z0-9]* \[\d+,\d+\))"\s*: string'
    for line in re.split(r'(?<=: string)\s*\n', text.strip()):
        match = re.fullmatch(pattern, line)
        if not match or int(match[1]) != len(answers) or len(answers) >= len(rows):
            raise ValueError(f"unexpected Coq result {line!r}")
        if match[2] == "accept":
            answers.append(record("accept"))
        else:
            code, start, end = re.fullmatch(r'(\w+) \[(\d+),(\d+)\)', match[2]).groups()
            if not 0 <= int(start) <= int(end) <= len(rows[len(answers)].source):
                raise ValueError("Coq span outside input")
            status = {"ResourceLimit": "limit", "UnsupportedExtension": "unsupported"}
            answers.append(record(status.get(code, "reject"), code, int(start), int(end)))
    if len(answers) != len(rows):
        raise ValueError("incomplete Coq output")
    return answers


def rust(row, directory):
    path = directory / "input.koi"
    path.write_bytes(row.source)
    flags = ["--declarations"] if row.mode == "fragment" else []
    p = subprocess.run(["kakoi", "check", *flags, path.name, "--diagnostic-format=json"],
                       cwd=directory, capture_output=True, timeout=30)
    if p.stdout or p.returncode not in (0, 1, 3, 4):
        raise ValueError(f"{row.name}: checker failed {p!r}")
    if p.returncode == 0:
        if p.stderr:
            raise ValueError(f"{row.name}: unexpected diagnostics")
        return record("accept"), ()
    records = diagnostics(p.stderr, path.name, len(row.source), row.loop_rank)
    return record({1: "reject", 3: "unsupported", 4: "limit"}[p.returncode],
                  *records[0][1:]), records


def classify(r, c):
    if "limit" in (r[0], c[0]):
        return "limit"
    if "unsupported" in (r[0], c[0]):
        return "unsupported"
    if r[0] != c[0]:
        return "verdict"
    if r[1] != c[1]:
        return "code"
    if r[2:] != c[2:]:
        return "span"
    return "match"


def result(row, decision, records, coq):
    return {
        "mode": row.mode, "clause": row.clause, "bytes_hex": row.source.hex(),
        "expected": [row.verdict, row.diagnostics],
        "expected_loop_rank": row.loop_rank,
        "rust": decision, "rust_diagnostics": records, "coq": coq,
        "rust_expected": (decision[0], records) == (row.verdict, row.diagnostics),
        "comparison": classify(decision, coq),
    }


def report(rows, cases):
    counts = dict(Counter(r["comparison"] for r in cases.values()))
    return {"modes": sorted({r.mode for r in rows}), "extensions": ["v0.5.0"],
            "inventory_sha256": fingerprint(rows),
            "execution_only": [r.name for r in EXECUTION],
            "unproved": ["Rust compiler", "LLVM lowering", "runtime", "installed binaries"],
            "counts": counts, "cases": cases}


def expected_report():
    """Reconstruct the exact allowed report without running either checker."""
    rows = inventory()
    known = json.loads(BASELINE.read_text("utf-8"))["differences"]
    cases = {}
    for row in rows:
        primary = row.diagnostics[0][1:] if row.diagnostics else ()
        decision = record(row.verdict, *primary)
        coq = decision
        if row.name in known:
            clause, digest, rust_record, coq = known.pop(row.name)
            if (clause != row.clause or digest != hashlib.sha256(row.source).hexdigest()
                    or rust_record != decision
                    or (row.name.startswith("v050-") and row.verdict == "reject"
                        and classify(decision, coq) not in ("code", "verdict"))
                    or (not row.name.startswith("v050-") or row.verdict != "reject")
                        and (row.verdict not in ("limit", "unsupported", "accept")
                             or classify(decision, coq) !=
                                ("unsupported" if row.verdict == "accept" else row.verdict))):
                raise ValueError(f"invalid baseline difference for {row.name}")
        elif row.verdict in ("limit", "unsupported"):
            raise ValueError(f"missing baseline for {row.name}")
        cases[row.name] = result(row, decision, row.diagnostics, coq)
    if known:
        raise ValueError(f"unknown baseline fixtures {sorted(known)}")
    return report(rows, cases)


def verify_report(actual):
    expected = expected_report()
    if json.dumps(actual, sort_keys=True) != json.dumps(expected, sort_keys=True):
        cases = actual.get("cases", {})
        changes = [name for name in sorted(set(expected["cases"]) | set(cases))
                   if json.dumps(cases.get(name), sort_keys=True) !=
                   json.dumps(expected["cases"].get(name), sort_keys=True)]
        primary = {name: {"rust": cases.get(name, {}).get("rust"),
                          "coq": cases.get(name, {}).get("coq"),
                          "expected_coq": expected["cases"].get(name, {}).get("coq")}
                   for name in changes}
        raise ValueError(f"unexpected comparison counts {actual.get('counts')}; "
                         f"changed primary results {primary}")


def write_report(path, data):
    with path.open("x", encoding="utf-8") as stream:
        json.dump(data, stream, indent=2)
        stream.write("\n")


def main(scratch, output):
    rows = inventory()
    jobs = int(os.environ.get("KAKOI_PROOF_JOBS", "1"))
    if jobs not in range(1, 5):
        raise ValueError("KAKOI_PROOF_JOBS must be 1, 2, 3 or 4")
    generate_prelude(scratch / "SharedPrelude.v")
    subprocess.run(["coqc", "-q", "SharedPrelude.v"], cwd=scratch,
                   check=True, timeout=300)
    shards = shared_case_shards(rows, jobs)
    modules = ["SharedCases" if len(shards) == 1 else f"SharedCases{i + 1}"
               for i in range(len(shards))]
    for module, (offset, shard) in zip(modules, shards):
        generate(shard, scratch / f"{module}.v", offset, shared_prelude=True)
    answers = parse_coq(compile_shared_cases(scratch, modules), rows)
    with tempfile.TemporaryDirectory() as tmp:
        cases = {row.name: result(row, *rust(row, Path(tmp)), answer)
                 for row, answer in zip(rows, answers)}
    actual = report(rows, cases)
    write_report(output, actual)
    print("Rust / Coq:", actual["counts"])
    verify_report(actual)
    generate_obligation_cases(rows, scratch / "SharedObligationCases.v")
    subprocess.run(["coqc", "-q", "SharedObligationCases.v"], cwd=scratch,
                   check=True, timeout=300)
    generate_obligations(rows, scratch / "SharedObligations.v",
                         ("SharedObligationCases",))
    subprocess.run(["coqc", "-q", "SharedObligations.v"], cwd=scratch,
                   check=True, timeout=300)
    check_generated_modules(scratch, modules)
    print(f"Passed {len(EXPANDED_NAMES)} expanded Coq case proofs and coqchk.")


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))
