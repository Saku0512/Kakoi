"""Validate the repository's Actions and Dependabot policy with Python 3.11+ and PyYAML."""
from pathlib import Path
import re
import tomllib

import yaml

ROOT = Path(__file__).resolve().parents[1]
READ = {"contents": "read"}
PUBLISH = ("github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/main' "
           "&& inputs.publish_tag != ''")
CLEANUP = ("github.event.pull_request.merged == true && "
           "github.event.pull_request.head.repo.full_name == github.repository && "
           "github.event.pull_request.head.ref != github.event.repository.default_branch && "
           "github.event.pull_request.head.ref != 'main' && "
           "!startsWith(github.event.pull_request.head.ref, 'release/v')")


def require(condition, message):
    if not condition:
        raise ValueError(message)


class UniqueKeys(yaml.BaseLoader):
    # BaseLoader keeps 'on' and Boolean-like values as strings.
    def construct_mapping(self, node, deep=False):
        names = [key.value.casefold() for key, _ in node.value]
        require(len(set(names)) == len(names) and "<<" not in names, "duplicate or merged keys")
        return super().construct_mapping(node, deep)


def read(path):
    require(not path.is_symlink(), f"unexpected symlink {path}")
    return yaml.load(path.read_text(encoding="utf-8"), Loader=UniqueKeys)


def check_action(step):
    for key in step:
        if key.lower() in {"uses", "with", "permissions", "steps", "secrets"}:
            require(key == key.lower(), f"noncanonical key {key}")
    if "uses" not in step:
        return
    uses = step["uses"]
    if uses.startswith("./"):
        require(".." not in Path(uses).parts and "@" not in uses, f"invalid local path {uses}")
        return
    require(re.fullmatch(r"[\w.-]+/[\w./-]+@[0-9a-fA-F]{40}", uses),
            f"expected full commit SHA for {uses}")
    if uses.lower().startswith("actions/checkout@"):
        require(step.get("with", {}).get("persist-credentials") == "false",
                "checkout must disable persisted credentials")


def workflow(name, doc):
    defaults = doc.get("permissions")
    require(defaults in ({}, READ), f"{name} needs explicit read-only defaults")
    for job_id, job in doc["jobs"].items():
        check_action(job)
        permissions = job.get("permissions", defaults)
        label = (name, job_id)
        if label == ("candidate.yml", "publish"):
            require(permissions == {"contents": "write"} and job.get("if") == PUBLISH
                    and job.get("needs") == "verify" and job.get("environment") == "compiler-release",
                    "publication requires approved main dispatch, successful verification and a tag")
        elif label == ("cleanup.yml", "cleanup"):
            require(permissions == {"contents": "write", "pull-requests": "read"}
                    and job.get("if") == CLEANUP and defaults == {}
                    and doc["on"] == {"pull_request": {"types": ["closed"], "branches": ["release/v*"]}},
                    "cleanup must be limited to a merged release PR")
            require(job["steps"][0]["with"]["ref"] == "${{ github.event.pull_request.merge_commit_sha }}",
                    "cleanup must only check out the merged revision")
        else:
            require(permissions in ({}, READ), f"unexpected grant in {name}/{job_id}")
            require("secrets" not in job, f"unexpected secrets in {name}/{job_id}")
        for step in job.get("steps", []):
            check_action(step)
    if name == "candidate.yml":
        jobs = doc["jobs"]
        require(jobs["security"]["uses"] == "./.github/workflows/security.yml"
                and jobs["verify"].get("needs") == "security"
                and jobs["verify"].get("if") == "${{ !cancelled() }}"
                and jobs["verify"]["steps"][0].get("if") == "needs.security.result != 'success'"
                and jobs["verify"]["steps"][0].get("run") == "exit 1"
                and "publish" in jobs, "required verification must fail on policy errors")
        require(doc["on"]["pull_request"]["branches"] == ["main", "release/v*"],
                "missing PR coverage")
    if name == "cleanup.yml":
        require(set(doc["jobs"]) == {"cleanup"}, "unexpected cleanup jobs")
    if name == "security.yml":
        require("workflow_call" in doc["on"] and doc["on"].get("schedule")
                and "policy" in doc["jobs"], "missing scheduled or callable security job")
    if name == "compiler.yml":
        require("linux" in doc["jobs"], "missing required linux job")


def dependabot(root):
    config = read(root / ".github/dependabot.yml")
    updates = config["updates"]
    require(config["version"] == "2" and len(updates) == 2
            and {u["package-ecosystem"] for u in updates} == {"cargo", "github-actions"},
            "both dependency ecosystems must be covered")
    for update in updates:
        require(update["directory"] == "/" and update["target-branch"] == "release/v0.1.0"
                and update["schedule"]["interval"] == "weekly"
                and update.get("open-pull-requests-limit") != "0", "invalid update scope")
    members = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]["members"]
    manifests = {d / "Cargo.toml" for pattern in members for d in root.glob(pattern) if d.is_dir()}
    require((root / "Cargo.lock").is_file() and manifests
            and manifests == set((root / "crates").rglob("Cargo.toml")), "workspace coverage changed")


def audit(root=ROOT):
    dependabot(root)
    directory = root / ".github/workflows"
    files = {p.name: p for p in directory.iterdir() if p.suffix.lower() in (".yaml", ".yml")}
    require({"compiler.yml", "candidate.yml", "security.yml", "cleanup.yml"} <= files.keys(),
            "missing workflow")
    for name, path in files.items():
        workflow(name, read(path))
    for pattern in ("action.yml", "action.yaml"):
        for path in root.rglob(pattern):
            for step in read(path)["runs"].get("steps", []):
                check_action(step)


if __name__ == "__main__":
    audit()
    print("Workflow permissions, Action pins and dependency coverage passed")
