# Linux compiler baseline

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
| driver | 0 | startup | 1.208 | 0.942–1.453 | 1408 | — |
| clock | 182 | check | 2.046 | 1.367–2.813 | 1764 | — |
| clock | 182 | build | 380.209 | 275.025–573.300 | 60048 | 12912152 |
| clock | 182 | run | 1.608 | 1.127–2.839 | 1648 | 12912152 |
| straight | 7922 | check | 4.282 | 2.347–6.777 | 2504 | — |
| straight | 7922 | build | 371.455 | 319.287–596.069 | 66568 | 12961304 |
| straight | 7922 | run | 1.825 | 1.222–1.858 | 1756 | 12961304 |
| integer | 2100 | check | 2.099 | 1.617–4.879 | 2088 | — |
| integer | 2100 | build | 321.127 | 317.441–342.714 | 60780 | 12916248 |
| integer | 2100 | run | 2.279 | 1.879–2.549 | 1904 | 12916248 |
| Unicode | 5166 | check | 1.499 | 1.410–1.888 | 1736 | — |
| Unicode | 5166 | build | 309.323 | 257.174–435.908 | 59952 | 12916248 |
| Unicode | 5166 | run | 1.483 | 1.128–1.736 | 1592 | 12916248 |
