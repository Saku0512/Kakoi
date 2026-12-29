#!/usr/bin/env python3
"""Split independent Print Assumptions commands across Coq workers."""
from pathlib import Path
import sys
from typing import Iterable, Sequence


def write(directory: Path, requires: Iterable[str], assumptions: Sequence[str],
          count: int) -> list[str]:
    if count < 1 or count > 4:
        raise ValueError("audit shard count must be between 1 and 4")
    header = list(requires)
    names = [f"Audit{index}" for index in range(1, count + 1)]
    streams = []
    try:
        for name in names:
            streams.append((directory / f"{name}.v").open("x", encoding="utf-8"))
        for stream in streams:
            stream.writelines(header)
        for index, command in enumerate(assumptions):
            streams[index % count].write(command)
    finally:
        for stream in streams:
            stream.close()
    return names


def main(argv: Sequence[str]) -> int:
    if len(argv) != 4:
        print("Usage: shard_audit.py REQUIRES_FILE ASSUMPTIONS_FILE SHARD_COUNT",
              file=sys.stderr)
        return 2
    requires, assumptions = map(Path, argv[1:3])
    try:
        count = int(argv[3])
        names = write(
            Path.cwd(),
            requires.read_text(encoding="utf-8").splitlines(keepends=True),
            assumptions.read_text(encoding="utf-8").splitlines(keepends=True),
            count,
        )
    except (OSError, ValueError) as error:
        print(error, file=sys.stderr)
        return 2
    print(" ".join(names))
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
