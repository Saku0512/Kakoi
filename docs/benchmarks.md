# Linux compiler baseline

The v0.5.0 execution work uses a separate [pinned v0.4.0 workload baseline](performance/v0.5.0-method.md) with raw samples. This page preserves the historical compiler and startup measurements below.
The [v0.5.0 native qualification](performance/v0.5.0-qualification.md)
compares the pinned baseline and candidate at all four optimization levels,
with raw build/run samples, startup, executable size, RSS and LLVM LTO limits.

The measurements below come from the pre-release build. Keep its original version and toolchain with the results. Each new sealed candidate records fresh measurements from its tested installation in the attached `benchmarks.md`; this historical table is not a substitute for those measurements.

Run `python3 scripts/benchmark.py --repeats 5 --level 0` from the repository root with the build prerequisites and GNU time installed.

- kakoi 0.1.0-dev | Kakoi 0.3.0 (partial core) | extensions: none | x86_64-unknown-linux-gnu | LLVM 19.1.7 (required)
- Cargo release profile, -O0, Linux 6.18.64, AMD EPYC 9V74 80-Core Processor, glibc 2.41
- rustc · rustc 1.85.1 (4eb161250 2025-03-15) (built from a source tarball)
- cargo · cargo 1.85.1 (d73d2caf9 2024-12-31)
- cc · cc (Debian 14.2.0-19) 14.2.0
- opt-19 · Debian LLVM version 19.1.7
- llc-19 · Debian LLVM version 19.1.7
- python3 · Python 3.12.16
- Input set SHA-256 `d1a045f632b885d158bdde14366e6ceb39717dc0669773a8c62d721e299a37b1`

After one warmup, each row uses 5 wall samples and 5 separate GNU time measurements. Wall time includes process creation and output capture. Peak RSS is the largest reported process high-water mark. Build includes checking and linking. Run times the previously linked executable. Each build is executed and checked outside its timing interval. Results are informational.

| Input | Bytes | Phase | Median ms | Min–max ms | Peak KiB | Executable bytes |
| --- | ---: | --- | ---: | ---: | ---: | ---: |
| driver | 0 | startup | 1.152 | 0.961–1.401 | 1496 | — |
| clock | 182 | check | 1.119 | 1.093–1.370 | 1764 | — |
| clock | 182 | build | 270.142 | 226.567–411.495 | 60192 | 12912208 |
| clock | 182 | run | 1.320 | 1.088–1.834 | 1600 | 12912208 |
| straight | 7922 | check | 2.138 | 1.765–2.562 | 2504 | — |
| straight | 7922 | build | 352.180 | 331.669–422.666 | 66804 | 12961360 |
| straight | 7922 | run | 1.328 | 1.250–1.828 | 1756 | 12961360 |
| integer | 2100 | check | 2.153 | 1.602–2.467 | 2120 | — |
| integer | 2100 | build | 282.611 | 254.835–402.965 | 60744 | 12916304 |
| integer | 2100 | run | 1.636 | 1.278–1.982 | 1856 | 12916304 |
| Unicode | 5166 | check | 1.351 | 1.076–2.479 | 1736 | — |
| Unicode | 5166 | build | 256.925 | 248.982–407.069 | 60088 | 12916304 |
| Unicode | 5166 | run | 1.451 | 1.260–1.977 | 1544 | 12916304 |
