"""Generate and validate the locked Linux distribution's SPDX 2.3 SBOM.

Generator version 1.2.0. The vendored SPDX v2.3 schema is validated with
python3-jsonschema. Cargo may fetch locked metadata for packages outside the
selected target graph; release publication only validates the sealed SBOM.
"""
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tarfile
import tomllib
from datetime import datetime, timezone

import jsonschema

import package
from spdx_inventory import (cargo_external_refs, check_cargo_purls, check_file_checksums,
                            file_checksums, require_crates_io, SHIPPED_WORKSPACE, source_info,
                            spdx_license_expression)

ROOT = package.ROOT
NAME = "sbom.spdx.json"
SCHEMA = ROOT / "schemas/spdx-2.3.schema.json"
SCHEMA_SHA256 = "239208b7ac287b3cf5d9a9af23f9d69863971102a5e1587a27a398b43490b89b"
GENERATOR = "Tool: kakoi-sbom-1.2.0"
RUST_RUNTIME_VERSION = "1.85.1"
DISTRIBUTION_LICENSE_COMMENT = ("The archive combines Kakoi MIT code with separately licensed dependencies; "
                                "no single archive license is declared or concluded. See LICENSE and THIRD_PARTY_NOTICES.md.")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def source_revision():
    return subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, check=True,
                          capture_output=True, text=True).stdout.strip()


def spdx_id(*parts):
    return "SPDXRef-" + "-".join(re.sub(r"[^A-Za-z0-9.-]", "-", str(p)) for p in parts)


def notices(section):
    text = (ROOT / "THIRD_PARTY_NOTICES.md").read_text("utf-8")
    table = text.partition(f"## {section}\n")[2].partition("\n## ")[0]
    rows = re.findall(r"^\| `([^`]+)` \| `([^`]+)` \| `([^`]+)` \|", table, re.M)
    require(rows and len(rows) == len(set(rows)), f"invalid {section} notice table")
    return {(name, version): license for name, version, license in rows}


def cargo_graph():
    """Use the actual target's normal/build graph, never all of Cargo.lock."""
    package.verify_cargo_notices((ROOT / "THIRD_PARTY_NOTICES.md").read_text("utf-8"))
    lines = subprocess.check_output([
        "cargo", "tree", "--locked", "--offline", "--workspace", "--target", package.TARGET,
        "--edges", "normal,build", "--prefix", "none", "--no-dedupe", "--format", "{p}|{l}",
    ], cwd=ROOT, text=True).splitlines()
    active = set()
    for line in filter(None, lines):
        identity, _ = line.rsplit("|", 1)
        name, version, *_ = identity.split()
        active.add((name, version.removeprefix("v")))
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--format-version=1",
        "--filter-platform", package.TARGET,
    ], cwd=ROOT))
    packages = {p["id"]: p for p in metadata["packages"]}
    selected = {pid: p for pid, p in packages.items() if (p["name"], p["version"]) in active}
    require({(p["name"], p["version"]) for p in selected.values()} == active,
            "unresolved target dependency")
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"] if n["id"] in selected}
    require(set(nodes) == set(selected), "incomplete Cargo resolution")
    locked = {(p["name"], p["version"]): p for p in
              tomllib.loads((ROOT / "Cargo.lock").read_text("utf-8"))["package"]}
    listed = notices("Cargo dependencies")
    external = {(p["name"], p["version"]): p for p in selected.values()
                if p["name"] not in package.WORKSPACE}
    require(set(external) == set(listed), "Cargo SBOM differs from reviewed notices")
    for key, p in external.items():
        lock = locked.get(key, {})
        require(p.get("source") == lock.get("source") and
                re.fullmatch(r"[0-9a-f]{64}", lock.get("checksum", "")) and
                p.get("license") == listed[key],
                f"unreviewed Cargo component {key}")
        require_crates_io(p.get("source"))
        p["checksum"] = lock["checksum"]
    edges = set()
    for pid, node in nodes.items():
        for dep in node["deps"]:
            if dep["pkg"] not in selected:
                continue
            for kind in dep["dep_kinds"]:
                if kind["kind"] in (None, "build"):
                    edges.add((pid, dep["pkg"], kind["kind"] or "normal"))
    normal = {pid for pid in metadata["workspace_members"]
              if packages[pid]["name"] in SHIPPED_WORKSPACE}
    frontier = list(normal)
    while frontier:
        src = frontier.pop()
        for parent, child, kind in edges:
            if parent == src and kind == "normal" and child not in normal:
                normal.add(child)
                frontier.append(child)
    build = set(metadata["workspace_members"])
    frontier = list(build)
    while frontier:
        src = frontier.pop()
        for parent, child, _ in edges:
            if parent == src and child not in build:
                build.add(child)
                frontier.append(child)
    require(set(selected) == build and set(metadata["workspace_members"]) <= set(selected),
            "unclassified build component")
    return selected, edges, normal


def archived_files(archive, version):
    result = {}
    with tarfile.open(archive, "r:gz") as tar:
        for item in tar:
            folder, _, name = item.name.partition("/")
            require(folder == package.basename(version) and name in package.REQUIRED
                    and name not in result and item.isfile(), "unexpected SBOM archive entry")
            result[name] = file_checksums(tar.extractfile(item).read())
    require(set(result) == package.REQUIRED, "missing SBOM archive component")
    return result


def generate(archive, version):
    archive_hash = package.checksum(archive).split()[0]
    files = archived_files(archive, version)
    selected, edges, normal = cargo_graph()
    rustc = subprocess.check_output(["rustc", "--version"], text=True).split()[1]
    require(rustc == RUST_RUNTIME_VERSION, "review Rust runtime notices for the new toolchain")
    source = source_info(source_revision())
    created = datetime.fromtimestamp(int(subprocess.check_output(
        ["git", "show", "-s", "--format=%ct", "HEAD"], cwd=ROOT, text=True)),
        timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    root = "SPDXRef-Distribution"
    packages = [{"SPDXID": root, "name": package.basename(version), "versionInfo": version,
                 "downloadLocation": "NOASSERTION", "filesAnalyzed": True,
                 "licenseDeclared": "NOASSERTION", "licenseConcluded": "NOASSERTION",
                 "licenseComments": DISTRIBUTION_LICENSE_COMMENT,
                 "supplier": "Person: Saku0512", "sourceInfo": source,
                 "copyrightText": "Copyright (c) 2026 Saku0512 and third-party contributors",
                 "primaryPackagePurpose": "ARCHIVE", "packageFileName": archive.name,
                 "checksums": [{"algorithm": "SHA256", "checksumValue": archive_hash}],
                 "comment": "The archive contains the exact files listed in this document."}]
    relationships = [{"spdxElementId": "SPDXRef-DOCUMENT", "relationshipType": "DESCRIBES",
                      "relatedSpdxElement": root}]
    file_rows = []
    for name, checksums in sorted(files.items()):
        fid = spdx_id("File", name)
        file_rows.append({"SPDXID": fid, "fileName": f"./{name}",
                          "checksums": checksums,
                          "licenseConcluded": "NOASSERTION", "copyrightText": "NOASSERTION"})
        relationships.append({"spdxElementId": root, "relationshipType": "CONTAINS",
                              "relatedSpdxElement": fid})
    for pid, p in sorted(selected.items(), key=lambda x: (x[1]["name"], x[1]["version"])):
        name, ver = p["name"], p["version"]
        sid = spdx_id("Cargo", name, ver)
        packages.append({"SPDXID": sid, "name": name, "versionInfo": ver,
                         "downloadLocation": f"https://crates.io/crates/{name}/{ver}" if p.get("source") else "NOASSERTION",
                         "filesAnalyzed": False,
                         "licenseDeclared": spdx_license_expression(p["license"]),
                         "licenseConcluded": "MIT" if name in package.WORKSPACE else "NOASSERTION",
                         "licenseComments": ("Workspace Cargo manifest and bundled LICENSE both declare MIT."
                                             if name in package.WORKSPACE else
                                             "SPDX expression normalizes the reviewed Cargo metadata declaration; no independent license conclusion is asserted."),
                         **({"supplier": "Person: Saku0512", "sourceInfo": source}
                            if name in package.WORKSPACE else
                            {"sourceInfo": f"Cargo.lock crate archive SHA-256 {p['checksum']}"}),
                         "copyrightText": "NOASSERTION",
                         "primaryPackagePurpose": "APPLICATION" if name == "kakoi-cli" else "LIBRARY",
                         "comment": ("Workspace source" if name in package.WORKSPACE else
                                     "Normal dependency in shipped product graph; exact linkage unverified" if pid in normal else
                                     "Build-time only, not shipped"),
                         **({"checksums": [{"algorithm": "SHA256", "checksumValue": p["checksum"]}],
                             "externalRefs": cargo_external_refs(name, ver)}
                            if p.get("checksum") else {})})
    for parent, child, kind in sorted(edges):
        a, b = selected[parent], selected[child]
        relationship = {"spdxElementId": spdx_id("Cargo", a["name"], a["version"]),
                        "relatedSpdxElement": spdx_id("Cargo", b["name"], b["version"]),
                        "relationshipType": "DEPENDS_ON" if kind == "normal" else "HAS_PREREQUISITE"}
        if kind == "build":
            relationship["comment"] = "Build-time dependency, not shipped as its own archive file"
        relationships.append(relationship)
    for name, crate in (("bin/kakoi", "kakoi-cli"), ("bin/kakoic", "kakoi-cli"),
                        (package.RUNTIME, "kakoi-runtime")):
        relationships.append({"spdxElementId": spdx_id("File", name),
                              "relationshipType": "GENERATED_FROM",
                              "relatedSpdxElement": spdx_id("Cargo", crate, version)})
    std = spdx_id("Rust", "std", rustc)
    packages.append({"SPDXID": std, "name": "rust-std", "versionInfo": rustc,
                     "downloadLocation": "NOASSERTION", "filesAnalyzed": False,
                     "licenseDeclared": "MIT OR Apache-2.0", "licenseConcluded": "NOASSERTION",
                     "licenseComments": "Reviewed Rust standard-library notices; exact object-level license conclusion is not asserted.",
                     "sourceInfo": f"Rust source tag {rustc}; exact source commit not asserted",
                     "copyrightText": "NOASSERTION",
                     "primaryPackagePurpose": "LIBRARY",
                     "comment": "Rust standard library objects are linked into the static runtime. "
                                "Object-level attribution to the reviewed notices is not asserted."})
    relationships.append({"spdxElementId": spdx_id("File", package.RUNTIME),
                          "relationshipType": "STATIC_LINK", "relatedSpdxElement": std})
    for (name, ver), license in sorted(notices("Rust runtime components").items()):
        sid = spdx_id("Rust", name, ver)
        packages.append({"SPDXID": sid, "name": name, "versionInfo": ver,
                         "downloadLocation": "NOASSERTION", "filesAnalyzed": False,
                         "licenseDeclared": license.replace("MIT/Apache-2.0", "MIT OR Apache-2.0"),
                         "licenseConcluded": "NOASSERTION",
                         "licenseComments": "Reviewed notice declaration; exact object inclusion and conclusion are unverified.",
                         "copyrightText": "NOASSERTION",
                         "primaryPackagePurpose": "LIBRARY",
                         "comment": "Reviewed Rust standard-library notice inventory; exact object linkage is unverified."})
        relationships.append({"spdxElementId": std, "relationshipType": "OTHER",
                              "relatedSpdxElement": sid,
                              "comment": "Reviewed notice, not an assertion of object-level linkage"})
    data = {"spdxVersion": "SPDX-2.3", "dataLicense": "CC0-1.0", "SPDXID": "SPDXRef-DOCUMENT",
            "name": f"Kakoi {version} Linux distribution",
            "documentNamespace": f"https://github.com/Saku0512/Kakoi/spdxdocs/{archive.name}-{archive_hash}",
            "creationInfo": {"created": created, "creators": [GENERATOR]},
            "documentDescribes": [root], "packages": packages, "files": file_rows,
            "relationships": relationships,
            "comment": "Normal Cargo components enter the static build graph; optimization may "
                       "remove individual objects. Build helpers are not distributed separately. "
                       "Rust standard-library object "
                       "attribution is coarse. LLVM 19, the C linker, glibc and libgcc are external "
                       "tools or system requirements, not shipped in this archive. See THIRD_PARTY_NOTICES.md."}
    validate_data(data, archive, version)
    return data


def validate_schema(data):
    require(digest(SCHEMA.read_bytes()) == SCHEMA_SHA256, "SPDX schema changed")
    jsonschema.Draft7Validator(json.loads(SCHEMA.read_text("utf-8"))).validate(data)


def validate_data(data, archive, version):
    validate_schema(data)
    require(data["spdxVersion"] == "SPDX-2.3" and data["creationInfo"]["creators"] == [GENERATOR],
            "unexpected SBOM generator or version")
    expected = archived_files(archive, version)
    check_file_checksums(data["files"], expected)
    archive_hash = package.checksum(archive).split()[0]
    root, = [p for p in data["packages"] if p["SPDXID"] == "SPDXRef-Distribution"]
    require(root["checksums"] == [{"algorithm": "SHA256", "checksumValue": archive_hash}]
            and root["packageFileName"] == archive.name and root["filesAnalyzed"] is True,
            "SBOM archive digest or coverage mismatch")
    require(root["sourceInfo"] == source_info(source_revision()) and
            root["supplier"] == "Person: Saku0512" and
            root["licenseDeclared"] == "NOASSERTION" and root["licenseConcluded"] == "NOASSERTION" and
            root["licenseComments"] == DISTRIBUTION_LICENSE_COMMENT,
            "SBOM distribution source or license evidence changed")
    require(data["documentNamespace"].endswith(f"/{archive.name}-{archive_hash}"),
            "SBOM namespace differs from archive")
    require(len(data["files"]) == len(expected), "SBOM contains an unbundled file")
    known = {(p["name"], p["versionInfo"]): p for p in data["packages"]}
    require(len(known) == len(data["packages"]), "duplicate SBOM component")
    listed = notices("Cargo dependencies")
    require(all(key in known and known[key]["licenseDeclared"] ==
                spdx_license_expression(license) for key, license in listed.items()),
            "SBOM missing reviewed Cargo component")
    locked = {(p["name"], p["version"]): p for p in
              tomllib.loads((ROOT / "Cargo.lock").read_text("utf-8"))["package"]}
    for key in listed:
        row, lock = known[key], locked.get(key, {})
        require(row["licenseConcluded"] == "NOASSERTION" and
                row["sourceInfo"] == f"Cargo.lock crate archive SHA-256 {lock.get('checksum')}" and
                row["checksums"] == [{"algorithm": "SHA256", "checksumValue": lock.get("checksum")}] and
                row["downloadLocation"] == f"https://crates.io/crates/{key[0]}/{key[1]}",
                f"SBOM Cargo source or license evidence changed: {key}")
        require_crates_io(lock.get("source"))
    for name in package.WORKSPACE:
        row = known[(name, version)]
        require(row["licenseDeclared"] == row["licenseConcluded"] == "MIT" and
                row["supplier"] == "Person: Saku0512" and
                row["sourceInfo"] == root["sourceInfo"],
                f"SBOM workspace source or license evidence changed: {name}")
    cargo_keys = {(p["name"], p["versionInfo"]) for p in data["packages"]
                  if p["SPDXID"].startswith("SPDXRef-Cargo-")}
    require(cargo_keys == set(listed) | {(name, version) for name in package.WORKSPACE},
            "SBOM Cargo graph changed")
    check_cargo_purls(data["packages"], set(listed))
    rust_keys = notices("Rust runtime components")
    require([(p["name"], p["versionInfo"]) for p in data["packages"]
             if p["SPDXID"].startswith("SPDXRef-Rust-") and p["name"] == "rust-std"] ==
            [("rust-std", RUST_RUNTIME_VERSION)], "SBOM Rust toolchain version changed")
    require(known[("rust-std", RUST_RUNTIME_VERSION)]["licenseConcluded"] == "NOASSERTION" and
            known[("rust-std", RUST_RUNTIME_VERSION)]["sourceInfo"] ==
            f"Rust source tag {RUST_RUNTIME_VERSION}; exact source commit not asserted",
            "SBOM Rust source or license evidence changed")
    require(all(key in known and known[key]["licenseDeclared"] ==
                license.replace("MIT/Apache-2.0", "MIT OR Apache-2.0")
                and known[key]["licenseConcluded"] == "NOASSERTION"
                for key, license in rust_keys.items()), "SBOM missing Rust runtime notice")
    require({(p["name"], p["versionInfo"]) for p in data["packages"]
             if p["SPDXID"].startswith("SPDXRef-Rust-") and p["name"] != "rust-std"} ==
            set(rust_keys), "SBOM Rust runtime inventory changed")
    ids = {p["SPDXID"] for p in data["packages"]} | {f["SPDXID"] for f in data["files"]} | {"SPDXRef-DOCUMENT"}
    require(len(ids) == len(data["packages"]) + len(data["files"]) + 1
            and all(r["spdxElementId"] in ids and r["relatedSpdxElement"] in ids
                    for r in data["relationships"]), "invalid SBOM relationships")
    require({(r["spdxElementId"], r["relationshipType"], r["relatedSpdxElement"])
             for r in data["relationships"] if r["spdxElementId"] == "SPDXRef-Distribution"
             and r["relationshipType"] == "CONTAINS"} ==
            {("SPDXRef-Distribution", "CONTAINS", spdx_id("File", name)) for name in expected},
            "SBOM distribution relationships changed")
    links = {(r["spdxElementId"], r["relationshipType"], r["relatedSpdxElement"])
             for r in data["relationships"]}
    require({(spdx_id("File", name), "GENERATED_FROM", spdx_id("Cargo", crate, version))
             for name, crate in (("bin/kakoi", "kakoi-cli"), ("bin/kakoic", "kakoi-cli"),
                                 (package.RUNTIME, "kakoi-runtime"))} <= links,
            "SBOM binary provenance relationships changed")


def validate(path, archive, version):
    require(path.is_file() and not path.is_symlink(), "missing or invalid SBOM")
    data = json.loads(path.read_text("utf-8"))
    validate_data(data, archive, version)
    return data


def write(path, archive, version):
    with path.open("x", encoding="utf-8") as stream:
        json.dump(generate(archive, version), stream, indent=2, ensure_ascii=False)
        stream.write("\n")
