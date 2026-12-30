"""Compare exact integer workloads between two installed Kakoi builds."""
import argparse
import json
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import time


def workloads(count):
    huge = 1 << 140
    bodies = {
        'small': ('0', 'x=x+1;', count),
        'mixed': ('0', 'x=x+9223372036854775807;x=x+1;x=x-9223372036854775807;', count),
        'large': (str(huge), 'x=x+1;', huge + count),
    }
    for name, (initial, body, expected) in bodies.items():
        yield name, f'fn main(){{let mut x:int={initial}+?int[0..1];for(i in int[1..{count}]){{{body}}}print(x);}}', f'{expected}\n'.encode()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--baseline', type=Path, required=True)
    parser.add_argument('--baseline-runtime', type=Path, required=True)
    parser.add_argument('--candidate', type=Path, required=True)
    parser.add_argument('--candidate-runtime', type=Path, required=True)
    parser.add_argument('--count', type=int, default=1000)
    parser.add_argument('--repeats', type=int, default=15)
    args = parser.parse_args()
    results = {}
    with tempfile.TemporaryDirectory(prefix='kakoi-integer-bench-') as temp:
        path = Path(temp)
        for name, source, expected in workloads(args.count):
            file = path / (name + '.koi')
            file.write_text(source)
            binaries = []
            for label, driver, runtime in [('baseline', args.baseline, args.baseline_runtime), ('candidate', args.candidate, args.candidate_runtime)]:
                exe = path / (name + '-' + label)
                env = {**os.environ, 'KAKOI_RUNTIME': str(runtime.resolve()), 'KAKOI_TEST_RANKS': '0'}
                subprocess.run([str(driver.resolve()), 'build', str(file), '-O3', '-o', str(exe)], env=env, check=True, capture_output=True, timeout=180)
                binaries.append((label, exe, env))
            samples = {label: [] for label, _, _ in binaries}
            for iteration in range(args.repeats + 1):
                for label, exe, env in (binaries if iteration % 2 == 0 else reversed(binaries)):
                    started = time.perf_counter_ns()
                    result = subprocess.run([exe], env=env, check=True, capture_output=True, timeout=180)
                    elapsed = (time.perf_counter_ns() - started) / 1e6
                    assert result.stdout == expected and not result.stderr, (name, label, result.stdout, result.stderr)
                    if iteration:
                        samples[label].append(elapsed)
            results[name] = {label: {'samples_ms': values, 'median_ms': statistics.median(values)} for label, values in samples.items()}
    print(json.dumps({'count': args.count, 'repeats': args.repeats, 'results': results}, indent=2))


if __name__ == '__main__':
    main()
