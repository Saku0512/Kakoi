"""Seal verified candidate files, or publish after an explicit main-branch dispatch."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import sys

from package import BIN, ROOT, RUNTIME, NOTICES, TARGET, basename, checksum, compiler_version, unpack, verify_checksum

sys.path.insert(0, str(ROOT / "tests"))
from compare import verify_report

EVIDENCE = ("versions.log", "compiler.log", "proofs.log", "compare.json", "package.log", "installation.sha256")
DOCUMENTS = ("RELEASE_NOTES.md", "KNOWN_LIMITS.md")
STABLE = r"v(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def revision():
    require(not subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT),
            "candidate requires a clean checkout")
    return subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()


def archive_path(out, version):
    require(re.fullmatch(r"[0-9A-Za-z.+-]+", version), "invalid version")
    return out / (basename(version) + ".tar.gz")


def assets(out, version):
    archive = archive_path(out, version)
    return [archive, archive.with_suffix(".sha256"), out / "candidate.json",
            *(out / name for name in (*EVIDENCE, *DOCUMENTS))]


def inventory(paths):
    for path in paths:
        require(path.is_file() and not path.is_symlink() and path.stat().st_size,
                f"missing or invalid asset {path.name}")
    return "".join(map(checksum, paths))


def verify_bundle(out, version, distribution):
    archive = archive_path(out, version)
    verify_checksum(archive)
    verify_report(json.loads((out / "compare.json").read_text("utf-8")))
    with tempfile.TemporaryDirectory() as tmp:
        prefix = Path(tmp)
        members = unpack(archive, version, prefix)
        actual = "".join(checksum(prefix / name, name) for name in sorted(BIN | {RUNTIME}))
        require(actual == (out / "installation.sha256").read_text("ascii"),
                "archive differs from the tested installation")
        if distribution:
            require(NOTICES <= members, "approved distribution notices required (#18)")
            for name in NOTICES:
                expected = (ROOT / name).read_bytes()
                require(expected.strip() and (prefix / name).read_bytes() == expected,
                        f"missing or changed {name}")


def candidate_files(version, sha):
    metadata = {"revision": sha, "compiler": version, "target": TARGET,
                "language": "0.3.0", "profile": "release", "extensions": []}
    yield "candidate.json", json.dumps(metadata, indent=2) + "\n"
    for name in DOCUMENTS:
        text = (ROOT / "docs" / name).read_text("utf-8")
        yield name, text.replace("@VERSION@", version).replace("@SHA@", sha)


def seal(out, sha):
    require(revision() == sha, "checkout changed during verification")
    version = compiler_version()
    require(not (out / "SHA256SUMS").exists(), "candidate already sealed")
    verify_bundle(out, version, distribution=False)
    for name, contents in candidate_files(version, sha):
        with (out / name).open("x", encoding="utf-8") as dest:
            dest.write(contents)
    contents = inventory(assets(out, version))
    with (out / "SHA256SUMS").open("x", encoding="ascii") as dest:
        dest.write(contents)
    print("Checked candidate", sha, version, TARGET)


def validate(out, sha, tag):
    require(re.fullmatch(STABLE, tag), "expected a stable compiler tag vX.Y.Z")
    version = tag[1:]
    require(compiler_version() == version, "tag differs from the locked compiler version")
    files = assets(out, version)
    sums = out / "SHA256SUMS"
    require(sums.read_text("ascii") == inventory(files), "candidate evidence has changed")
    for name, contents in candidate_files(version, sha):
        require((out / name).read_text("utf-8") == contents, f"wrong revision or contents in {name}")
    verify_bundle(out, version, distribution=True)
    return [*files, sums]


def github(*args):
    return subprocess.check_output(["gh", *args], text=True).strip()


def publish(out, tag, env, gh=github):
    require(env["GITHUB_EVENT_NAME"] == "workflow_dispatch" and env["GITHUB_REF"] == "refs/heads/main",
            "only an explicit dispatch on main can publish")
    sha = env["GITHUB_SHA"]
    require(revision() == sha, "checkout differs from dispatched revision")
    # This digest travels as a job output, independently of the downloaded files.
    sums = out / "SHA256SUMS"
    require(sums.is_file() and not sums.is_symlink() and
            hashlib.sha256(sums.read_bytes()).hexdigest() == env.get("KAKOI_VERIFIED_SUMS"),
            "bundle does not match the verification job")
    files = validate(out, sha, tag)
    repo = env["GITHUB_REPOSITORY"]
    api = f"repos/{repo}"
    existing = gh("api", "--paginate", f"{api}/releases", "--jq", ".[].tag_name")
    require(tag not in existing.splitlines(), "release or draft already exists")
    ref = json.loads(gh("api", f"{api}/git/ref/tags/{tag}"))["object"]
    if ref["type"] == "tag":
        ref = json.loads(gh("api", f"{api}/git/tags/{ref['sha']}"))["object"]
    require(ref["type"] == "commit" and ref["sha"] == sha, "tag must point to the tested revision")
    current = gh("api", f"{api}/git/ref/heads/main", "--jq", ".object.sha")
    require(current == sha, "main moved after dispatch")
    # Create only. No edit, delete, retag or clobber path.
    print(gh("release", "create", tag, "--repo", repo, "--verify-tag", "--title", f"Kakoi {tag}",
             "--notes-file", str(out / "RELEASE_NOTES.md"), *map(str, files)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("seal", "validate", "publish"))
    parser.add_argument("directory", type=Path)
    parser.add_argument("value", help="revision for seal, existing tag for validate or publish")
    args = parser.parse_args()
    if args.action == "seal":
        seal(args.directory, args.value)
    elif args.action == "validate":
        validate(args.directory, revision(), args.value)
    else:
        publish(args.directory, args.value, os.environ)
