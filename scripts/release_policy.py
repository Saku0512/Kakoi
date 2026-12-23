"""Check live release controls. Only --apply uses an administrator's GitHub CLI."""
import argparse
import json
import os
import subprocess
from urllib.request import urlopen

REPO = "Saku0512/Kakoi"
ENV = "environments/compiler-release"
POLICIES = ENV + "/deployment-branch-policies"
BRANCH_POLICY = dict(protected_branches=False, custom_branch_policies=True)
ACTIONS_ID = 15368  # GitHub Actions integration on github.com
CHECKS = {"linux", "verify"}


def ruleset(name, target, pattern, rules):
    return dict(name=name, target=target, enforcement="active", bypass_actors=[],
                conditions={"ref_name": {"include": [pattern], "exclude": []}}, rules=rules)


def branch_ruleset(name, pattern):
    return ruleset(name, "branch", pattern, [
        {"type": "deletion"}, {"type": "non_fast_forward"},
        {"type": "pull_request", "parameters": dict(
            required_approving_review_count=0, dismiss_stale_reviews_on_push=False,
            require_code_owner_review=False, require_last_push_approval=False,
            required_review_thread_resolution=True)},
        {"type": "required_status_checks", "parameters": dict(
            strict_required_status_checks_policy=True,
            required_status_checks=[dict(context=check, integration_id=ACTIONS_ID)
                                    for check in sorted(CHECKS)])},
    ])


MAIN = branch_ruleset("Kakoi main", "refs/heads/main")
RELEASE = branch_ruleset("Kakoi release branches", "refs/heads/release/v*")
TAGS = ruleset("Kakoi compiler tags", "tag", "refs/tags/v*",
               [{"type": "deletion"}, {"type": "update"}])


def get(path):
    # Public repository metadata only. No administration credential in CI.
    with urlopen(f"https://api.github.com/repos/{REPO}/{path}".rstrip("/"), timeout=30) as response:
        return json.load(response)


def admin(path, method="GET", body=None):
    args = ["gh", "api", "--hostname", "github.com", "--method", method,
            f"repos/{REPO}/{path}".rstrip("/")]
    if body is not None:
        args.extend(["--input", "-"])
    return json.loads(subprocess.check_output(
        args, input=json.dumps(body).encode() if body is not None else None))


def protects(actual, expected):
    if (actual.get("target") != expected["target"] or actual.get("enforcement") != "active"
            or actual.get("conditions") != expected["conditions"] or actual.get("bypass_actors")):
        return False
    rules = {rule["type"]: rule.get("parameters", {}) for rule in actual["rules"]}
    if not all(rule["type"] in rules for rule in expected["rules"]):
        return False
    if expected["target"] == "tag":
        return True
    review = rules["pull_request"]
    checks = rules["required_status_checks"]
    required = checks.get("required_status_checks") or []
    count = review.get("required_approving_review_count")
    return (review.get("required_review_thread_resolution") is True and
            type(count) is int and count == 0 and
            review.get("require_code_owner_review") is False and
            review.get("require_last_push_approval") is False and
            not review.get("required_reviewers") and
            review.get("require_extra_approval_for_unattributed_changes", False) is False and
            checks.get("strict_required_status_checks_policy") is True and
            CHECKS <= {check.get("context") for check in required
                       if check.get("integration_id") == ACTIONS_ID})


def reviewed(env):
    rules = [r for r in env["protection_rules"] if r["type"] == "required_reviewers"]
    if len(rules) != 1 or rules[0].get("prevent_self_review") is not False:
        return False
    reviewers = rules[0].get("reviewers") or []
    return (env.get("can_admins_bypass") is False and
            env.get("deployment_branch_policy") == BRANCH_POLICY and len(reviewers) == 1 and
            reviewers[0]["type"] == "User" and
            reviewers[0]["reviewer"].get("login") == REPO.split("/")[0])


def inspect(read, write=None):
    # Never overwrite unrelated policies or replace an existing reviewer list.
    listing = read("rulesets?per_page=100")
    if len(listing) >= 100:
        raise ValueError("potentially incomplete ruleset list")
    sets = [read(f"rulesets/{r['id']}") for r in listing]
    pending = []
    for expected in (MAIN, TAGS, RELEASE):
        if not any(protects(r, expected) for r in sets):
            if any(r["name"] == expected["name"] for r in sets):
                raise ValueError("review existing ruleset " + expected["name"])
            pending.append(("rulesets", "POST", expected))
    environments = read("environments?per_page=100")
    if environments["total_count"] != len(environments["environments"]):
        raise ValueError("incomplete environment list")
    if any(e["name"].lower() == "compiler-release" for e in environments["environments"]):
        if not reviewed(read(ENV)):
            raise ValueError("review compiler-release reviewers, self-review, admin bypass and deployment restrictions")
        policies = read(POLICIES)
        branches = policies["branch_policies"]
        if policies["total_count"] != len(branches) or any(
                p.get("type") != "branch" or p["name"] != "main" for p in branches):
            raise ValueError("compiler-release must allow only the main branch")
    else:
        owner = read("")["owner"]
        if owner["type"] != "User" or owner["login"] != REPO.split("/")[0]:
            raise ValueError("expected the project owner as release reviewer")
        pending.append((ENV, "PUT", dict(reviewers=[dict(type="User", id=owner["id"])],
                                        prevent_self_review=False, can_admins_bypass=False,
                                        deployment_branch_policy=BRANCH_POLICY)))
        branches = []
    if not branches:
        pending.append((POLICIES, "POST", dict(name="main", type="branch")))
    if pending and write is None:
        raise ValueError("missing release controls: " + ", ".join(
            body.get("name", path) for path, _, body in pending))
    for path, method, body in pending:
        write(path, method, body)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true", help="create missing controls with gh")
    args = parser.parse_args()
    if os.getenv("GITHUB_REPOSITORY", REPO) != REPO:
        raise ValueError("unexpected repository")
    if args.apply:
        if os.getenv("GITHUB_ACTIONS"):
            raise ValueError("administration is a local maintainer operation")
        inspect(admin, admin)
        inspect(admin)
    else:
        inspect(get)
    print("Verified main, release/v*, compiler tags and compiler-release approval policy")


if __name__ == "__main__":
    main()
