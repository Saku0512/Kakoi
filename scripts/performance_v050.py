"""Reproducible execution baselines; never a shared-runner timing gate.

Example: python3 scripts/performance_v050.py --compiler PATH/to/kakoi
         --runtime PATH/to/libkakoi_runtime.a --revision 5c37cd5e... \
         --out docs/performance/v0.4.0-linux.json
"""
import argparse
from fractions import Fraction
import hashlib
import json
import os
from pathlib import Path
import platform
import statistics
import struct
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
MEASURE_HELPER = None


def replay(seed):
    """Independent Python implementation of the specified SplitMix64 bytes."""
    mask = (1 << 64) - 1
    while True:
        seed = (seed + 0x9E3779B97F4A7C15) & mask
        word = seed
        word = ((word ^ (word >> 30)) * 0xBF58476D1CE4E5B9) & mask
        word = ((word ^ (word >> 27)) * 0x94D049BB133111EB) & mask
        word ^= word >> 31
        for byte in word.to_bytes(8, "little"):
            yield byte


def seeded_dice(seed, count):
    return sum(rank + 1 for rank in seeded_ranks(seed, count))


def seeded_ranks(seed, count):
    stream = replay(seed)
    ranks = []
    for _ in range(count):
        rank = next(stream) & 7
        while rank >= 6:
            rank = next(stream) & 7
        ranks.append(rank)
    return ranks


def workloads(scale, seed):
    # Rank zero selects the old baseline's initial value, but each draw has
    # multiple possible results. The compiler cannot know the run-time input.
    rank_input = "0"
    bounded = 3
    unbounded = 7
    branch = 1
    called = 1
    floating = 1.0
    rational = Fraction(3)
    for i in range(1, scale + 1):
        bounded = (bounded * 1664525 + 1013904223) % 1000001
        unbounded = unbounded * 3 + 1
        branch += i if i % 2 == 0 else -i
        called = (called * 3 + 1) % 1000000007
        floating = floating * 1.0001 + 0.5
        rational = (rational + 1) / 2
    prefix = f"int[1..{scale}]"
    yield "bounded-policy", (
        "type N is int[0..1000000]=>wrap;"
        f"fn main(){{let mut x:int=?int[3..8];for(i in {prefix}){{x=base(N(x*1664525+1013904223));}}print(x);}}",
        f"{bounded}\n".encode(), "exact-integer", rank_input,
    )
    yield "unbounded-integer", (
        f"fn main(){{let mut x:int=?int[7..12];for(i in {prefix}){{x=x*3+1;}}print(x%1000000007);}}",
        f"{unbounded % 1000000007}\n".encode(), "exact-integer", rank_input,
    )
    yield "rational", (
        f"fn main(){{let mut x:rational=rational(?int[3..8]);for(i in {prefix}){{x=(x+rational(1))/rational(2);}}print(x);}}",
        (f"{rational.numerator}/{rational.denominator}\n" if rational.denominator != 1 else f"{rational.numerator}\n").encode(), "exact-rational", rank_input,
    )
    yield "binary64", (
        f"fn main(){{let mut x:float=1.0;if(?bool){{x=2.0;}}for(i in {prefix}){{x=x*1.0001+0.5;}}print(x);}}",
        floating, "binary64-roundtrip", rank_input,
    )
    yield "branches", (
        f"fn main(){{let mut x:int=?int[1..6];for(i in {prefix}){{if(i%2==0){{x+=i;}}else{{x-=i;}}}}print(x);}}",
        f"{branch}\n".encode(), "exact-integer", rank_input,
    )
    yield "calls", (
        "fn step(x:int)->int{return x*3+1;}"
        f"fn main(){{let mut x:int=?int[1..6];for(i in {prefix}){{x=step(x)%1000000007;}}print(x);}}",
        f"{called}\n".encode(), "exact-integer", rank_input,
    )
    yield "array-update", (
        f"fn main(){{let mut a:array<int>=[1,?int[2..7],3];for(i in {prefix}){{a[1]+=1;}}print(a[1]);}}",
        f"{scale + 2}\n".encode(), "exact-integer", rank_input,
    )
    yield "record-update", (
        "type Cell is struct{value:int;};"
        f"fn main(){{let mut c:Cell={{value:?int[1..6]}};for(i in {prefix}){{c.value+=1;}}print(c.value);}}",
        f"{scale + 1}\n".encode(), "exact-integer", rank_input,
    )
    yield "text-membership", (
        "fn word()->string{return \"hello\";}"
        f"fn main(){{let mut s:string=word();if(?bool){{s=\"world\";}}let mut n:int=0;for(i in {prefix}){{if(s in string[prefix:\"he\"]){{n+=1;}}}}print(n);}}",
        f"{scale}\n".encode(), "exact-integer", rank_input,
    )
    yield "seeded-draws", (
        f"fn main(){{let mut n:int=0;for(i in {prefix}){{n+=?int[1..6];}}print(n);}}",
        f"{seeded_dice(seed, scale)}\n".encode(), "exact-integer",
        ",".join(map(str, seeded_ranks(seed, scale))),
    )


def check_output(actual, expected, oracle):
    if oracle == "binary64-roundtrip":
        try:
            parsed = float(actual.decode().strip())
        except (ValueError, UnicodeError) as error:
            raise AssertionError(f"invalid binary64 output {actual!r}") from error
        if struct.pack("!d", parsed) != struct.pack("!d", expected):
            raise AssertionError(f"binary64 result {actual!r} differs from Python {expected!r}")
    elif actual != expected:
        raise AssertionError(f"result {actual[:100]!r} differs from independent oracle {expected[:100]!r}")


def run(command, env, expected, oracle, peak=False):
    # The small helper spawns the measured process, avoiding the large peak
    # inherited from Python's oracle allocations even with posix_spawn.
    with tempfile.TemporaryDirectory() as directory:
        stdout, stderr, metrics = (Path(directory) / name for name in ("out", "err", "metrics"))
        process = subprocess.run([MEASURE_HELPER, stdout, stderr, metrics, *command], env=env,
                                 capture_output=True, timeout=180, check=False)
        if not metrics.exists():
            raise RuntimeError(f"measurement helper failed: {process.stderr[:500]!r}")
        output, errors = stdout.read_bytes(), stderr.read_bytes()
        if process.returncode or errors:
            raise RuntimeError(f"{command}: exit {process.returncode}: {errors[:500]!r}")
        check_output(output, expected, oracle)
        sample = json.loads(metrics.read_text())
        if not peak:
            sample["peak_rss_kib"] = None
        return sample


def version(*argv):
    return subprocess.check_output(argv, text=True).splitlines()[0]


def main():
    global MEASURE_HELPER
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", type=Path, required=True)
    parser.add_argument("--runtime", type=Path, required=True)
    parser.add_argument("--revision", required=True, help="full immutable compiler/runtime Git commit")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--scale", type=int, default=1000)
    parser.add_argument("--repeats", type=int, default=5)
    parser.add_argument("--seed", type=int, default=2025)
    args = parser.parse_args()
    if args.scale < 1 or args.repeats < 2 or args.repeats > 30 or not 0 <= args.seed < 2**64:
        parser.error("scale must be positive; repeats 2..30; seed u64")
    compiler, runtime = args.compiler.resolve(strict=True), args.runtime.resolve(strict=True)
    env = {**os.environ, "KAKOI_RUNTIME": str(runtime)}
    env.pop("KAKOI_TEST_RANKS", None)
    cpu = next((line.split(":", 1)[1].strip() for line in Path("/proc/cpuinfo").read_text().splitlines()
                if line.startswith("model name")), "unknown") if Path("/proc/cpuinfo").exists() else "unknown"
    report = {
        "schema": 1,
        "revision": args.revision,
        "compiler_sha256": hashlib.sha256(compiler.read_bytes()).hexdigest(),
        "runtime_sha256": hashlib.sha256(runtime.read_bytes()).hexdigest(),
        "environment": {"uname": platform.uname()._asdict(), "cpu": cpu, "libc": platform.libc_ver(),
                        "compiler": version(str(compiler), "--version"), "python": platform.python_version(),
                        "cc": version("cc", "--version"), "rustc": version("rustc", "--version"),
                        "opt": version("opt-19", "--version"), "llc": version("llc-19", "--version")},
        "method": {"scale": args.scale, "seed": args.seed, "repeats": args.repeats,
                   "levels": ["O0", "O1", "O2", "O3"], "warmups": 1,
                   "wall_unit": "ms", "rss_unit": "KiB", "allocation_counts": None,
                   "allocation_note": "No allocator-level instrumented build available; RSS is reported separately.",
                   "note": "Run wall includes process startup; empty-main startup is reported separately. Replayed ranks are injected only when running the built executable."},
        "workloads": {},
    }
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        MEASURE_HELPER = work / "measure-child"
        subprocess.run(["cc", "-O2", "-std=c11", "-o", MEASURE_HELPER,
                        ROOT / "scripts/measure_child_v050.c"], check=True, capture_output=True)
        startup = work / "startup.koi"
        startup.write_text("fn main(){}")
        report["startup"] = {}
        for name, (source, expected, oracle, rank_input) in workloads(args.scale, args.seed):
            path = work / f"{name}.koi"
            path.write_text(source)
            subprocess.run([compiler, "check", path], env=env, check=True, capture_output=True, timeout=180)
            run_env = {**env, "KAKOI_TEST_RANKS": rank_input}
            if name == "seeded-draws":
                # Cross-check the independent rank replay with the installed
                # compiler's seed path, outside all timed samples.
                result = subprocess.run([compiler, "run", path, "--seed", str(args.seed), "-O0"],
                                        env=env, check=True, capture_output=True, timeout=180)
                check_output(result.stdout, expected, oracle)
                if result.stderr:
                    raise RuntimeError(f"seeded draw check wrote stderr: {result.stderr[:500]!r}")
            row = {"source": source, "source_sha256": hashlib.sha256(source.encode()).hexdigest(),
                   "oracle": oracle, "expected": expected if isinstance(expected, float) else expected.decode(),
                   "rank_input": rank_input, "levels": {}}
            report["workloads"][name] = row
            for level in (0, 1, 2, 3):
                executable = work / "output"
                command = [executable]
                build_samples = []
                for _ in range(args.repeats):
                    executable.unlink(missing_ok=True)
                    build_samples.append(run([compiler, "build", path, f"-O{level}", "-o", executable],
                                             env, b"", "exact-integer", peak=True))
                    run(command, run_env, expected, oracle)
                binary_size = executable.stat().st_size
                run(command, run_env, expected, oracle)
                samples = [run(command, run_env, expected, oracle, peak=True) for _ in range(args.repeats)]
                median = statistics.median(s["wall_ms"] for s in samples)
                row["levels"][f"O{level}"] = {
                    "build_samples": build_samples, "run_samples": samples,
                    "median_run_ms": median,
                    "run_mad_ms": statistics.median(abs(s["wall_ms"] - median) for s in samples),
                    "iterations_per_second": round(args.scale * 1000 / median, 3),
                    "executable_bytes": binary_size,
                    "phase": "run",
                }
                print(f"{name} O{level}: {median:.3f} ms", flush=True)
        for level in (0, 1, 2, 3):
            executable = work / "startup"
            run([compiler, "build", startup, f"-O{level}", "-o", executable], env, b"", "exact-integer")
            run([executable], env, b"", "exact-integer")
            report["startup"][f"O{level}"] = [run([executable], env, b"", "exact-integer", peak=True)
                                                for _ in range(args.repeats)]
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
