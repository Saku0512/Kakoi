"""Bind the seven relocated package tests to the bytes transferred by Actions."""
import hashlib
import json
import os
from pathlib import Path

import native_dist as dist
import windows_msi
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


def collect(out, tag, env, evidence, *, stage=False):
    """Derive the public inventory independently before and after signing."""
    from package import checksum
    import sbom

    sha, repo = env["GITHUB_SHA"], env["GITHUB_REPOSITORY"]
    directories = packages(out.parent / "native", tag[1:], sha, env)
    public = out.parent / "manifests"
    files = list(evidence)
    targets = {}
    pairs = {}
    if stage:
        public.mkdir()
    require(public.is_dir() and not public.is_symlink(), "missing release manifests")
    for target, directory in directories.items():
        stem = directory.name
        archive = directory / (stem + (".zip" if target.endswith("windows-msvc") else ".tar.gz"))
        document = directory / (stem + ".sbom.spdx.json")
        sbom.validate_schema(json.loads(document.read_bytes()))
        pairs[SLOTS[target]] = (archive, document)
        parts = sorted(directory.iterdir())
        files.extend(parts)
        targets[target] = {
            "archive": archive.name, "sbom": document.name,
            "sha256": {p.name: digest(p) for p in parts},
            "attestations": {
                p.name: f"https://api.github.com/repos/{repo}/attestations/sha256:{digest(p)}"
                for p in (archive, document)
            },
        }
    installer = out.parent / "installer"
    require(installer.is_dir() and not installer.is_symlink() and
            env["KAKOI_INSTALLER_RECEIPT"] == sha + ":" + receipt(installer),
            "missing or changed installer transfer")
    msi, metadata = windows_msi.verify(installer, directories[windows_msi.TARGET])
    msi_sidecar = installer / (msi.name + ".sha256")
    files.extend((msi, msi_sidecar, metadata))
    bootstrap = dist.ROOT / "site" / "install.sh"
    require(bootstrap.is_file() and not bootstrap.is_symlink() and bootstrap.stat().st_size,
            "missing reviewed public bootstrap")
    files.append(bootstrap)
    index = public / "candidate.json"
    sums = public / "SHA256SUMS"
    files.append(index)
    require(len({p.name for p in files}) == len(files), "ambiguous release asset name")
    data = dist.json_bytes({"schema": 2, "tag": tag, "compiler": tag[1:], "revision": sha,
                            "repository": repo, "language": "0.3.0", "profile": "release",
                            "extensions": [], "targets": targets,
                            "installers": {"posix": {"script": bootstrap.name,
                                "sha256": digest(bootstrap), "site": "/Kakoi/install.sh"},
                                "windows_x64": {
                                "msi": msi.name, "metadata": metadata.name,
                                "sha256": {p.name: digest(p) for p in (msi, msi_sidecar, metadata)},
                                "sbom": targets[windows_msi.TARGET]["sbom"],
                                "attestation": f"https://api.github.com/repos/{repo}/attestations/sha256:{digest(msi)}",
                                "code_signing": "unsigned"}}})
    if stage:
        index.write_bytes(data)
    require(index.is_file() and not index.is_symlink() and index.read_bytes() == data,
            "changed release index")
    expected = "".join(checksum(p) for p in files).encode("ascii")
    if stage:
        sums.write_bytes(expected)
    require(set(public.iterdir()) == {index, sums} and sums.is_file() and not sums.is_symlink()
            and sums.read_bytes() == expected, "changed release checksums")
    return [*files, sums], pairs


def action_outputs(pairs, path):
    with open(path, "a", encoding="utf-8") as stream:
        for slot, (archive, document) in pairs.items():
            print(f"{slot}={archive}", file=stream)
            print(f"{slot}_sbom={document}", file=stream)
        archive = pairs["windows"][0]
        print(f"msi={archive.parents[3] / 'installer' / windows_msi.name(archive.stem)}", file=stream)


if __name__ == "__main__":
    import package
    root = Path(os.environ["RUNNER_TEMP"])
    directories = packages(root / "native", package.compiler_version(), os.environ["GITHUB_SHA"], os.environ)
    installer = root / "installer"
    require(os.environ["KAKOI_INSTALLER_RECEIPT"] == os.environ["GITHUB_SHA"] + ":" + receipt(installer),
            "installer transfer differs from test receipt")
    windows_msi.verify(installer, directories[windows_msi.TARGET])
    print("Matched seven distributions and MSI to native test receipts")
