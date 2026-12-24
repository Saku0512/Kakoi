"""Run from an empty working directory with only the relocated installation.

This fixture is copied outside the checkout. It deliberately uses only the
standard library and the installed binaries, runtime and examples.
"""
import json
import os
from pathlib import Path
import subprocess
import sys


def require(condition, detail):
    if not condition:
        raise RuntimeError(detail)


def check_diagnostic(diagnostic, source):
    record = json.loads(diagnostic.stderr.decode("utf-8"))
    require(not diagnostic.stdout and diagnostic.stderr.endswith(b"\n")
            and diagnostic.stderr.count(b"\n") == 1 and isinstance(record, dict)
            and record.get("version") == 1 and record.get("severity") == "error"
            and record.get("code") == "ConstraintViolation" and record.get("file") == str(source),
            diagnostic)


def exercise(prefix, target):
    suffix = ".exe" if os.name == "nt" else ""
    driver = prefix / "bin" / ("kakoi" + suffix)
    compiler = prefix / "bin" / ("kakoic" + suffix)
    env = os.environ.copy()
    for key in ("KAKOI_RUNTIME", "KAKOI_TEST_RANKS", "CARGO_TARGET_DIR", "GITHUB_WORKSPACE"):
        env.pop(key, None)

    def run(*args, status=0):
        print(json.dumps({"argv": list(map(str, args)), "expected_exit": status}), flush=True)
        result = subprocess.run(args, env=env, capture_output=True, timeout=90)
        require(result.returncode == status, result)
        return result

    for command in (driver, compiler):
        require(f"| {target} |".encode() in run(command, "--version").stdout, command)
        require(f"Usage: {command.stem} ".encode() in run(command, "--help").stdout, command)
    require(b"Native link check passed" in run(driver, "doctor").stdout, "doctor failed")

    clock = prefix / "examples/clock.koi"
    battle = prefix / "examples/battle.koi"
    total = prefix / "examples/sum.koi"
    functions = prefix / "examples/functions.koi"
    invalid = Path.cwd() / "範囲 error.koi"
    invalid.write_bytes(b"fn main(){let x:int[0..1]=2;}")
    failure = Path.cwd() / "実行 error.koi"
    failure.write_bytes(b'fn main(){print(?int[0..255]);print("partial",6/?int[0..1],?bool);}')
    for src in (clock, battle, total, functions, invalid, failure):
        print(json.dumps({"file": src.name, "source": src.read_text("utf-8")}), flush=True)
    for src in (clock, battle, total, functions, failure):
        run(driver, "check", src)
    diagnostic = run(driver, "check", invalid, "--diagnostic-format=json", status=1)
    check_diagnostic(diagnostic, invalid)
    replay = (b"Turn 1 damage 4 HP 21\nTurn 2 damage 6 HP 15\nTurn 3 damage 5 HP 10\n"
              b"Turn 4 damage 2 HP 8\nTurn 5 damage 1 HP 7\nSurvived\n")
    for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
        if mode != "--interpret":
            output = Path.cwd() / ("時計 " + mode + suffix)
            run(driver, "build", clock, mode, "-o", output)
            built = run(output)
            require(built.stdout == b"Saku 0\n" and not built.stderr, built)
        for src, seed, expected in ((clock, (), b"Saku 0\n"), (battle, ("--seed", "2026"), replay),
                                    (total, (), b"8385\n"), (functions, (), b"120 23 7 42\n")):
            result = run(driver, "run", src, mode, *seed)
            require(result.stdout == expected and not result.stderr, result)
        error = run(driver, "run", invalid, mode, "--diagnostic-format=json", status=1)
        require(not error.stdout and error.stderr == diagnostic.stderr, error)
        failed = run(driver, "run", failure, mode, "--seed", "1", status=1)
        require(failed.stdout == b"193\n" and b"ZeroDivisor" in failed.stderr, failed)
        if mode == "--interpret":
            reference = failed.stderr
        else:
            require(failed.stderr == reference, failed)


if __name__ == "__main__":
    exercise(Path(sys.argv[1]), sys.argv[2])
