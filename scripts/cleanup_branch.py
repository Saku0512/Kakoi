"""Delete only the same-repository branch at its exact merged head."""
import json
import os
from pathlib import Path
import re
import subprocess
from urllib.parse import quote


def candidate(event, repository, ref):
    pr = event.get("pull_request") or {}
    head, base = pr.get("head") or {}, pr.get("base") or {}
    repo = event.get("repository") or {}
    name, sha = head.get("ref", ""), head.get("sha", "")
    target = base.get("ref", "")
    if (event.get("action") != "closed" or pr.get("merged") is not True
            or not repo.get("default_branch") or repo.get("full_name") != repository
            or (head.get("repo") or {}).get("full_name") != repository
            or (base.get("repo") or {}).get("full_name") != repository
            or not re.fullmatch(r"release/v[^/]*", target) or ref != "refs/heads/" + target
            or not name or name in ("main", repo["default_branch"]) or name.startswith("release/v")
            or not re.fullmatch("[0-9a-f]{40}", sha) or sha == "0" * 40):
        return None
    subprocess.run(["git", "check-ref-format", "--branch", name], check=True,
                   stdout=subprocess.DEVNULL)
    return name, sha


def api(repo, path="", **params):
    args = ["gh", "api", "--method", "GET", f"repos/{repo}/{path}".rstrip("/")]
    for key, value in params.items():
        args.extend(["-f", f"{key}={value}"])
    return json.loads(subprocess.check_output(args))


def delete_if_unchanged(repo, name, sha):
    ref = "refs/heads/" + name
    git = ["git", "-c", "credential.helper=", "-c", "credential.helper=!gh auth git-credential"]
    remote = subprocess.check_output([*git, "ls-remote", "--refs", "origin", ref], text=True)
    if remote.splitlines() != [f"{sha}\t{ref}"]:
        return "Already removed or advanced"
    branch = api(repo, "branches/" + quote(name, safe=""))
    if (branch.get("protected") is not False or branch.get("name") != name
            or branch["commit"]["sha"] != sha):
        return "Protected or changed"
    owner = repo.split("/")[0]
    # Only a successful, empty list confirms there are no other open PRs.
    for query in ({"head": f"{owner}:{name}"}, {"base": name}):
        matches = api(repo, "pulls", state="open", **query, per_page=1)
        if not isinstance(matches, list):
            raise ValueError("Unexpected open PR response")
        if matches:
            return "Still in use by another PR"
    default = api(repo)["default_branch"]
    if not isinstance(default, str) or not default:
        raise ValueError("Missing current default branch")
    if default == name:
        return "Now the default branch"
    # The remote must still have the exact merged SHA, even after the API reads.
    subprocess.run([*git, "push", f"--force-with-lease={ref}:{sha}", "origin", ":" + ref],
                   check=True)
    return "Removed merged branch"


if __name__ == "__main__":
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text(encoding="utf-8"))
    repo = os.environ["GITHUB_REPOSITORY"]
    source = candidate(event, repo, os.environ["GITHUB_REF"])
    if (os.environ["GITHUB_EVENT_NAME"] == "pull_request" and source
            and os.environ.get("GITHUB_RUN_ATTEMPT") == "1"):
        merged = event["pull_request"]["merge_commit_sha"]
        checkout = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
        if checkout != merged:
            raise ValueError("Cleanup checkout does not match the recorded merge")
        print(delete_if_unchanged(repo, *source))
    else:
        print("No eligible merged branch")
