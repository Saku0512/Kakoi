"""Check the retained performance evidence without timing a CI runner."""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import statistics
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("performance_v050", ROOT / "scripts/performance_v050.py")
PERF = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PERF)
ASSESS_SPEC = importlib.util.spec_from_file_location(
    "assess_performance_v050", ROOT / "scripts/assess_performance_v050.py")
ASSESS = importlib.util.module_from_spec(ASSESS_SPEC)
ASSESS_SPEC.loader.exec_module(ASSESS)


def verify_thin(default, thin):
    assert thin["revision"] == default["revision"]
    assert thin["environment"] == default["environment"]
    assert thin["method"] == default["method"]
    assert thin["runtime_sha256"] != default["runtime_sha256"]
    assert set(thin["workloads"]) == set(default["workloads"])
    for name, row in thin["workloads"].items():
        original = default["workloads"][name]
        assert all(row[key] == original[key] for key in
                   ("source", "source_sha256", "expected", "oracle", "rank_input"))
        for level in thin["method"]["levels"]:
            ASSESS.measure(row, level)
    assert all(len(thin["startup"][level]) == 5 for level in thin["method"]["levels"])


def main():
    report = json.loads((ROOT / "docs/performance/v0.4.0-linux.json").read_text())
    method = report["method"]
    assert report["revision"] == "5c37cd5e3f24fb93833c5bfab52d750b340f6adc"
    assert report["compiler_sha256"] == "fc43de5286c59ad3b7822f721371992a929f8e6ecc95049661ae8d096aafedf9"
    assert report["runtime_sha256"] == "c6ed18286a25070a7b094d38d630fffdfcec0ffb00cca0b74d89f8b18a9da282"
    assert method["levels"] == ["O0", "O1", "O2", "O3"]
    assert method["scale"] == 1000 and method["repeats"] == 5
    assert set(report["workloads"]) == {name for name, _ in PERF.workloads(method["scale"], method["seed"])}
    for name, (source, expected, oracle, rank_input) in PERF.workloads(method["scale"], method["seed"]):
        row = report["workloads"][name]
        assert row["source"] == source
        assert row["source_sha256"] == hashlib.sha256(source.encode()).hexdigest()
        assert row["oracle"] == oracle
        assert row["expected"] == (expected if isinstance(expected, float) else expected.decode())
        assert row["rank_input"] == rank_input
        ranks = rank_input.split(",")
        assert len(ranks) == (method["scale"] if name == "seeded-draws" else 1)
        assert all(rank in ("0", "1", "2", "3", "4", "5") for rank in ranks)
        populations = re.findall(r"\?int\[(-?\d+)\.\.(-?\d+)\]", source)
        assert "?bool" in source or populations
        assert all(int(lo) < int(hi) for lo, hi in populations)
        if name == "seeded-draws":
            assert int(expected.strip()) == sum(int(rank) + 1 for rank in ranks)
        for level in method["levels"]:
            samples = row["levels"][level]
            assert len(samples["run_samples"]) == method["repeats"]
            assert len(samples["build_samples"]) == method["repeats"]
            assert samples["phase"] == "run" and samples["executable_bytes"] > 0
            for sample in samples["run_samples"] + samples["build_samples"]:
                assert sample["wall_ms"] > 0 and sample["peak_rss_kib"] > 0
            times = [sample["wall_ms"] for sample in samples["run_samples"]]
            median = statistics.median(times)
            assert samples["median_run_ms"] == median
            assert samples["run_mad_ms"] == statistics.median(abs(t - median) for t in times)
            assert samples["iterations_per_second"] == round(method["scale"] * 1000 / median, 3)
    with tempfile.TemporaryDirectory() as directory:
        PERF.MEASURE_HELPER = Path(directory) / "measure-child"
        subprocess.run(["cc", "-O2", "-std=c11", "-o", PERF.MEASURE_HELPER,
                        ROOT / "scripts/measure_child_v050.c"], check=True, capture_output=True)
        assert PERF.run(["/bin/echo", "ok"], os.environ.copy(), b"ok\n", "exact-integer", peak=True)["peak_rss_kib"] > 0
    evidence = ROOT / "docs/performance"
    baseline = [evidence / f"v0.5.0-baseline-{index}.json" for index in (1, 2, 3)]
    candidate = [evidence / f"v0.5.0-candidate-{index}.json" for index in (1, 2, 3)]
    new_baseline = json.loads(baseline[0].read_text())
    for name, old_row in report["workloads"].items():
        assert new_baseline["workloads"][name]["source_sha256"] == old_row["source_sha256"]
    summary = json.loads((evidence / "v0.5.0-qualification.json").read_text())
    assert summary == ASSESS.assess(baseline, candidate)
    assert len(summary["rows"]) == 10
    assert len(summary["startup"]) == 4
    with tempfile.TemporaryDirectory() as directory:
        changed = []
        for index, path in enumerate(candidate):
            report = json.loads(path.read_text())
            report["revision"] = "0" * 40
            output = Path(directory) / f"candidate-{index}.json"
            output.write_text(json.dumps(report))
            changed.append(output)
        try:
            ASSESS.assess(baseline, changed)
        except ValueError as error:
            assert "candidate" in str(error)
        else:
            raise AssertionError("an unpinned candidate revision was accepted")
    thin = json.loads((evidence / "v0.5.0-thin-1.json").read_text())
    default = json.loads(candidate[0].read_text())
    verify_thin(default, thin)
    missing = {**thin, "workloads": dict(thin["workloads"])}
    missing["workloads"].pop(next(iter(missing["workloads"])))
    try:
        verify_thin(default, missing)
    except AssertionError:
        pass
    else:
        raise AssertionError("a missing ThinLTO workload was accepted")
    old = {"run_median_ms": 1.0, "run_mad_ms": 0.01}
    assert not ASSESS.run_regression(old, {"run_median_ms": 1.15, "run_mad_ms": 0.01})
    assert not ASSESS.run_regression(old, {"run_median_ms": 1.4, "run_mad_ms": 0.20})
    assert ASSESS.run_regression(old, {"run_median_ms": 1.4, "run_mad_ms": 0.01})
    print("v0.4.0 and v0.5.0 performance evidence and measurement helper: ok")


if __name__ == "__main__":
    main()
