"""Check all pinned Rust decisions without producing fresh Coq evidence."""
from pathlib import Path
import tempfile

import compare


def check():
    expected = compare.expected_report()["cases"]
    with tempfile.TemporaryDirectory() as directory:
        for row in compare.inventory():
            decision, records = compare.rust(row, Path(directory))
            case = expected[row.name]
            if decision != case["rust"] or records != case["rust_diagnostics"]:
                raise ValueError(f"{row.name}: changed Rust decision or ordered diagnostics")
    print(f"Checked {len(expected)} Rust results against pinned expectations (no Coq audit).")


if __name__ == "__main__":
    check()
