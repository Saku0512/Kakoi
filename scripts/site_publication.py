"""Select Pages publication only after the matching compiler release is public."""

from __future__ import annotations

import json
import os
from pathlib import Path
import re
from urllib.error import HTTPError
from urllib.request import Request, urlopen


VERSION = "v0.4.0"
SHA = re.compile(r"[0-9a-f]{40}\Z")


def select_mode(checked_sha: str, fetch) -> str:
    """Keep the old site live until a stable tag names this main revision."""
    if not SHA.fullmatch(checked_sha):
        raise ValueError("invalid checked main revision")

    release = fetch(f"releases/tags/{VERSION}")
    if release is None:
        return "none"
    if (release.get("tag_name") != VERSION
            or not isinstance(release.get("draft"), bool)
            or not isinstance(release.get("prerelease"), bool)):
        raise ValueError("release API returned invalid publication state")
    if release["draft"] or release["prerelease"]:
        return "none"
    if not release.get("published_at"):
        raise ValueError("stable release has no publication time")

    tag = fetch(f"git/ref/tags/{VERSION}")
    if tag is None or not isinstance(tag.get("object"), dict):
        raise ValueError("published release has no tag ref")
    target = tag["object"]
    if target.get("type") == "tag":
        if not SHA.fullmatch(str(target.get("sha", ""))):
            raise ValueError("invalid annotated tag object")
        annotation = fetch(f"git/tags/{target['sha']}")
        if annotation is None or not isinstance(annotation.get("object"), dict):
            raise ValueError("published release has no annotated tag")
        target = annotation["object"]
    if target.get("type") != "commit" or not SHA.fullmatch(str(target.get("sha", ""))):
        raise ValueError("release tag does not name a commit")
    return "release" if target["sha"] == checked_sha else "none"


def github_fetch(repo: str, token: str):
    def fetch(path: str):
        request = Request(
            f"https://api.github.com/repos/{repo}/{path}",
            headers={
                "Accept": "application/vnd.github+json",
                "Authorization": f"Bearer {token}",
                "X-GitHub-Api-Version": "2022-11-28",
            },
        )
        try:
            with urlopen(request, timeout=15) as response:
                return json.load(response)
        except HTTPError as error:
            if error.code == 404:
                return None
            raise
    return fetch


def main() -> None:
    if os.environ["GITHUB_EVENT_NAME"] not in {"push", "workflow_dispatch"}:
        raise ValueError("unexpected Pages event")
    if os.environ["GITHUB_REF"] != "refs/heads/main":
        raise ValueError("Pages must use main")
    mode = select_mode(
        os.environ["GITHUB_SHA"],
        github_fetch(os.environ["GITHUB_REPOSITORY"], os.environ["GH_TOKEN"]),
    )
    with Path(os.environ["GITHUB_OUTPUT"]).open("a", encoding="utf-8") as output:
        output.write(f"mode={mode}\n")


if __name__ == "__main__":
    main()
