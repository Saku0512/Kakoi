"""Compare retained v0.5.0 benchmark sessions under the predeclared policy.

This reports effects to investigate; shared-runner timings are never a CI gate.
Each input is an unmodified JSON report from performance_v050.py.
"""

import argparse
import hashlib
import json
from pathlib import Path
import statistics


def read_sessions(paths):
    if len(paths) != 3:
        raise ValueError("three independent sessions are required")
    reports = []
    for path in paths:
        data = path.read_bytes()
        report = json.loads(data)
        if report.get("schema") != 1:
            raise ValueError(f"unsupported report schema in {path}")
        reports.append((report, hashlib.sha256(data).hexdigest()))
    return reports


def measure(row, level):
    data = row["levels"][level]
    runs, builds = data["run_samples"], data["build_samples"]
    if len(runs) != 5 or len(builds) != 5 or data["executable_bytes"] <= 0:
        raise ValueError("expected five run and build samples with an executable")
    if any(sample["wall_ms"] <= 0 or sample["peak_rss_kib"] <= 0
           for sample in runs + builds):
        raise ValueError("invalid wall or RSS sample")
    times = [sample["wall_ms"] for sample in runs]
    median = statistics.median(times)
    mad = statistics.median(abs(value - median) for value in times)
    if median != data["median_run_ms"] or mad != data["run_mad_ms"]:
        raise ValueError("stored run summary differs from raw samples")
    return {"run_median_ms": median, "run_mad_ms": mad,
            "build_median_ms": statistics.median(sample["wall_ms"] for sample in builds),
            "run_peak_rss_kib": max(sample["peak_rss_kib"] for sample in runs),
            "executable_bytes": data["executable_bytes"]}


def run_regression(old, new):
    difference = new["run_median_ms"] - old["run_median_ms"]
    noise_floor = max(0.2, 3 * (old["run_mad_ms"] + new["run_mad_ms"]))
    return new["run_median_ms"] > 1.1 * old["run_median_ms"] and difference > noise_floor


def assess(baseline_paths, candidate_paths):
    baseline, candidate = read_sessions(baseline_paths), read_sessions(candidate_paths)
    reference = baseline[0][0]
    method = reference["method"]
    if (method["scale"], method["repeats"], method["levels"]) != (1000, 5, ["O0", "O1", "O2", "O3"]):
        raise ValueError("benchmark does not use the predeclared scale, samples and levels")
    if reference["revision"] != "5c37cd5e3f24fb93833c5bfab52d750b340f6adc":
        raise ValueError("baseline is not pinned v0.4.0")
    if candidate[0][0]["revision"] != "dea37df386041d49a50e0b979098bee0b29bfbb5":
        raise ValueError("candidate is not the qualified v0.5.0 source")
    common = ("cpu", "libc", "rustc", "opt", "llc", "cc")
    for report, _ in baseline + candidate:
        if any(report["method"][key] != method[key] for key in ("scale", "seed", "repeats", "levels")):
            raise ValueError("benchmark methods differ")
        if any(report["environment"][key] != reference["environment"][key] for key in common):
            raise ValueError("machine or toolchain differs between sessions")
        if report["environment"]["uname"] != reference["environment"]["uname"]:
            raise ValueError("operating system differs between sessions")
        if set(report["workloads"]) != set(reference["workloads"]):
            raise ValueError("workload inventory differs")
        for name, row in report["workloads"].items():
            initial = reference["workloads"][name]
            if any(row[key] != initial[key] for key in
                   ("source", "source_sha256", "expected", "oracle", "rank_input")):
                raise ValueError(f"workload {name} differs")
            for level in method["levels"]:
                measure(row, level)
    for group in (baseline, candidate):
        if len({r["revision"] for r, _ in group}) != 1:
            raise ValueError("source revision changes between sessions")
        if len({r["compiler_sha256"] for r, _ in group}) != 1 or len({r["runtime_sha256"] for r, _ in group}) != 1:
            raise ValueError("compiler or runtime binary changes between sessions")
    startup = {}
    for level in method["levels"]:
        pairs = []
        for (old, _), (new, _) in zip(baseline, candidate):
            values = []
            for report in (old, new):
                samples = report["startup"][level]
                if len(samples) != 5 or any(sample["wall_ms"] <= 0 or sample["peak_rss_kib"] <= 0
                                             for sample in samples):
                    raise ValueError("invalid empty-main startup samples")
                values.append({"median_ms": statistics.median(s["wall_ms"] for s in samples),
                               "peak_rss_kib": max(s["peak_rss_kib"] for s in samples)})
            pairs.append({"baseline": values[0], "candidate": values[1]})
        startup[level] = pairs
    rows = {}
    for name in reference["workloads"]:
        rows[name] = {}
        for level in method["levels"]:
            pairs = [(measure(old["workloads"][name], level),
                      measure(new["workloads"][name], level))
                     for (old, _), (new, _) in zip(baseline, candidate)]
            run_flags = [run_regression(old, new) for old, new in pairs]
            rss_flags = [new["run_peak_rss_kib"] > 1.2 * old["run_peak_rss_kib"]
                         for old, new in pairs]
            size_flags = [new["executable_bytes"] > 1.2 * old["executable_bytes"]
                          for old, new in pairs]
            build_flags = [new["build_median_ms"] > 1.2 * old["build_median_ms"]
                           for old, new in pairs]
            rows[name][level] = {
                "sessions": [{"baseline": old, "candidate": new, "run_regression": flag}
                             for (old, new), flag in zip(pairs, run_flags)],
                "run_regression_all_sessions": all(run_flags),
                "rss_growth_above_20_percent": any(rss_flags),
                "rss_growth_all_sessions": all(rss_flags),
                "size_growth_above_20_percent": any(size_flags),
                "size_growth_all_sessions": all(size_flags),
                "build_growth_above_20_percent": any(build_flags),
                "build_growth_all_sessions": all(build_flags),
            }
    return {"schema": 1, "baseline_revision": baseline[0][0]["revision"],
            "candidate_revision": candidate[0][0]["revision"], "method": method,
            "environment": reference["environment"],
            "baseline_report_sha256": [digest for _, digest in baseline],
            "candidate_report_sha256": [digest for _, digest in candidate],
            "startup": startup, "rows": rows}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path, action="append", required=True)
    parser.add_argument("--candidate", type=Path, action="append", required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    result = assess(args.baseline, args.candidate)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result, indent=2) + "\n")
    flagged = [(name, level) for name, levels in result["rows"].items()
               for level, row in levels.items() if row["run_regression_all_sessions"]]
    print(f"Compared {len(result['rows'])} workloads at four levels across three sessions; "
          f"{len(flagged)} sustained run regressions")


if __name__ == "__main__":
    main()
