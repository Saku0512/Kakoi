"""Bind the seven relocated package tests to the bytes transferred by Actions."""
import hashlib
import json
import os
from pathlib import Path

import native_dist as dist
from native_dist import require
from native_install import digest

SLOTS = {
    "x86_64-unknown-linux-gnu": "gnu_x64", "aarch64-unknown-linux-gnu": "gnu_arm",
    "x86_64-unknown-linux-musl": "musl_x64", "aarch64-unknown-linux-musl": "musl_arm",
    "x86_64-apple-darwin": "intel", "aarch64-apple-darwin": "apple",
    "x86_64-pc-windows-msvc": "windows",
}


def receipt(directory):
    # Include all five filenames and digests, even the checksum sidecar itself.
    require(directory.is_dir() and not directory.is_symlink(), "missing native package")
    hashes = {}
    for path in sorted(directory.iterdir()):
        require(path.is_file() and not path.is_symlink(), "invalid native asset")
        hashes[path.name] = digest(path)
    return hashlib.sha256(dist.json_bytes(hashes)).hexdigest()


def packages(root, version, sha, env):
    require(len(SLOTS) == 7 and set(SLOTS) == set(dist.SYSTEM), "unexpected native matrix")
    prefix = f"native-{sha}-{env['GITHUB_RUN_ATTEMPT']}-"
    require(root.is_dir() and not root.is_symlink() and
            {p.name for p in root.iterdir()} == {prefix + t for t in SLOTS},
            "missing, expired or extra target transfer")
    receipts = json.loads(env["KAKOI_NATIVE_RECEIPTS"])
    require(set(receipts) == set(SLOTS.values()), "missing native test receipt")
    result = {}
    for target, key in SLOTS.items():
        parent = root / (prefix + target)
        directory = parent / dist.archive_name(version, target, sha)
        require(parent.is_dir() and not parent.is_symlink() and list(parent.iterdir()) == [directory],
                f"unexpected transferred package for {target}")
        require(receipts[key] == sha + ":" + receipt(directory), f"changed transfer for {target}")
        manifest = dist.verify(directory, target)
        require(manifest["revision"] == sha and manifest["version"] == version,
                f"wrong revision or compiler for {target}")
        result[target] = directory
    return result


if __name__ == "__main__":
    import package
    packages(Path(os.environ["RUNNER_TEMP"]) / "native", package.compiler_version(),
             os.environ["GITHUB_SHA"], os.environ)
    print("Matched all seven distributions to the native test receipts")
