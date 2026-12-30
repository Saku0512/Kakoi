"""Check the retained performance evidence without timing a CI runner."""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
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
    assert method["levels"] == ["O0", "O1", "O2", "O3"]
    assert method["scale"] == 1000 and method["repeats"] == 5
    assert set(report["workloads"]) == {name for name, _ in PERF.workloads(method["scale"], method["seed"])}
    for name, (source, expected, oracle) in PERF.workloads(method["scale"], method["seed"]):
        row = report["workloads"][name]
        assert row["source"] == source
        assert row["source_sha256"] == hashlib.sha256(source.encode()).hexdigest()
        assert row["oracle"] == oracle
        assert row["expected"] == (expected if isinstance(expected, float) else expected.decode())
        for level in method["levels"]:
            samples = row["levels"][level]
            assert len(samples["run_samples"]) == method["repeats"]
            assert len(samples["build_samples"]) == (0 if name == "seeded-draws" else method["repeats"])
            for sample in samples["run_samples"] + samples["build_samples"]:
                assert sample["wall_ms"] > 0 and sample["peak_rss_kib"] > 0
    with tempfile.TemporaryDirectory() as directory:
        PERF.MEASURE_HELPER = Path(directory) / "measure-child"
        subprocess.run(["cc", "-O2", "-std=c11", "-o", PERF.MEASURE_HELPER,
                        ROOT / "scripts/measure_child_v050.c"], check=True, capture_output=True)
        assert PERF.run(["/bin/echo", "ok"], os.environ.copy(), b"ok\n", "exact-integer", peak=True)["peak_rss_kib"] > 0
    print("v0.4.0 performance evidence and measurement helper: ok")


if __name__ == "__main__":
    main()
