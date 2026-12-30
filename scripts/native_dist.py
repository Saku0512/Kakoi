"""Build and verify one native Kakoi distribution on its target host.

The output is one directory named for the compiler version and exact Rust
target triple. Rename of the fully checked directory is the publication step.
"""
import argparse
from datetime import datetime, timezone
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile

import native_install as installer
from package import WORKSPACE
from spdx_inventory import (SHIPPED_WORKSPACE, cargo_external_refs, cargo_key,
                            check_cargo_graph, check_cargo_purls, check_file_checksums,
                            file_checksums, paired_dependencies_ref, parse_cargo_tree, reachable,
                            require_crates_io, resolved_cargo_graph, source_info,
                            spdx_license_expression)


ROOT = Path(__file__).resolve().parents[1]
SYSTEM = {
    "x86_64-unknown-linux-gnu": ("LLVM 19 opt/llc", "GCC, binutils, glibc headers",
                                      "glibc and libgcc; x86-64 Linux"),
    "aarch64-unknown-linux-gnu": ("LLVM 19 opt/llc", "GCC, binutils, glibc headers",
                                       "glibc and libgcc; ARM64 Linux"),
    "x86_64-unknown-linux-musl": ("LLVM 19 opt/llc", "GCC, binutils, musl headers",
                                       "musl and compiler support libraries; x86-64 Linux"),
    "aarch64-unknown-linux-musl": ("LLVM 19 opt/llc", "GCC, binutils, musl headers",
                                        "musl and compiler support libraries; ARM64 Linux"),
    "x86_64-apple-darwin": ("LLVM 19 opt/llc", "Xcode Command Line Tools clang and macOS SDK",
                                "macOS libSystem; Intel macOS deployment baseline of the build"),
    "aarch64-apple-darwin": ("LLVM 19 opt/llc", "Xcode Command Line Tools clang and macOS SDK",
                                 "macOS libSystem; Apple Silicon deployment baseline of the build"),
    "x86_64-pc-windows-msvc": ("LLVM 19 opt.exe/llc.exe",
                                   "LLVM 19 clang.exe, MSVC toolchain and Windows SDK",
                                   "Windows system libraries and Universal CRT/MSVC runtime"),
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def json_bytes(value):
    return (json.dumps(value, sort_keys=True, indent=2, ensure_ascii=False) + "\n").encode()


def sha(data):
    return hashlib.sha256(data).hexdigest()


def observed_version(command, pattern, accept_nonzero=False):
    if command is None:
        return {"version": None, "evidence": "not observable on this target"}
    try:
        result = subprocess.run(command, capture_output=True, text=True, errors="replace",
                                timeout=10, check=False)
    except (OSError, subprocess.TimeoutExpired):
        return {"version": None, "evidence": "command unavailable: " + command[0]}
    output = (result.stdout + "\n" + result.stderr).strip()[:2048]
    match = re.search(pattern, output, re.I) if pattern and (result.returncode == 0 or accept_nonzero) else None
    return {"version": match.group(1) if match else None,
            "evidence": output or "command returned no version"}


def windows_toolchain_observations():
    """Ask clang which linker and SDK paths it would use for a Windows link."""
    unknown_linker = {"version": None, "evidence": "MSVC linker not identified by clang -###"}
    unknown_sdk = {"version": None, "evidence": "Windows SDK not identified by clang -###"}
    try:
        probe = subprocess.run(["clang.exe", "-###", "-x", "c", "-", "-o", "kakoi-link-probe.exe"],
                               input="", capture_output=True, text=True, errors="replace",
                               timeout=10, check=False)
    except (OSError, subprocess.TimeoutExpired):
        return unknown_linker, unknown_sdk
    if probe.returncode:
        return unknown_linker, unknown_sdk
    output = probe.stdout + "\n" + probe.stderr
    paths = set(re.findall(r'"([^"\r\n]*[\\/](?:link|lld-link)\.exe)"', output, re.I))
    linker = unknown_linker
    if len(paths) == 1:
        path = next(iter(paths)).replace("\\\\", "\\")
        if Path(path).is_file():
            # MSVC link /? prints its version and help even when it exits nonzero.
            linker = observed_version([path, "/?"],
                                      r"^Microsoft \(R\) Incremental Linker Version\s+(\d+(?:\.\d+)+)",
                                      accept_nonzero=True)
    versions = set(re.findall(r"Windows Kits[\\/]+10[\\/]+Lib[\\/]+(\d+(?:\.\d+)+)[\\/]", output, re.I))
    sdk = ({"version": next(iter(versions)),
            "evidence": "clang -### Windows Kits/10/Lib/" + next(iter(versions))}
           if len(versions) == 1 else unknown_sdk)
    return linker, sdk


def system_observations(target, products):
    """Record host observations, leaving unavailable SDK/library versions explicit."""
    llvm_bin = os.environ.get("KAKOI_LLVM_BIN")
    candidates = ([str(Path(llvm_bin) / "opt"), str(Path(llvm_bin) / "opt.exe")]
                  if llvm_bin else []) + ["opt-19", "opt", "opt.exe"]
    executable = next((tool for tool in candidates if shutil.which(tool)), None)
    llvm = observed_version([executable, "--version"] if executable else None,
                            r"LLVM version\s+(\d+(?:\.\d+)+)")
    if target.endswith("windows-msvc"):
        linker, sdk = windows_toolchain_observations()
    else:
        linker_cmd = (["xcrun", "ld", "-v"] if "apple-darwin" in target else ["ld", "--version"])
        linker = observed_version(linker_cmd, r"(?:version\s+|\b)(\d+(?:\.\d+)+)")
    if "apple-darwin" in target:
        sdk = observed_version(["xcrun", "--show-sdk-version"], r"(\d+(?:\.\d+)+)")
        runtime = observed_version(["otool", "-L", str(products / "kakoi")],
                                   r"libSystem\.B\.dylib.*compatibility version\s+(\d+(?:\.\d+)+)")
        linkage = observed_version(["otool", "-L", str(products / "kakoi")], None)
    elif target.endswith("windows-msvc"):
        runtime = {"version": None, "evidence": "Windows DLL versions require destination inspection"}
        linkage = {"version": None, "evidence": "Windows DLL inventory requires destination inspection"}
    elif "linux-gnu" in target:
        sdk = {"version": None, "evidence": "no single Linux SDK version"}
        runtime = observed_version(["getconf", "GNU_LIBC_VERSION"], r"glibc\s+(\d+(?:\.\d+)+)")
        linkage = observed_version(["ldd", str(products / "kakoi")], None)
    else:
        sdk = {"version": None, "evidence": "no single Linux SDK version"}
        runtime = observed_version(["ldd", "--version"], r"Version\s+(\d+(?:\.\d+)+)")
        linkage = observed_version(["ldd", str(products / "kakoi")], None)
    return {"llvm": llvm, "linker": linker, "sdk": sdk,
            "runtime_libraries": runtime, "linkage": linkage}


def check_system_observations(observations):
    if (set(observations) != {"llvm", "linker", "sdk", "runtime_libraries", "linkage"} or
            any(set(value) != {"version", "evidence"} or
                (value["version"] is not None and not re.fullmatch(r"\d+(?:\.\d+)+", value["version"])) or
                not isinstance(value["evidence"], str) or not value["evidence"] or
                (value["version"] is not None and value["version"] not in value["evidence"])
                for value in observations.values())):
        raise ValueError("invalid observed system requirements")
    if observations["llvm"]["version"] and not observations["llvm"]["version"].startswith("19."):
        raise ValueError("qualified LLVM version is not 19")


def reviewed_cargo():
    text = (ROOT / "THIRD_PARTY_NOTICES.md").read_text("utf-8")
    rows = []
    for section in ("Cargo dependencies", "Windows Cargo dependencies"):
        table = text.partition(f"## {section}\n")[2].partition("\n## ")[0]
        rows.extend(re.findall(r"^\| `([^`]+)` \| `([^`]+)` \| `([^`]+)` \| (.+) \|$",
                               table, re.M))
    result = {(name, version): (license_id, copyright_text)
              for name, version, license_id, copyright_text in rows}
    require(rows and len(rows) == len(result), "missing or duplicate reviewed Cargo notices")
    return result


def check_reviewed_cargo(rows):
    notices = reviewed_cargo()
    lock = {(p["name"], p["version"]): p for p in
            tomllib.loads((ROOT / "Cargo.lock").read_text("utf-8"))["package"]}
    for row in rows:
        key = (row["name"], row["version"])
        entry = lock.get(key, {})
        require(notices.get(key) == (row["license"], row["copyright"]) and
                entry.get("checksum") == row["source_sha256"],
                f"unreviewed Cargo source or license: {key}")
        require_crates_io(entry.get("source"))


def cargo_inventory(target):
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version=1", "--filter-platform", target],
        cwd=ROOT))
    tree = subprocess.check_output(
        ["cargo", "tree", "--locked", "--workspace", "--target", target,
         "--edges", "normal,build", "--prefix", "depth", "--no-dedupe",
         "--format", "{p}|{l}|{f}"], cwd=ROOT, text=True)
    active, features, visible_pairs = parse_cargo_tree(tree)
    target_cfg = set(subprocess.check_output(
        ["rustc", "--print", "cfg", "--target", target], cwd=ROOT, text=True).splitlines())
    graph = resolved_cargo_graph(metadata, set(active), features, WORKSPACE, target,
                                 visible_pairs, target_cfg)
    shipped = {key for key in graph["roots"] if key.split("@", 1)[0] in SHIPPED_WORKSPACE}
    normal = reachable(shipped, graph["edges"], normal_only=True)
    known = {(p["name"], p["version"]): p for p in metadata["packages"]}
    lock = {(p["name"], p["version"]): p for p in
            tomllib.loads((ROOT / "Cargo.lock").read_text("utf-8"))["package"]}
    notices = reviewed_cargo()
    require({name for name, _ in active if name in WORKSPACE} == WORKSPACE,
            "incomplete workspace dependency graph")
    rows = []
    for (name, version), license_id in sorted(active.items()):
        p = known.get((name, version))
        require(p is not None and p["license"] == license_id, f"unresolved Cargo license: {name}")
        if name in WORKSPACE:
            require(license_id == "MIT" and p["source"] is None,
                    f"unexpected workspace package: {name}")
            continue
        notice = notices.get((name, version))
        locked = lock.get((name, version), {})
        require(notice is not None and notice[0] == license_id and
                p["source"] == locked.get("source") and
                re.fullmatch(r"[0-9a-f]{64}", locked.get("checksum", "")),
                f"review external Cargo dependency and notice: {name} {version}")
        require_crates_io(p["source"])
        rows.append({"name": name, "version": version, "license": license_id,
                     "copyright": notice[1], "source_sha256": locked["checksum"],
                     "scope": "normal" if cargo_key(name, version) in normal else "build-only"})
    versions = {known[(n, v)]["version"] for n, v in active if n in WORKSPACE}
    check_cargo_graph(graph, rows, {(n, v) for n, v in active if n in WORKSPACE}, target)
    check_reviewed_cargo(rows)
    return rows, versions, graph


def notices(target, rust_version, rows):
    reviewed = (ROOT / "THIRD_PARTY_NOTICES.md").read_text("utf-8")
    section = reviewed.partition("## Common MIT permission text\n")[2].partition("\n## Unicode data")[0]
    mit = section.partition("````text\n")[2].partition("\n````")[0]
    unicode = reviewed.partition("## Unicode data used by unicode-width\n")[2].partition(
        "\n## compiler_builtins")[0]
    require(mit.startswith("Permission is hereby granted") and "THE SOFTWARE IS PROVIDED" in mit,
            "missing reviewed MIT redistribution terms")
    included_unicode = [row for row in rows if row["name"] == "unicode-width"]
    require(not included_unicode or
            (len(included_unicode) == 1 and included_unicode[0]["version"] == "0.2.3" and
             "UNICODE LICENSE V3" in unicode and "Unicode 18.0.0" in unicode),
            "review Unicode redistribution terms for the selected version")
    lines = ["# Native Kakoi distribution notices", "", f"Target: `{target}`.",
             f"Rust standard library bundled in the static runtime: `{rust_version}`.",
             "Kakoi's own MIT license is in LICENSE. This file lists the locked Cargo",
             "normal and build dependencies selected for this target; build-only crates",
             "are listed as well and are not necessarily linked into the executable.", "",
             "| Package | Version | Scope | Declared license | Copyright notice |",
             "| --- | --- | --- | --- | --- |"]
    for row in rows:
        lines.append(f"| `{row['name']}` | `{row['version']}` | `{row['scope']}` | "
                     f"`{row['license']}` | {row['copyright']} |")
    lines += ["", "The corresponding crate archives and their license files are at",
              "`https://crates.io/crates/NAME/VERSION`. Rust standard library and",
              "compiler-builtins license and copyright information for the recorded",
              "toolchain version is at `https://github.com/rust-lang/rust/tree/" + rust_version + "`.",
              "The static runtime may include Rust standard library objects; no exact",
              "object-level component inventory is asserted. The SPDX document records",
              "the Rust standard library as a single component.", "",
              "LLVM, linkers, SDKs, C libraries and other system components are external",
              "and are listed in the target dependency metadata; they are not bundled.", ""]
    lines += ["## Reviewed MIT permission text", "", "````text", mit, "````", ""]
    if included_unicode:
        lines += ["## Unicode data used by unicode-width", unicode.strip(), ""]
    return "\n".join(lines).encode("utf-8")


def banner(binary, name, version, target):
    line = subprocess.check_output([str(binary), "--version"], text=True).strip()
    require(line.startswith(f"{name} {version} | ") and f"| {target} |" in line,
            f"binary version/target mismatch: {line}")


def payload(products, version, target, revision, rust_version, rows):
    suffix = ".exe" if target.endswith("windows-msvc") else ""
    archive = "kakoi_runtime.lib" if suffix else "libkakoi_runtime.a"
    paths = {f"bin/kakoi{suffix}": products / ("kakoi" + suffix),
             f"bin/kakoic{suffix}": products / ("kakoic" + suffix),
             f"lib/kakoi/{archive}": products / archive,
             "LICENSE": ROOT / "LICENSE", "INSTALL.md": ROOT / "docs/native_distribution.md",
             "install.py": ROOT / "scripts/native_install.py",
             **{name: ROOT / name for name in installer.EXAMPLES}}
    for name, path in paths.items():
        require(path.is_file() and not path.is_symlink() and path.stat().st_size > 0,
                f"missing product: {name}")
    for name in ("kakoi", "kakoic"):
        banner(products / (name + suffix), name, version, target)
    files = {name: path.read_bytes() for name, path in paths.items()}
    files["NOTICES.md"] = notices(target, rust_version, rows)
    require(set(files) == installer.expected_files(target), "wrong product inventory")
    files["manifest.json"] = json_bytes({"schema": 1, "version": version, "target": target,
                                         "revision": revision,
                                         "files": {name: sha(data) for name, data in sorted(files.items())}})
    return files


def archive_name(version, target, revision):
    return f"kakoi-{version}+g{revision[:12]}-{target}"


def accepted_rust_hosts(target):
    alpine = {"x86_64-unknown-linux-musl": "x86_64-alpine-linux-musl",
              "aarch64-unknown-linux-musl": "aarch64-alpine-linux-musl"}
    return {target, alpine.get(target)} - {None}


def archive_bytes(name, target, files):
    result = io.BytesIO()
    if target.endswith("windows-msvc"):
        with zipfile.ZipFile(result, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zip_out:
            for path, data in sorted(files.items()):
                entry = zipfile.ZipInfo(f"{name}/{path}", (1980, 1, 1, 0, 0, 0))
                entry.compress_type = zipfile.ZIP_DEFLATED
                entry.create_system = 3
                entry.external_attr = 0o100644 << 16
                zip_out.writestr(entry, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
    else:
        with gzip.GzipFile("", "wb", fileobj=result, mtime=0) as zipped:
            with tarfile.open(fileobj=zipped, mode="w|") as tar_out:
                for path, data in sorted(files.items()):
                    entry = tarfile.TarInfo(f"{name}/{path}")
                    entry.mode = 0o755 if path.startswith("bin/") or path == "install.py" else 0o644
                    entry.size = len(data)
                    tar_out.addfile(entry, io.BytesIO(data))
    return result.getvalue()


def archive_contents(archive, name, target):
    result = {}
    wanted = installer.expected_files(target) | {"manifest.json"}
    if target.endswith("windows-msvc"):
        with zipfile.ZipFile(archive) as zipped:
            for entry in zipped.infolist():
                root, slash, path = entry.filename.partition("/")
                require(root == name and slash and path in wanted and path not in result
                        and not entry.is_dir() and entry.create_system == 3
                        and entry.external_attr >> 16 == 0o100644,
                        f"unexpected ZIP entry: {entry.filename}")
                result[path] = zipped.read(entry)
    else:
        with tarfile.open(archive, "r:gz") as tar_in:
            for entry in tar_in:
                root, slash, path = entry.name.partition("/")
                mode = 0o755 if path.startswith("bin/") or path == "install.py" else 0o644
                require(root == name and slash and path in wanted and path not in result
                        and entry.isfile() and entry.mode == mode,
                        f"unexpected tar entry: {entry.name}")
                result[path] = tar_in.extractfile(entry).read()
    require(set(result) == wanted and all(result.values()), "missing or empty archive member")
    return result


def sbom(name, target, version, revision, rust_version, data, files, rows, graph):
    now = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    check_cargo_graph(graph, rows, {(root, version) for root in WORKSPACE}, target)
    packages = [{"SPDXID": "SPDXRef-Distribution", "name": name, "versionInfo": version,
                 "downloadLocation": "NOASSERTION", "filesAnalyzed": True,
                 "licenseDeclared": "NOASSERTION", "licenseConcluded": "NOASSERTION",
                 "licenseComments": "This archive contains Kakoi MIT and separately licensed dependencies; no single package license is declared or concluded. See LICENSE and NOTICES.md.",
                 "supplier": "Person: Saku0512", "sourceInfo": source_info(revision),
                 "externalRefs": paired_dependencies_ref(name),
                 "copyrightText": "Copyright (c) 2026 Saku0512 and third-party contributors",
                 "primaryPackagePurpose": "ARCHIVE", "packageFileName": name + (".zip" if target.endswith("windows-msvc") else ".tar.gz"),
                 "checksums": [{"algorithm": "SHA256", "checksumValue": sha(data)}]},
                {"SPDXID": "SPDXRef-Rust-std", "name": "rust-std", "versionInfo": rust_version,
                 "downloadLocation": "NOASSERTION", "filesAnalyzed": False,
                 "licenseDeclared": "MIT OR Apache-2.0", "licenseConcluded": "NOASSERTION",
                 "licenseComments": "Declared by the reviewed Rust notices; exact linked objects are not individually concluded.",
                 "sourceInfo": f"Rust source tag {rust_version}; exact source commit not asserted",
                 "copyrightText": "NOASSERTION"}]
    relationships = [{"spdxElementId": "SPDXRef-DOCUMENT", "relationshipType": "DESCRIBES",
                      "relatedSpdxElement": "SPDXRef-Distribution"}]
    ids = {cargo_key(root, version): "SPDXRef-Workspace-" + root for root in WORKSPACE}
    shipped_keys = {cargo_key(root, version) for root in SHIPPED_WORKSPACE}
    shipped_graph = reachable(shipped_keys, graph["edges"])
    for index, row in enumerate(rows):
        sid = f"SPDXRef-Cargo-{index}"
        ids[cargo_key(row["name"], row["version"])] = sid
        packages.append({"SPDXID": sid, "name": row["name"], "versionInfo": row["version"],
                         "downloadLocation": f"https://crates.io/crates/{row['name']}/{row['version']}",
                         "filesAnalyzed": False,
                         "licenseDeclared": spdx_license_expression(row["license"]),
                         "licenseConcluded": "NOASSERTION",
                         "licenseComments": "SPDX expression normalizes the reviewed Cargo metadata declaration; no independent license conclusion is asserted.",
                         "sourceInfo": f"Cargo.lock crate archive SHA-256 {row['source_sha256']}",
                         "copyrightText": row["copyright"].replace("<br>", "\n"),
                         "checksums": [{"algorithm": "SHA256", "checksumValue": row["source_sha256"]}],
                         "externalRefs": cargo_external_refs(row["name"], row["version"])})
    for component in sorted(WORKSPACE):
        sid = "SPDXRef-Workspace-" + component
        packages.append({"SPDXID": sid, "name": component, "versionInfo": version,
                         "downloadLocation": "NOASSERTION", "filesAnalyzed": False,
                         "licenseDeclared": "MIT", "licenseConcluded": "MIT",
                         "licenseComments": "Workspace Cargo manifests and bundled LICENSE both declare MIT.",
                         "supplier": "Person: Saku0512", "sourceInfo": source_info(revision),
                         "copyrightText": "Copyright (c) 2026 Saku0512"})
        if component in SHIPPED_WORKSPACE or cargo_key(component, version) not in shipped_graph:
            relationships.append({"spdxElementId": "SPDXRef-Distribution",
                                  "relationshipType": "DEPENDS_ON" if component in SHIPPED_WORKSPACE
                                  else "HAS_PREREQUISITE", "relatedSpdxElement": sid,
                                  **({"comment": "Qualified workspace member; not shipped as an executable"}
                                     if component not in SHIPPED_WORKSPACE else {})})
    for edge in graph["edges"]:
        relationships.append({"spdxElementId": ids[edge["from"]],
                              "relationshipType": "DEPENDS_ON" if edge["kind"] == "normal"
                              else "HAS_PREREQUISITE", "relatedSpdxElement": ids[edge["to"]],
                              **({"comment": "Build-time dependency, not a separate shipped file"}
                                 if edge["kind"] == "build" else {})})
    records = []
    for index, (path, contents) in enumerate(sorted(files.items())):
        sid = f"SPDXRef-File-{index}"
        records.append({"SPDXID": sid, "fileName": "./" + path,
                        "checksums": file_checksums(contents),
                        "licenseConcluded": "NOASSERTION", "copyrightText": "NOASSERTION"})
        relationships.append({"spdxElementId": "SPDXRef-Distribution",
                              "relationshipType": "CONTAINS", "relatedSpdxElement": sid})
        if path in ("bin/kakoi", "bin/kakoic", "bin/kakoi.exe", "bin/kakoic.exe"):
            relationships.append({"spdxElementId": sid, "relationshipType": "GENERATED_FROM",
                                  "relatedSpdxElement": "SPDXRef-Workspace-kakoi-cli"})
        if path.startswith("lib/kakoi/"):
            relationships.append({"spdxElementId": sid, "relationshipType": "GENERATED_FROM",
                                  "relatedSpdxElement": "SPDXRef-Workspace-kakoi-runtime"})
            relationships.append({"spdxElementId": sid, "relationshipType": "STATIC_LINK",
                                  "relatedSpdxElement": "SPDXRef-Rust-std"})
    return {"spdxVersion": "SPDX-2.3", "dataLicense": "CC0-1.0",
            "SPDXID": "SPDXRef-DOCUMENT", "name": name,
            "documentNamespace": f"https://github.com/Saku0512/Kakoi/spdxdocs/{name}-{sha(data)}",
            "creationInfo": {"created": now, "creators": ["Tool: kakoi-native-dist-1.2"]},
            "documentDescribes": ["SPDXRef-Distribution"], "packages": packages,
            "files": records, "relationships": relationships,
            "comment": f"Exact target {target}, release profile; system tools and libraries are described in the paired {name}.dependencies.json. "
                       "Cargo edges are direct and target-filtered; exact object-level linkage is not asserted."}


def verify(directory, expected_target=None):
    require(directory.is_dir() and not directory.is_symlink(), "missing package directory")
    target = expected_target or installer.host_target()
    require(target in SYSTEM, "unsupported package target")
    name = directory.name
    suffix = ".zip" if target.endswith("windows-msvc") else ".tar.gz"
    required = {name + suffix, name + ".sha256", name + ".sbom.spdx.json",
                name + ".dependencies.json", name + ".NOTICES.md"}
    require({p.name for p in directory.iterdir()} == required and
            all(p.is_file() and not p.is_symlink() for p in directory.iterdir()),
            "missing or extra distribution metadata")
    archive = directory / (name + suffix)
    data = archive.read_bytes()
    require((directory / (name + ".sha256")).read_text("ascii") == f"{sha(data)}  {archive.name}\n",
            "archive SHA-256 or name mismatch")
    files = archive_contents(archive, name, target)
    manifest = json.loads(files["manifest.json"])
    require(set(manifest) == {"schema", "target", "version", "revision", "files"} and
            manifest["schema"] == 1 and manifest["target"] == target and
            isinstance(manifest["revision"], str) and
            re.fullmatch(r"[0-9a-f]{40}", manifest["revision"]) and
            name == archive_name(manifest["version"], target, manifest["revision"]) and
            manifest["files"] == {path: sha(contents) for path, contents in files.items()
                                  if path != "manifest.json"}, "invalid archive inventory")
    require((directory / (name + ".NOTICES.md")).read_bytes() == files["NOTICES.md"],
            "notice does not match archive")
    # Git's Windows checkout converts line endings before the native job seals the archive.
    require(files["LICENSE"].replace(b"\r\n", b"\n") ==
            (ROOT / "LICENSE").read_bytes().replace(b"\r\n", b"\n"),
            "bundled LICENSE differs from reviewed source")
    info = json.loads((directory / (name + ".dependencies.json")).read_bytes())
    require(set(info) == {"schema", "name", "version", "target", "revision", "archive_sha256",
                          "notices_sha256", "sbom_sha256", "rust_version", "rust_host", "system", "cargo",
                          "cargo_graph", "system_observations"} and
            info["schema"] == 2 and info["name"] == name and
            info["version"] == manifest["version"] and info["target"] == target and
            info["revision"] == manifest["revision"] and
            info["rust_host"] in accepted_rust_hosts(target) and
            info["archive_sha256"] == sha(data) and
            info["notices_sha256"] == sha(files["NOTICES.md"]) and
            info["system"] == dict(zip(("llvm", "linker", "runtime"), SYSTEM[target])) and
            isinstance(info["cargo"], list) and
            len(info["cargo"]) == len({(r["name"], r["version"]) for r in info["cargo"]}) and
            all(set(row) == {"name", "version", "license", "copyright", "source_sha256", "scope"}
                and row["scope"] in ("normal", "build-only")
                for row in info["cargo"]), "invalid target dependency inventory")
    check_system_observations(info["system_observations"])
    check_reviewed_cargo(info["cargo"])
    check_cargo_graph(info["cargo_graph"], info["cargo"],
                      {(root, manifest["version"]) for root in WORKSPACE}, target)
    require(files["NOTICES.md"] == notices(target, info["rust_version"], info["cargo"]),
            "unverified dependency/license notice")
    sbom_data = (directory / (name + ".sbom.spdx.json")).read_bytes()
    require(info["sbom_sha256"] == sha(sbom_data), "SBOM digest mismatch")
    document = json.loads(sbom_data)
    check_file_checksums(document["files"], {path: file_checksums(contents)
                                             for path, contents in files.items()})
    check_cargo_purls(document["packages"], {(r["name"], r["version"])
                                                for r in info["cargo"]}, name)
    reference = sbom(name, target, manifest["version"], manifest["revision"], info["rust_version"],
                     data, files, info["cargo"], info["cargo_graph"])
    reference["creationInfo"] = document.get("creationInfo")
    require(document == reference, "SBOM differs from exact archive and dependency inventory")
    return manifest


def build(output, products):
    target = installer.host_target()
    require(target in SYSTEM, "unsupported target")
    rows, versions, graph = cargo_inventory(target)
    require(len(versions) == 1, "inconsistent workspace versions")
    version = versions.pop()
    revision = subprocess.check_output(
        ["git", "-c", f"safe.directory={ROOT}", "rev-parse", "HEAD"],
        cwd=ROOT, text=True).strip()
    require(re.fullmatch(r"[0-9a-f]{40}", revision), "invalid source revision")
    rust_version = subprocess.check_output(["rustc", "--version"], text=True).split()[1]
    rust_host = subprocess.check_output(["rustc", "-vV"], text=True)
    actual_host = next((line.removeprefix("host: ") for line in rust_host.splitlines()
                        if line.startswith("host: ")), "")
    require(actual_host in accepted_rust_hosts(target), "non-native Rust toolchain")
    name = archive_name(version, target, revision)
    files = payload(products, version, target, revision, rust_version, rows)
    data = archive_bytes(name, target, files)
    observed = system_observations(target, products)
    check_system_observations(observed)
    output.mkdir(parents=True, exist_ok=True)
    final = output / name
    require(not final.exists(), "refusing to overwrite package")
    with tempfile.TemporaryDirectory(dir=output, prefix=".kakoi-package-") as temp:
        stage = Path(temp) / name
        stage.mkdir()
        ext = ".zip" if target.endswith("windows-msvc") else ".tar.gz"
        (stage / (name + ext)).write_bytes(data)
        (stage / (name + ".sha256")).write_text(f"{sha(data)}  {name + ext}\n", encoding="ascii")
        (stage / (name + ".NOTICES.md")).write_bytes(files["NOTICES.md"])
        sbom_data = json_bytes(sbom(name, target, version, revision, rust_version, data, files, rows, graph))
        (stage / (name + ".dependencies.json")).write_bytes(json_bytes(
            {"schema": 2, "name": name, "version": version, "target": target,
             "revision": revision,
             "archive_sha256": sha(data), "notices_sha256": sha(files["NOTICES.md"]),
             "sbom_sha256": sha(sbom_data),
             "rust_version": rust_version, "rust_host": actual_host,
             "system": dict(zip(("llvm", "linker", "runtime"), SYSTEM[target])),
             "system_observations": observed,
             "cargo": rows, "cargo_graph": graph}))
        (stage / (name + ".sbom.spdx.json")).write_bytes(sbom_data)
        verify(stage, target)
        stage.rename(final)
    print(f"Built and verified {name}")
    return final


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action", required=True)
    builder = sub.add_parser("build")
    builder.add_argument("directory", type=Path)
    builder.add_argument("--products", type=Path, default=ROOT / "target/release")
    verifier = sub.add_parser("verify")
    verifier.add_argument("directory", type=Path)
    args = parser.parse_args()
    if args.action == "build":
        build(args.directory.resolve(), args.products.resolve())
    else:
        result = verify(args.directory.resolve())
        print(f"Verified Kakoi {result['version']} ({result['target']})")


if __name__ == "__main__":
    main()
