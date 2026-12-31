"""Retain raw Grype results and separate, reviewed product-impact statements.

Network or database failures fail the release gate; findings alone do not.
"""
import argparse
from datetime import date
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "tests/fixtures/vulnerable-cargo.sbom.spdx.json"
VEX = ROOT / "security/vex.json"
FIXTURE_PURL = "pkg:cargo/rsa@0.9.2"


def command(*args):
    result = subprocess.run(args, text=True, capture_output=True, timeout=300, check=False)
    if result.returncode:
        raise RuntimeError(f"{' '.join(map(str, args[:2]))}: {result.stderr.strip()}")
    return result.stdout


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def sbom_paths(source):
    # The sealed Debian candidate is named sbom.spdx.json. Native release
    # documents carry a target stem before .sbom.spdx.json.
    return sorted(set(source.rglob("sbom.spdx.json")) |
                  set(source.rglob("*.sbom.spdx.json")))


def vex_statements(path):
    source = json.loads(path.read_text(encoding="utf-8"))
    if (not isinstance(source, dict) or set(source) != {"schema", "statements"}
            or source["schema"] != 1 or not isinstance(source["statements"], list)):
        raise ValueError("invalid impact review schema")
    result = {}
    for item in source["statements"]:
        if not isinstance(item, dict) or set(item) != {"id", "purl", "sbom_sha256", "status", "justification",
                         "evidence", "reviewed_at"}:
            raise ValueError("incomplete impact review")
        if item["status"] not in {"affected", "not affected", "under investigation"}:
            raise ValueError("invalid impact status")
        if (not isinstance(item["id"], str) or not item["id"]
                or not isinstance(item["purl"], str) or not item["purl"].startswith("pkg:")
                or not isinstance(item["sbom_sha256"], str)
                or not re.fullmatch("[0-9a-f]{64}", item["sbom_sha256"])
                or not isinstance(item["justification"], str)
                or len(item["justification"].strip()) < 12
                or not isinstance(item["evidence"], list) or not item["evidence"]
                or any(not isinstance(link, str) or not link.startswith("https://")
                       for link in item["evidence"])):
            raise ValueError("impact review requires a reason and HTTPS evidence")
        date.fromisoformat(item["reviewed_at"])
        key = item["id"], item["purl"], item["sbom_sha256"]
        if key in result:
            raise ValueError("duplicate impact review")
        result[key] = item
    return result


def findings(document, reviews, sbom_digest=""):
    if not isinstance(document, dict) or not isinstance(document.get("matches"), list):
        raise ValueError("scanner did not return a Grype match report")
    rows = []
    for match in document["matches"]:
        vulnerability = match["vulnerability"]
        artifact = match["artifact"]
        key = vulnerability["id"], artifact.get("purl", "")
        review = reviews.get((*key, sbom_digest))
        rows.append({"id": key[0], "purl": key[1],
                     "package": artifact.get("name"), "version": artifact.get("version"),
                     "namespace": vulnerability.get("namespace"),
                     "severity": vulnerability.get("severity"),
                     "impact_status": review["status"] if review else None})
    return rows


def scan(grype, path, reviews):
    result = subprocess.run(
        [grype, "sbom:" + str(path), "-q", "-o", "json"], text=True,
        capture_output=True, timeout=300, check=False,
        env={**os.environ, "GRYPE_DB_AUTO_UPDATE": "false"},
    )
    if result.returncode:
        raise RuntimeError(f"Grype scan failed for {path}: {result.stderr.strip()}")
    raw = json.loads(result.stdout)
    return raw, findings(raw, reviews, sha(path))


def run(grype, source, output, count, review_path=VEX):
    output.mkdir(parents=True, exist_ok=True)
    reviews = vex_statements(review_path)
    sboms = sbom_paths(source)
    if len(sboms) != count or any(path.is_symlink() for path in sboms):
        raise ValueError(f"expected {count} regular SPDX documents, got {len(sboms)}")
    version = json.loads(command(grype, "version", "-o", "json"))
    if version.get("version") != "0.124.0":
        raise ValueError("unexpected Grype version")
    # A stale DB is not treated as an empty advisory result. Refresh once for
    # the whole batch, then use the same snapshot for every target and fixture.
    command(grype, "db", "update")
    database = json.loads(command(grype, "db", "status", "-o", "json"))
    if not database.get("valid"):
        raise ValueError("Grype vulnerability database is unavailable")
    fixture, fixture_rows = scan(grype, FIXTURE, {})
    if not any(row["purl"].startswith(FIXTURE_PURL) and row["id"] for row in fixture_rows):
        raise ValueError("known-vulnerable Cargo PURL was not detected")
    (output / "fixture.grype.json").write_text(json.dumps(fixture, indent=2) + "\n")
    manifest = {"schema": 1, "scanner": version, "database": database,
                "fixture_purl": FIXTURE_PURL, "fixture_findings": len(fixture_rows),
                "vex_sha256": sha(review_path), "documents": []}
    for index, path in enumerate(sboms):
        raw, rows = scan(grype, path, reviews)
        result = f"target-{index}.grype.json"
        (output / result).write_text(json.dumps(raw, indent=2) + "\n")
        manifest["documents"].append({"path": str(path.relative_to(source)),
                                      "sbom_sha256": sha(path), "result": result,
                                      "findings": rows})
    (output / "index.json").write_text(json.dumps(manifest, indent=2) + "\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--count", type=int, required=True)
    parser.add_argument("--grype", default="grype")
    args = parser.parse_args()
    try:
        run(args.grype, args.source, args.output, args.count)
    except (ValueError, TypeError, RuntimeError, OSError, subprocess.TimeoutExpired, KeyError) as error:
        args.output.mkdir(parents=True, exist_ok=True)
        (args.output / "failure.json").write_text(json.dumps({"error": str(error)}, indent=2) + "\n")
        print(f"SBOM scan failed: {error}", file=sys.stderr)
        return 1
    print(f"Scanned {args.count} SBOMs; results retained in {args.output}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
