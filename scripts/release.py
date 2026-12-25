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

from package import (BIN, ROOT, RUNTIME, TARGET, basename, checksum, compiler_version,
                     unpack, verify_checksum, verify_packaged_sources)

sys.path.insert(0, str(ROOT / "tests"))
from compare import verify_report
import sbom
import provenance
import native_release

EVIDENCE = ("versions.log", "compiler.log", "proofs.log", "compare.json", "package.log", "installation.sha256", "benchmarks.md")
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
    return [archive, archive.with_suffix(".sha256"), out / sbom.NAME, out / "candidate.json",
            *(out / name for name in (*EVIDENCE, *DOCUMENTS))]


def inventory(paths):
    for path in paths:
        require(path.is_file() and not path.is_symlink() and path.stat().st_size,
                f"missing or invalid asset {path.name}")
    return "".join(map(checksum, paths))


def verify_bundle(out, version):
    archive = archive_path(out, version)
    verify_checksum(archive)
    sbom.validate(out / sbom.NAME, archive, version)
    verify_report(json.loads((out / "compare.json").read_text("utf-8")))
    with tempfile.TemporaryDirectory() as tmp:
        prefix = Path(tmp)
        unpack(archive, version, prefix)
        actual = "".join(checksum(prefix / name, name) for name in sorted(BIN | {RUNTIME}))
        require(actual == (out / "installation.sha256").read_text("ascii"),
                "archive differs from the tested installation")
        verify_packaged_sources(prefix, ROOT, version)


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
    verify_bundle(out, version)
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
    verify_bundle(out, version)
    return [*files, sums]


def github(*args):
    return subprocess.check_output(["gh", *args], text=True).strip()


def check_refs(api, tag, sha, gh):
    ref = json.loads(gh("api", f"{api}/git/ref/tags/{tag}"))["object"]
    if ref["type"] == "tag":
        ref = json.loads(gh("api", f"{api}/git/tags/{ref['sha']}"))["object"]
    require(ref["type"] == "commit" and ref["sha"] == sha, "tag must point to the tested revision")
    current = gh("api", f"{api}/git/ref/heads/main", "--jq", ".object.sha")
    require(current == sha, "main moved after dispatch")


def preflight(out, tag, env, gh=github, *, stage=False):
    require(env["GITHUB_EVENT_NAME"] == "workflow_dispatch" and env["GITHUB_REF"] == "refs/heads/main",
            "only an explicit dispatch on main can publish")
    sha = env["GITHUB_SHA"]
    require(revision() == sha, "checkout differs from dispatched revision")
    # This digest travels as a job output, independently of the downloaded files.
    sums = out / "SHA256SUMS"
    require(sums.is_file() and not sums.is_symlink() and
            hashlib.sha256(sums.read_bytes()).hexdigest() == env.get("KAKOI_VERIFIED_SUMS"),
            "bundle does not match the verification job")
    validate(out, sha, tag)
    repo = env["GITHUB_REPOSITORY"]
    api = f"repos/{repo}"
    existing = gh("api", "--paginate", f"{api}/releases", "--jq", ".[].tag_name")
    require(tag not in existing.splitlines(), "release or draft already exists")
    check_refs(api, tag, sha, gh)
    # The independent Debian proof build stays in CI. Ship only the seven
    # packages that passed their own installed archive tests.
    common = [out / name for name in (*EVIDENCE, *DOCUMENTS) if name != "installation.sha256"]
    return native_release.collect(out, tag, env, common, stage=stage)


def check_metadata(item, tag, notes):
    # The API may return CRLF or trim the final line break from --notes-file.
    require(item.get("prerelease") is False and item.get("name") == f"Kakoi {tag}"
            and isinstance(item.get("body"), str)
            and item["body"].replace("\r\n", "\n").rstrip("\n") == notes.rstrip("\n"),
            "draft metadata differs from the tested release")


def draft_snapshot(api, tag, files, notes, gh):
    """Bind the draft and each uploaded asset to a numeric ID across download."""
    def pages(path):
        data = json.loads(gh("api", "--paginate", "--slurp", f"{api}/{path}?per_page=100"))
        return [item for page in data for item in page]

    matches = [item for item in pages("releases") if item["tag_name"] == tag]
    require(len(matches) == 1 and matches[0]["draft"] is True, "expected one private draft")
    check_metadata(matches[0], tag, notes)
    release_id = matches[0]["id"]
    require(type(release_id) is int and release_id > 0, "invalid draft ID")
    expected = {p.name: (p.stat().st_size, "sha256:" + native_release.digest(p)) for p in files}
    ids = {}
    for item in pages(f"releases/{release_id}/assets"):
        name, asset_id = item["name"], item["id"]
        require(type(asset_id) is int and asset_id > 0 and asset_id not in ids.values()
                and name not in ids and item["state"] == "uploaded"
                and expected.get(name) == (item["size"], item.get("digest")),
                f"unexpected draft asset: {name}")
        ids[name] = asset_id
    require(ids.keys() == expected.keys(), "incomplete draft")
    return release_id, ids


def publish(out, tag, env, gh=github):
    files, pairs = preflight(out, tag, env, gh)
    repo, sha = env["GITHUB_REPOSITORY"], env["GITHUB_SHA"]
    sealed = files[-1].read_bytes()
    notes = (out / "RELEASE_NOTES.md").read_text("utf-8")
    provenance.verified(files[-1], repo, sha, provenance.PROVENANCE, gh)
    for archive, document in pairs.values():
        provenance.verify(archive, document, repo, sha, gh)
    msi = next(p for p in files if p.suffix == ".msi")
    provenance.verified(msi, repo, sha, provenance.PROVENANCE, gh)
    require(sealed == files[-1].read_bytes() == inventory(files[:-1]).encode("ascii"),
            "release changed during attestation checks")
    check_refs(f"repos/{repo}", tag, sha, gh)
    # A draft keeps uploads private until every server-side byte is checked.
    # A failed check leaves the draft for explicit investigation, never clobbers it.
    gh("release", "create", tag, "--repo", repo, "--verify-tag", "--draft",
       "--title", f"Kakoi {tag}", "--notes-file", str(out / "RELEASE_NOTES.md"),
       *map(str, files))
    api = f"repos/{repo}"
    snapshot = draft_snapshot(api, tag, files, notes, gh)
    with tempfile.TemporaryDirectory() as tmp:
        downloaded = Path(tmp)
        gh("release", "download", tag, "--repo", repo, "--dir", str(downloaded))
        require({p.name for p in downloaded.iterdir()} == {p.name for p in files},
                "draft release asset set changed")
        for source in files:
            require((downloaded / source.name).read_bytes() == source.read_bytes(),
                    f"draft release asset changed: {source.name}")
        require((downloaded / "SHA256SUMS").read_bytes() == sealed ==
                inventory([downloaded / p.name for p in files[:-1]]).encode("ascii"),
                "draft differs from attested inventory")
    require(draft_snapshot(api, tag, files, notes, gh) == snapshot, "draft changed during download")
    check_refs(api, tag, sha, gh)
    release_id = snapshot[0]
    result = json.loads(gh("api", "--method", "PATCH", f"{api}/releases/{release_id}",
                           "-F", "draft=false"))
    require(result["id"] == release_id and result["tag_name"] == tag and result["draft"] is False,
            "unexpected publication response")
    check_metadata(result, tag, notes)
    print(result["html_url"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("seal", "validate", "preflight", "publish"))
    parser.add_argument("directory", type=Path)
    parser.add_argument("value", help="revision for seal, existing tag for validate or publish")
    args = parser.parse_args()
    if args.action == "seal":
        seal(args.directory, args.value)
    elif args.action == "validate":
        validate(args.directory, revision(), args.value)
    elif args.action == "preflight":
        _, pairs = preflight(args.directory, args.value, os.environ, stage=True)
        native_release.action_outputs(pairs, os.environ["GITHUB_OUTPUT"])
    else:
        publish(args.directory, args.value, os.environ)
