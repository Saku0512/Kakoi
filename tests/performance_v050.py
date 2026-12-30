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
    print("v0.4.0 performance evidence and measurement helper: ok")


if __name__ == "__main__":
    main()
