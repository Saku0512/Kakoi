"""Small, platform-independent SPDX component helpers."""
import hashlib
from urllib.parse import quote

CRATES_IO_SOURCE = "registry+https://github.com/rust-lang/crates.io-index"


def require_crates_io(source):
    if source != CRATES_IO_SOURCE:
        raise ValueError(f"unsupported Cargo registry for crates.io PURL: {source}")


def file_checksums(contents):
    # SPDX 2.3 requires SHA-1 for files; SHA-256 remains the integrity digest.
    return [{"algorithm": "SHA1", "checksumValue": hashlib.sha1(contents).hexdigest()},
            {"algorithm": "SHA256", "checksumValue": hashlib.sha256(contents).hexdigest()}]


def cargo_external_refs(name, version):
    return [{"referenceCategory": "PACKAGE-MANAGER", "referenceType": "purl",
             "referenceLocator": f"pkg:cargo/{quote(name, safe='')}@{quote(version, safe='')}"}]


def check_file_checksums(records, expected):
    actual = {row["fileName"].removeprefix("./"): row["checksums"]
              for row in records if row["fileName"].startswith("./")}
    if len(actual) != len(records) or set(actual) != set(expected):
        raise ValueError("SBOM archive file inventory mismatch")
    for name, expected_checksums in expected.items():
        checksums = actual[name]
        if (len(checksums) != 2 or
                {row["algorithm"]: row["checksumValue"] for row in checksums} !=
                {row["algorithm"]: row["checksumValue"] for row in expected_checksums}):
            raise ValueError(f"SBOM SHA-1/SHA-256 file checksums mismatch: {name}")


def check_cargo_purls(packages, external):
    for row in packages:
        key = (row["name"], row.get("versionInfo"))
        expected = cargo_external_refs(*key) if key in external else None
        if row.get("externalRefs") != expected:
            raise ValueError(f"SBOM Cargo PURL mismatch: {key}")
