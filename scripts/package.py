"""Build one locked Linux compiler installation and smoke-test the exact tarball."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import tarfile
import tempfile

import walkthrough

ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-unknown-linux-gnu"
BIN = {"bin/kakoi", "bin/kakoic"}
RUNTIME = "lib/kakoi/libkakoi_runtime.a"
# Reviewed bytes, independent of what the checkout and its archive happen to share.
# Update with the upstream notice review described in CONTRIBUTING.md.
NOTICE_SHA256 = {
    "LICENSE": "71980f6cec6e7f50b58d79944f414f4d0d96cb8756dfb12fac88e01deb619443",
    "THIRD_PARTY_NOTICES.md": "3fe038ba558dd276a4b8b8c6522764144d2ce611f57768a4fcfc5ee845876896",
}
NOTICES = set(NOTICE_SHA256)
GUIDE_FILES = {
    "INSTALL.md": "docs/install.md",
    **{name: name for name in walkthrough.FILES},
    **{name: name for name in (
        "examples/reservation.koi",
        "examples/rejected/reservation-reversed.koi",
        "examples/rejected/reservation-empty.koi",
        "examples/rejected/reservation-name.koi",
        "examples/rejected/reservation-swapped-ids.koi",
        "examples/prorated-charge.koi",
        "examples/booking-batch.koi",
        "examples/rejected/prorated-charge-zero-divisor.koi",
        "examples/rejected/prorated-charge-overflow.koi",
        "examples/rejected/prorated-charge-invalid-correction.koi",
        "examples/rejected/booking-batch-duplicate.koi",
        "examples/rejected/booking-batch-unsorted.koi",
        "examples/rejected/booking-batch-index.koi",
        "examples/rejected/booking-batch-invariant.koi",
    )},
}
BATTLE_OUTPUT = (
    b"Turn 1 damage 4 HP 21\n"
    b"Turn 2 damage 6 HP 15\n"
    b"Turn 3 damage 5 HP 10\n"
    b"Turn 4 damage 2 HP 8\n"
    b"Turn 5 damage 1 HP 7\n"
    b"Survived\n"
)
RESERVATION_OUTPUT = (
    b"confirmed 101 7 Saku 540 600\n"
    b"accepted 101 7 Saku 540 600\n"
    b"rejected\n"
    b"rejected\n"
)
PRORATED_CHARGE_OUTPUT = (
    b"rate 2999 cents per 60 minutes\n"
    b"below 92969/60 1549\n"
    b"half 2999/2 1500\n"
    b"above 86971/60 1450\n"
    b"bounds 0 65535\n"
)
BOOKING_BATCH_OUTPUT = (
    b"rooms [101, 205, 410]\n"
    b"original [{600, Saku, 101, 540, 7}, {660, Mina, 205, 600, 8}, "
    b"{780, Alex, 410, 720, 9}]\n"
    b"updated [{600, Saku, 101, 540, 7}, {690, Mina, 205, 600, 8}, "
    b"{780, Alex, 410, 720, 9}]\n"
)
REQUIRED = BIN | NOTICES | {RUNTIME} | set(GUIDE_FILES)
WORKSPACE = {
    "kakoi-cli",
    "kakoi-core",
    "kakoi-llvm",
    "kakoi-platform",
    "kakoi-playground",
    "kakoi-runtime",
}


def compiler_version():
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version=1"], cwd=ROOT)
    packages = json.loads(metadata)["packages"]
    versions = {p["name"]: p["version"] for p in packages}
    if not WORKSPACE <= versions.keys() or len(set(versions.values())) != 1:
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


def verify_cargo_notices(text):
    # Cargo.lock also includes inactive packages. Include build helpers for the target.
    lines = subprocess.check_output(
        ["cargo", "tree", "--locked", "--workspace", "--target", TARGET,
         "--edges", "normal,build", "--prefix", "none", "--no-dedupe",
         "--format", "{p}|{l}"], cwd=ROOT, text=True).splitlines()
    external, local = set(), set()
    for line in filter(None, lines):
        identity, terms = line.rsplit("|", 1)
        name, version, *_ = identity.split()
        if name in WORKSPACE:
            if terms != "MIT":
                raise ValueError(f"unexpected workspace license for {name}")
            local.add(name)
        else:
            external.add((name, version.removeprefix("v"), terms))
    table = text.partition("## Cargo dependencies\n")[2].partition("\n## ")[0]
    listed = re.findall(r"^\| `([^`]+)` \| `([^`]+)` \| `([^`]+)` \|", table, re.M)
    if local != WORKSPACE or sorted(listed) != sorted(external):
        raise ValueError(f"review Cargo notices for {TARGET}: expected {sorted(external)}, found {listed}")


def verify_notices(prefix, checkout):
    for name in NOTICES:
        source = checkout / name
        if source.is_symlink() or not source.is_file():
            raise ValueError(f"missing notice {name}")
        expected = source.read_bytes()
        if not expected.strip() or (prefix / name).read_bytes() != expected:
            raise ValueError(f"empty or changed notice {name}")
        if hashlib.sha256(expected).hexdigest() != NOTICE_SHA256[name]:
            raise ValueError(f"unreviewed notice {name}, see CONTRIBUTING.md")


def verify_packaged_sources(prefix, checkout, version):
    verify_notices(prefix, checkout)
    for name, source in GUIDE_FILES.items():
        if (prefix / name).read_bytes() != (checkout / source).read_bytes():
            raise ValueError(f"changed packaged file {name}")
    guide = (prefix / "INSTALL.md").read_text("utf-8")
    if re.findall(r"^version=(.*)$", guide, re.M) != [version]:
        raise ValueError("installation guide version differs from compiler")


def smoke(path, version):
    verify_checksum(path)
    with tempfile.TemporaryDirectory(prefix="Kakoi 検証 ") as directory:
        root = Path(directory).resolve()
        if ROOT in root.parents:
            raise ValueError("set TMPDIR outside the repository")
        prefix = root / "移動後 prefix"
        unpack(path, version, prefix)
        verify_packaged_sources(prefix, ROOT, version)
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

        walkthrough.verify(prefix, env)
        print(f"Verified both guides, {len(walkthrough.COMMANDS)} transcripts "
              "and English/Japanese JSON parity in the relocated archive")
        source = prefix / "examples/clock.koi"
        for name in ("kakoi", "kakoic"):
            banner = run(name, "--version", expected=None).decode()
            if not banner.startswith(f"{name} {version} | ") or f"| {TARGET} |" not in banner:
                raise ValueError(banner)
        if os.fsencode(prefix / RUNTIME) not in run("kakoi", "doctor", expected=None):
            raise ValueError("wrong runtime selected")
        run("kakoi", "check", source)
        for flag in ("-O2", "--interpret"):
            run("kakoi", "run", source, flag, expected=b"Saku 0\n")
        battle = prefix / "examples/battle.koi"
        run("kakoi", "check", battle)
        for flag in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
            run("kakoi", "run", battle, "--seed", "2026", flag, expected=BATTLE_OUTPUT)
        reservation = prefix / "examples/reservation.koi"
        run("kakoi", "fmt", "--check", reservation)
        for flag in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
            run("kakoi", "run", reservation, flag, expected=RESERVATION_OUTPUT)
        for name, code in (
            ("reservation-reversed.koi", "ConstraintViolation"),
            ("reservation-empty.koi", "ConstraintViolation"),
            ("reservation-name.koi", "ConstraintViolation"),
            ("reservation-swapped-ids.koi", "WrongType"),
        ):
            rejected = prefix / "examples/rejected" / name
            result = subprocess.run(
                ["kakoi", "check", rejected, "--diagnostic-format=json"],
                cwd=root, capture_output=True, timeout=60, env=env,
            )
            records = [json.loads(line) for line in result.stderr.splitlines()]
            count = 2 if name == "reservation-swapped-ids.koi" else 1
            if (result.returncode != 1 or result.stdout or not result.stderr.endswith(b"\n")
                    or [record["code"] for record in records] != [code] * count):
                raise RuntimeError(f"invalid reservation diagnostic: {result!r}")
        for name, expected in (
            ("prorated-charge.koi", PRORATED_CHARGE_OUTPUT),
            ("booking-batch.koi", BOOKING_BATCH_OUTPUT),
        ):
            scenario = prefix / "examples" / name
            run("kakoi", "fmt", "--check", scenario)
            for flag in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
                run("kakoi", "run", scenario, flag, expected=expected)
        for name, code in (
            ("prorated-charge-zero-divisor.koi", "ZeroDivisor"),
            ("prorated-charge-overflow.koi", "ConstraintViolation"),
            ("prorated-charge-invalid-correction.koi", "InvalidCorrection"),
            ("booking-batch-duplicate.koi", "ConstraintViolation"),
            ("booking-batch-unsorted.koi", "ConstraintViolation"),
            ("booking-batch-index.koi", "ConstraintViolation"),
            ("booking-batch-invariant.koi", "ConstraintViolation"),
        ):
            rejected = prefix / "examples/rejected" / name
            diagnostics = []
            for flag in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
                result = subprocess.run(
                    ["kakoi", "run", rejected, flag, "--diagnostic-format=json"],
                    cwd=root, capture_output=True, timeout=60, env=env,
                )
                if (result.returncode != 1 or result.stdout or not result.stderr.endswith(b"\n")
                        or json.loads(result.stderr)["code"] != code):
                    raise RuntimeError(f"invalid v0.4 diagnostic: {result!r}")
                diagnostics.append(result.stderr)
            if len(set(diagnostics)) != 1:
                raise RuntimeError(f"v0.4 diagnostic differs by execution mode: {name}")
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
        print(f"Verified {path.name} in a relocated prefix, replayed the seeded battle "
              "and executed the standalone clock")


def package(out, installed=None):
    import sbom
    if platform.system() != "Linux" or platform.machine() != "x86_64" or platform.libc_ver()[0] != "glibc":
        raise ValueError(f"packaging requires {TARGET}")
    version = compiler_version()
    verify_cargo_notices((ROOT / "THIRD_PARTY_NOTICES.md").read_text("utf-8"))
    out.mkdir(parents=True, exist_ok=True)
    path = out / (basename(version) + ".tar.gz")
    sidecar = path.with_suffix(".sha256")
    sbom_path = out / sbom.NAME
    if path.exists() or sidecar.exists() or sbom_path.exists():
        raise FileExistsError(f"refusing to replace existing output for {path.name}")
    # Keep all outputs private through the smoke test and SBOM validation. Hard links publish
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
        for name, source in GUIDE_FILES.items():
            (prefix / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / source, prefix / name)
        for notice in NOTICES:
            shutil.copyfile(ROOT / notice, prefix / notice)
        candidate = stage / path.name
        archive(prefix, version, candidate)
        (stage / sidecar.name).write_text(checksum(candidate), encoding="ascii")
        smoke(candidate, version)
        sbom.write(stage / sbom.NAME, candidate, version)
        sbom.validate(stage / sbom.NAME, candidate, version)
        os.link(stage / sidecar.name, sidecar)
        try:
            os.link(stage / sbom.NAME, sbom_path)
            os.link(candidate, path)
        except OSError:
            sidecar.unlink()
            sbom_path.unlink(missing_ok=True)
            raise


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--installed", type=Path, help="reuse the installation tested by check.sh")
    args = parser.parse_args()
    package(args.directory.resolve(), args.installed)
