"""Pick the cheapest safe checks for the entire GitHub event, never just HEAD^."""
import os
from pathlib import Path
import re
import subprocess


# Only ordinary files with known consumers qualify. In particular, the language
# specification is executable proof input, despite its .md extension.
PROSE = {
    "ROADMAP.md", "CHANGELOG.md", "CONTRIBUTING.md", "SECURITY.md", "SECURITY.ja.md",
    "docs/ci-security.md", "docs/benchmarks.md", "docs/compiler.md", "docs/release.md", "docs/type-safety.md",
    "docs/KNOWN_LIMITS.md", "docs/RELEASE_NOTES.md",
}
CHECKED_DOCS = {"README.md", "README.ja.md", "docs/tutorial.md", "docs/install.md",
                "docs/guide.md", "docs/guide.ja.md", "docs/compatibility.md",
                "THIRD_PARTY_NOTICES.md"}
NATIVE = {"Cargo.toml", "Cargo.lock", "tests/conformance.py", "tests/native.py",
          "tests/release_checks.py"}


def site_input(path):
    # The dedicated site workflow builds and checks these files on each PR.
    return path == ".github/workflows/docs-site.yml" or (
        path.startswith("site/") and path.endswith((".md", ".py", ".css", ".js"))
    )


def native_input(path):
    return (path in NATIVE or
            (path.startswith("crates/") and path.endswith((".rs", "/Cargo.toml"))) or
            (path.startswith("examples/") and path.endswith(".koi")
             and path != "examples/clock.koi"))


def classify(paths, event, base_ref):
    if not paths or event not in ("push", "pull_request"):
        return "full"
    if paths <= PROSE or all(p in PROSE or site_input(p) for p in paths):
        return "docs"
    if paths <= PROSE | CHECKED_DOCS:
        return "native"
    # Protected release pushes and code targeting main qualify a fresh candidate.
    if event == "pull_request" and base_ref.startswith("release/"):
        if all(native_input(p) for p in paths - PROSE - CHECKED_DOCS):
            return "native"
    return "full"


def changed_paths(base):
    if not re.fullmatch("[0-9a-f]{40}", base) or base == "0" * 40:
        return set()
    # Treat a rename as deletion plus addition. A missing base (e.g. a force
    # push), symlink, submodule or file deletion must never hide a code change.
    diff = subprocess.run(
        ["git", "diff", "--raw", "-z", "--no-renames", "--no-ext-diff", base, "HEAD", "--"],
        stdout=subprocess.PIPE,
    )
    if diff.returncode or not diff.stdout.endswith(b"\0"):
        return set()
    fields = diff.stdout[:-1].split(b"\0")
    if len(fields) % 2:
        return set()
    paths = set()
    for header, name in zip(fields[::2], fields[1::2]):
        if not re.fullmatch(rb":(000000|100644) 100644 [0-9a-f]+ [0-9a-f]+ [AM]", header):
            return set()
        paths.add(os.fsdecode(name))
    return paths


def main():
    paths = changed_paths(os.environ.get("DIFF_BASE", ""))
    mode = classify(paths, os.environ["GITHUB_EVENT_NAME"], os.environ.get("GITHUB_BASE_REF", ""))
    if mode == "docs":
        for name in paths:
            if not Path(name).read_text(encoding="utf-8").strip():
                raise ValueError(f"empty document: {name!r}")
    print(f"CI scope: {mode} ({len(paths)} regular files in comparison)")
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        print(f"mode={mode}", file=output)


if __name__ == "__main__":
    main()
