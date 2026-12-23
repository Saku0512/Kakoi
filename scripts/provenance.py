"""Require signed GitHub attestations for the exact release archive and SBOM."""
import hashlib
import json

PROVENANCE = "https://slsa.dev/provenance/v1"
SBOM = "https://spdx.dev/Document/v2.3"
WORKFLOW = ".github/workflows/candidate.yml"


def verified(path, repo, sha, predicate, gh):
    # gh verifies the signature and certificate before returning JSON. Fetch from
    # GitHub rather than accepting an untrusted local bundle or predicate claim.
    result = json.loads(gh("attestation", "verify", str(path), "--repo", repo,
                           "--signer-workflow", f"{repo}/{WORKFLOW}",
                           "--source-ref", "refs/heads/main", "--source-digest", sha,
                           "--deny-self-hosted-runners", "--predicate-type", predicate,
                           "--format", "json"))
    if not isinstance(result, list) or not result:
        raise ValueError(f"missing verified attestation for {path.name}")
    expected = hashlib.sha256(path.read_bytes()).hexdigest()
    for item in result:
        statement = item["verificationResult"]["statement"]
        if (statement["predicateType"] == predicate and
                any(s.get("name") == path.name and s.get("digest", {}).get("sha256") == expected
                    for s in statement["subject"])):
            return statement
    raise ValueError(f"attestation subject differs from {path.name}")


def verify(archive, sbom, repo, sha, gh):
    verified(archive, repo, sha, PROVENANCE, gh)
    verified(sbom, repo, sha, PROVENANCE, gh)
    statement = verified(archive, repo, sha, SBOM, gh)
    if statement["predicate"] != json.loads(sbom.read_text("utf-8")):
        raise ValueError("attested SBOM differs from the published SBOM")
