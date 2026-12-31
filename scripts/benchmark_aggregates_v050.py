"""Measure aggregate access/update latency and peak RSS on a Linux host.

Run with a matching compiler and runtime archive. This is evidence, not a CI
timing gate; the compiler, runtime, host and sample counts enter the report.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import statistics
import subprocess
import tempfile

import performance_v050 as measure


ROOT = Path(__file__).resolve().parents[1]


def workloads(scale, width):
    loop = f"int[1..{scale}]"
    array = "[" + ",".join(["?int[1..6]"] + ["2"] * (width - 1)) + "]"
    return {
        "array-access": (
            f"fn main(){{let a:array<int>={array};let mut sum:int=0;"
            f"for(i in {loop}){{sum+=a[0];}}print(sum);}}",
            f"{scale}\n".encode(),
        ),
        "array-bulk-update": (
            f"fn main(){{let mut a:array<int>={array};"
            f"for(i in {loop}){{a[0]+=1;}}print(a[0]);}}",
            f"{scale + 1}\n".encode(),
        ),
        "array-shared-update": (
            f"fn main(){{let mut a:array<int>={array};let old:array<int>=a;"
            f"for(i in {loop}){{a[0]+=1;}}print(old[0],a[0]);}}",
            f"1 {scale + 1}\n".encode(),
        ),
        "record-access": (
            "type Cell is struct{value:int;flag:bool;};"
            "fn main(){let c:Cell={value:?int[1..6],flag:true};let mut sum:int=0;"
            f"for(i in {loop}){{sum+=c.value;}}print(sum);}}",
            f"{scale}\n".encode(),
        ),
        "record-bulk-update": (
            "type Cell is struct{value:int;flag:bool;};"
            "fn main(){let mut c:Cell={value:?int[1..6],flag:true};"
            f"for(i in {loop}){{c.value+=1;}}print(c.value);}}",
            f"{scale + 1}\n".encode(),
        ),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", type=Path, required=True)
    parser.add_argument("--runtime", type=Path, required=True)
    parser.add_argument("--scale", type=int, default=2000)
    parser.add_argument("--width", type=int, default=256)
    parser.add_argument("--repeats", type=int, default=5)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.scale < 1 or args.width < 1 or args.repeats < 2:
        parser.error("scale and width must be positive; repeats must be at least two")
    compiler = args.compiler.resolve(strict=True)
    runtime = args.runtime.resolve(strict=True)
    env = {**os.environ, "KAKOI_RUNTIME": str(runtime), "KAKOI_TEST_RANKS": "0"}
    report = {
        "schema": 1,
        "host": platform.uname()._asdict(),
        "compiler_sha256": hashlib.sha256(compiler.read_bytes()).hexdigest(),
        "runtime_sha256": hashlib.sha256(runtime.read_bytes()).hexdigest(),
        "scale": args.scale,
        "width": args.width,
        "repeats": args.repeats,
        "metrics": "wall_ms and peak_rss_kib measured by measure_child_v050.c",
        "allocation_note": "The packed layout and unique-update allocation identity are asserted by runtime unit tests; allocator-wide counts are not instrumented.",
        "workloads": {},
    }
    with tempfile.TemporaryDirectory() as temp:
        work = Path(temp)
        measure.MEASURE_HELPER = work / "measure-child"
        subprocess.run(["cc", "-O2", "-std=c11", "-o", measure.MEASURE_HELPER,
                        ROOT / "scripts/measure_child_v050.c"], check=True)
        for name, (source, expected) in workloads(args.scale, args.width).items():
            source_path = work / f"{name}.koi"
            source_path.write_text(source)
            report["workloads"][name] = {}
            for level in ("O0", "O2"):
                executable = work / f"{name}-{level}"
                build = subprocess.run([compiler, "build", source_path, f"-{level}", "-o", executable],
                                       env=env, capture_output=True, timeout=180)
                if build.returncode or build.stderr:
                    raise RuntimeError(f"{name} {level}: {build.stderr.decode(errors='replace')}")
                measure.run([executable], env, expected, "exact-integer")
                samples = [measure.run([executable], env, expected, "exact-integer", peak=True)
                           for _ in range(args.repeats)]
                report["workloads"][name][level] = {
                    "wall_ms": [row["wall_ms"] for row in samples],
                    "median_wall_ms": statistics.median(row["wall_ms"] for row in samples),
                    "peak_rss_kib": [row["peak_rss_kib"] for row in samples],
                    "median_peak_rss_kib": statistics.median(row["peak_rss_kib"] for row in samples),
                }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
