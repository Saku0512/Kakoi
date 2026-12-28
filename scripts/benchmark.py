"""Informational Linux measurements. Run from a clean compiler checkout."""
import argparse
import hashlib
import os
from pathlib import Path
import platform
import statistics
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]


def inputs():
    yield "clock", (ROOT / "examples/clock.koi").read_bytes(), b"Saku 0\n"
    yield "sum", (ROOT / "examples/sum.koi").read_bytes(), b"8385\n"
    yield "functions", (ROOT / "examples/functions.koi").read_bytes(), b"120 23 7 42\n"
    adds = "".join(f"x+={i};\n" for i in range(1, 1001))
    yield "straight", f"fn main(){{let mut x:int=0;\n{adds}print(x);}}".encode(), b"500500\n"
    a, b = 2**2048 - 9, 2**521 + 11
    body = "x=x*y+1;" * 64
    result = a
    for _ in range(64):
        result = result * b + 1
    yield "integer", f"fn main(){{let mut x:int={a};let y:int={b};{body}print(x%y,x/{a}%{b});}}".encode(), (
        f"{result%b} {result//a%b}\n".encode())
    text = "海🐚é" * 512
    yield "Unicode", f'fn main(){{let s:string[len:{len(text)}]="{text}";print(s);}}'.encode(), (
        text + "\n").encode()


def checked(args, expected):
    start = time.perf_counter_ns()
    p = subprocess.run(args, capture_output=True, timeout=120, check=True)
    elapsed = (time.perf_counter_ns() - start) / 1e6
    if p.stdout != expected or p.stderr:
        raise RuntimeError(f"unexpected output from {args}: {p.stdout[:100]!r} {p.stderr[:100]!r}")
    return elapsed


def measure(args, expected, repeats, work, verify=None):
    memory = work / "rss"
    samples, peaks = [], []
    # One verified warmup, then separate runs for time and memory to keep
    # the external GNU time process out of the startup measurement.
    for i in range(repeats + 1):
        for rss in ([False, True] if i else [False]):
            if verify:
                verify[0].unlink(missing_ok=True)
            if rss:
                memory.unlink(missing_ok=True)
            prefix = ["time", "-o", memory, "-f", "%M"] if rss else []
            elapsed = checked(prefix + args, expected)
            if verify:
                checked([verify[0]], verify[1])
            if rss:
                peak = int(memory.read_text())
                if peak <= 0:
                    raise ValueError("missing or invalid GNU time peak RSS")
                peaks.append(peak)
            elif i:
                samples.append(elapsed)
    return statistics.median(samples), min(samples), max(samples), max(peaks)


def version(*args):
    return subprocess.check_output(args, text=True).splitlines()[0]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repeats", type=int, choices=range(1, 101), default=5, metavar="N")
    parser.add_argument("--level", choices=("0", "1", "2", "3"), default="0")
    parser.add_argument("--installed", type=Path, help="use the already tested compiler installation")
    args = parser.parse_args()
    level = "-O" + args.level
    os.chdir(ROOT)
    for key in ("KAKOI_RUNTIME", "KAKOI_LLVM_BIN", "CC"):
        os.environ.pop(key, None)
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        installed = args.installed.resolve() if args.installed else work
        if not args.installed:
            subprocess.run(["sh", "scripts/install.sh"], env={**os.environ, "PREFIX": str(installed)}, check=True)
        driver = installed / "bin/kakoi"
        subprocess.run([driver, "doctor"], stdout=subprocess.DEVNULL, check=True)
        binary = work / "clock"
        rows = []

        def add(name, size, phase, command, output, verify=None):
            median, low, high, peak = measure(command, output, args.repeats, work, verify)
            length = binary.stat().st_size if phase in ("build", "run") else "—"
            rows.append(f"| {name} | {size} | {phase} | {median:.3f} | {low:.3f}–{high:.3f} | {peak} | {length} |")

        banner = version(driver, "--version")
        add("driver", 0, "startup", [driver, "--version"], (banner + "\n").encode())
        digest = hashlib.sha256()
        for name, data, expected in inputs():
            digest.update(len(data).to_bytes(8, "big") + data)
            path = work / "input.koi"
            path.write_bytes(data)
            checked([driver, "run", "--interpret", path], expected)
            add(name, len(data), "check", [driver, "check", path], b"")
            add(name, len(data), "build", [driver, "build", path, level, "-o", binary],
                b"", (binary, expected))
            add(name, len(data), "run", [binary], expected)
        cpu = next(line.split(":", 1)[1].strip() for line in Path("/proc/cpuinfo").read_text().splitlines()
                   if line.startswith("model name"))
        print("# Linux compiler candidate measurements\n")
        print(f"Run `python3 scripts/benchmark.py --repeats {args.repeats} --level {args.level} --installed PREFIX` "
              "from the repository root with the build prerequisites and GNU time installed.\n")
        print(f"- {banner}\n- Cargo release profile, {level}, Linux {platform.release()}, {cpu}, "
              f"{' '.join(platform.libc_ver())}")
        for tool in ["rustc", "cargo", "cc", "opt-19", "llc-19", "python3"]:
            print(f"- {tool} · {version(tool, '--version')}")
        print(f"- Input set SHA-256 `{digest.hexdigest()}`\n")
        print(f"After one warmup, each row uses {args.repeats} wall samples and {args.repeats} separate "
              "GNU time measurements. Wall time includes process creation and output capture. Peak RSS "
              "is the largest reported process high-water mark. "
              "Build includes checking and linking. Run times the previously linked executable. "
              "Each build is executed and checked outside its timing interval. Results are informational.\n")
        print("| Input | Bytes | Phase | Median ms | Min–max ms | Peak KiB | Executable bytes |")
        print("| --- | ---: | --- | ---: | ---: | ---: | ---: |")
        print("\n".join(rows))


if __name__ == "__main__":
    main()
