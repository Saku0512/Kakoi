"""Compute the exact installer artifact receipt after verification."""
import sys
from pathlib import Path
from native_release import receipt

if __name__ == "__main__":
    print(receipt(Path(sys.argv[1])))
