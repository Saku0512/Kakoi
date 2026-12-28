"""Install or remove one verified, extracted Kakoi native distribution.

This file is also included as install.py in every distribution. Python 3.11+
is needed for installation, but not to run the installed compiler.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import tempfile


TARGETS = {
    ("Linux", "x86_64", "gnu"): "x86_64-unknown-linux-gnu",
    ("Linux", "aarch64", "gnu"): "aarch64-unknown-linux-gnu",
    ("Linux", "x86_64", "musl"): "x86_64-unknown-linux-musl",
    ("Linux", "aarch64", "musl"): "aarch64-unknown-linux-musl",
    ("Darwin", "x86_64", ""): "x86_64-apple-darwin",
    ("Darwin", "aarch64", ""): "aarch64-apple-darwin",
    ("Windows", "x86_64", ""): "x86_64-pc-windows-msvc",
}


def host_target():
    system = platform.system()
    arch = platform.machine().lower()
    arch = {"amd64": "x86_64", "arm64": "aarch64"}.get(arch, arch)
    libc = ""
    if system == "Linux":
        try:
            libc = "gnu" if "glibc" in os.confstr("CS_GNU_LIBC_VERSION").lower() else ""
        except (AttributeError, OSError, ValueError):
            pass
        if not libc:
            probe = subprocess.run(["ldd", "--version"], capture_output=True, text=True, check=False)
            libc = "musl" if "musl" in (probe.stdout + probe.stderr).lower() else ""
    target = TARGETS.get((system, arch, libc))
    if target is None:
        raise ValueError(f"unsupported host: {system} {arch} {libc or 'unknown libc'}")
    return target


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


EXAMPLES = ("examples/clock.koi", "examples/battle.koi", "examples/sum.koi",
            "examples/functions.koi", "examples/reservation.koi",
            "examples/rejected/reservation-reversed.koi",
            "examples/rejected/reservation-empty.koi",
            "examples/rejected/reservation-name.koi",
            "examples/rejected/reservation-swapped-ids.koi",
            "examples/prorated-charge.koi", "examples/booking-batch.koi",
            "examples/rejected/prorated-charge-zero-divisor.koi",
            "examples/rejected/prorated-charge-overflow.koi",
            "examples/rejected/prorated-charge-invalid-correction.koi",
            "examples/rejected/booking-batch-duplicate.koi",
            "examples/rejected/booking-batch-unsorted.koi",
            "examples/rejected/booking-batch-index.koi",
            "examples/rejected/booking-batch-invariant.koi")


def expected_files(target):
    suffix = ".exe" if target.endswith("windows-msvc") else ""
    runtime = "kakoi_runtime.lib" if suffix else "libkakoi_runtime.a"
    return {f"bin/kakoi{suffix}", f"bin/kakoic{suffix}",
            f"lib/kakoi/{runtime}", "LICENSE", "NOTICES.md", "INSTALL.md",
            "install.py", *EXAMPLES}


def safe_tree(root, target):
    if root.is_symlink() or not root.is_dir():
        raise ValueError(f"missing or linked distribution directory: {root}")
    files = set()
    allowed_dirs = {parent.as_posix() for file in expected_files(target)
                    for parent in Path(file).parents if parent != Path(".")}
    for current, directories, names in os.walk(root, followlinks=False):
        for name in directories + names:
            path = Path(current) / name
            if path.is_symlink():
                raise ValueError(f"symlink in distribution: {path}")
        for name in directories:
            path = Path(current) / name
            if path.relative_to(root).as_posix() not in allowed_dirs:
                raise ValueError(f"unexpected directory in distribution: {path}")
        for name in names:
            path = Path(current) / name
            if not path.is_file():
                raise ValueError(f"non-file in distribution: {path}")
            files.add(path.relative_to(root).as_posix())
    return files


def verify(root, target):
    if safe_tree(root, target) != expected_files(target) | {"manifest.json"}:
        raise ValueError("missing or extra distribution files")
    manifest = json.loads((root / "manifest.json").read_text("utf-8"))
    if (set(manifest) != {"schema", "version", "target", "revision", "files"}
            or manifest["schema"] != 1 or manifest["target"] != target
            or set(manifest["files"]) != expected_files(target)
            or not isinstance(manifest["version"], str) or not manifest["version"]
            or not isinstance(manifest["revision"], str)
            or not re.fullmatch(r"[0-9a-f]{40}", manifest["revision"])):
        raise ValueError("invalid distribution manifest")
    for name, checksum in manifest["files"].items():
        if not isinstance(checksum, str) or len(checksum) != 64 or digest(root / name) != checksum:
            raise ValueError(f"modified distribution file: {name}")
    return manifest


def check_destination(prefix):
    requested = prefix.expanduser().absolute()
    if requested.is_symlink():
        raise ValueError(f"symlink in installation path: {requested}")
    # macOS /var -> /private/var is a normal system path. Resolve existing
    # parents to one explicit destination without following a linked prefix.
    prefix = requested.resolve(strict=False)
    if prefix == Path(prefix.anchor):
        raise ValueError("refusing to install at the filesystem root")
    return prefix


def install(root, prefix):
    target = host_target()
    manifest = verify(root, target)
    prefix = check_destination(prefix)
    if prefix.exists():
        raise FileExistsError(f"installation already exists: {prefix}")
    prefix.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".kakoi-install-", dir=prefix.parent) as temp:
        stage = Path(temp) / "payload"
        for name in sorted(expected_files(target) | {"manifest.json"}):
            dest = stage / name
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(root / name, dest)
            if os.name != "nt":
                dest.chmod(0o755 if name.startswith("bin/") or name == "install.py" else 0o644)
        verify(stage, target)
        if prefix.exists():
            raise FileExistsError(f"installation appeared during copy: {prefix}")
        stage.rename(prefix)
    print(f"Installed Kakoi {manifest['version']} ({target})")


def uninstall(prefix):
    target = host_target()
    prefix = check_destination(prefix)
    manifest = verify(prefix, target)
    # Only the files recorded by the package are removed. Reject modifications,
    # additions and symlinks rather than deleting somebody else's data.
    shutil.rmtree(prefix)
    print(f"Removed Kakoi {manifest['version']} ({target})")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("install", "uninstall"))
    parser.add_argument("--prefix", required=True, type=Path)
    args = parser.parse_args()
    try:
        if args.action == "install":
            install(Path(__file__).resolve().parent, args.prefix)
        else:
            uninstall(args.prefix)
    except (ValueError, OSError, json.JSONDecodeError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
