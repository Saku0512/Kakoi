"""Build one locked Linux compiler installation and smoke-test the exact tarball."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-unknown-linux-gnu"
BIN = {"bin/kakoi", "bin/kakoic"}
RUNTIME = "lib/kakoi/libkakoi_runtime.a"
NOTICES = {"LICENSE", "THIRD_PARTY_NOTICES.md"}
REQUIRED = BIN | NOTICES | {RUNTIME, "INSTALL.md", "examples/clock.koi"}


def compiler_version():
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version=1"], cwd=ROOT)
    packages = json.loads(metadata)["packages"]
    versions = {p["name"]: p["version"] for p in packages}
    if not {"kakoi-cli", "kakoi-runtime", "kakoi-llvm", "kakoi-core"} <= versions.keys() or len(set(versions.values())) != 1:
        raise ValueError("inconsistent compiler workspace versions")
    return versions["kakoi-cli"]


def basename(version):
    return f"kakoi-{version}-{TARGET}"


def checksum(path, name=None):
    with path.open("rb") as stream:
        digest = hashlib.sha256()
        for chunk in iter(lambda: stream.read(1024**2), b""):
            digest.update(chunk)
    return f"{digest.hexdigest()}  {name or path.name}\n"


def verify_checksum(path):
    if path.with_suffix(".sha256").read_text("ascii") != checksum(path):
        raise ValueError(f"checksum mismatch for {path.name}")


def archive(prefix, version, output):
    # Fixed names, modes, owners and times. Never include target/ or local configuration.
    with output.open("xb") as raw, gzip.GzipFile("", "wb", fileobj=raw, mtime=0) as zipped:
        with tarfile.open(fileobj=zipped, mode="w|") as tar:
            for name in sorted(REQUIRED):
                path = prefix / name
                entry = tarfile.TarInfo(f"{basename(version)}/{name}")
                entry.mode = 0o755 if name in BIN else 0o644
                entry.size = path.stat().st_size
                with path.open("rb") as stream:
                    tar.addfile(entry, stream)


def unpack(path, version, prefix):
    members = set()
    with tarfile.open(path, "r:gz") as tar:
        for entry in tar:
            folder, _, name = entry.name.partition("/")
            if (folder != basename(version) or name not in REQUIRED or name in members
                    or not entry.isfile() or not entry.size
                    or entry.mode != (0o755 if name in BIN else 0o644)):
                raise ValueError(f"unexpected archive entry {entry.name!r}")
            members.add(name)
            dest = prefix / name
            dest.parent.mkdir(parents=True, exist_ok=True)
            with tar.extractfile(entry) as src, dest.open("xb") as out:
                shutil.copyfileobj(src, out)
            dest.chmod(entry.mode)
    if REQUIRED - members:
        raise ValueError(f"missing archive files {REQUIRED - members}")


def verify_notices(prefix, checkout):
    for name in NOTICES:
        source = checkout / name
        if not source.is_file():
            raise ValueError(f"missing notice {name}")
        expected = source.read_bytes()
        if not expected.strip() or (prefix / name).read_bytes() != expected:
            raise ValueError(f"empty or changed notice {name}")


def smoke(path, version):
    verify_checksum(path)
    with tempfile.TemporaryDirectory(prefix="Kakoi 検証 ") as directory:
        root = Path(directory).resolve()
        if ROOT in root.parents:
            raise ValueError("set TMPDIR outside the repository")
        prefix = root / "移動後 prefix"
        unpack(path, version, prefix)
        verify_notices(prefix, ROOT)
        tools = root / "tools"
        tools.mkdir()
        for name in ("opt-19", "llc-19", "cc", "as", "ld"):
            tool = shutil.which(name)
            if not tool:
                raise ValueError(f"missing system tool {name}")
            (tools / name).symlink_to(Path(tool).absolute())
        env = {"PATH": os.pathsep.join([str(prefix / "bin"), str(tools)]), "TMPDIR": directory,
               "LANG": "C.UTF-8", "LD_LIBRARY_PATH": os.getenv("LD_LIBRARY_PATH", "")}

        def run(*cmd, expected=b"", standalone=False):
            p = subprocess.run(cmd, cwd=root, capture_output=True, timeout=60,
                               env={"PATH": "/nonexistent"} if standalone else env)
            if p.returncode or p.stderr or (expected is not None and p.stdout != expected):
                raise RuntimeError(f"{cmd} failed: {p!r}")
            return p.stdout

        source = prefix / "examples/clock.koi"
        if source.read_bytes() != (ROOT / "examples/clock.koi").read_bytes():
            raise ValueError("packaged clock changed")
        for name in ("kakoi", "kakoic"):
            banner = run(name, "--version", expected=None).decode()
            if not banner.startswith(f"{name} {version} | ") or f"| {TARGET} |" not in banner:
                raise ValueError(banner)
        if os.fsencode(prefix / RUNTIME) not in run("kakoi", "doctor", expected=None):
            raise ValueError("wrong runtime selected")
        run("kakoi", "check", source)
        for flag in ("-O2", "--interpret"):
            run("kakoi", "run", source, flag, expected=b"Saku 0\n")
        for kind, marker in [("kir", b"Wrap"), ("llvm-ir", b"@main("), ("asm", b"main:"), ("obj", b"\x7fELF")]:
            out = root / kind
            run("kakoic", source, "--emit", kind, "-o", out)
            if marker not in out.read_bytes():
                raise ValueError(f"invalid {kind} dump")
        exe = root / "時計"
        run("kakoi", "build", source, "-o", exe)
        shutil.rmtree(prefix)
        shutil.rmtree(tools)
        run(exe, standalone=True, expected=b"Saku 0\n")
        print(f"Verified {path.name} in a relocated prefix and executed the standalone clock")


def package(out, installed=None):
    if platform.system() != "Linux" or platform.machine() != "x86_64" or platform.libc_ver()[0] != "glibc":
        raise ValueError(f"packaging requires {TARGET}")
    version = compiler_version()
    out.mkdir(parents=True, exist_ok=True)
    path = out / (basename(version) + ".tar.gz")
    sidecar = path.with_suffix(".sha256")
    if path.exists() or sidecar.exists():
        raise FileExistsError(f"refusing to replace existing output for {path.name}")
    # Keep both files private through the smoke test. Hard links publish
    # without replacing any existing file, including a concurrent build.
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        stage = Path(tmp)
        prefix = stage / "prefix"
        if installed is None:
            env = {**os.environ, "PREFIX": str(prefix)}
            subprocess.run(["sh", "scripts/install.sh"], cwd=ROOT, env=env, check=True)
        else:
            for name in BIN | {RUNTIME}:
                (prefix / name).parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(installed / name, prefix / name)
        shutil.copyfile(ROOT / "docs/install.md", prefix / "INSTALL.md")
        (prefix / "examples").mkdir()
        shutil.copyfile(ROOT / "examples/clock.koi", prefix / "examples/clock.koi")
        for notice in NOTICES:
            shutil.copyfile(ROOT / notice, prefix / notice)
        candidate = stage / path.name
        archive(prefix, version, candidate)
        (stage / sidecar.name).write_text(checksum(candidate), encoding="ascii")
        smoke(candidate, version)
        os.link(stage / sidecar.name, sidecar)
        try:
            os.link(candidate, path)
        except OSError:
            sidecar.unlink()
            raise


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--installed", type=Path, help="reuse the installation tested by check.sh")
    args = parser.parse_args()
    package(args.directory.resolve(), args.installed)
