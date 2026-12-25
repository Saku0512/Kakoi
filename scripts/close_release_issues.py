"""Close standalone `Closes #N` references after a PR merges into release/v*."""

import json
import os
from pathlib import Path
import re
import subprocess


KEYWORD = re.compile(r"^ {0,3}(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?):?\s+#([1-9][0-9]*)\s*$", re.I)
FENCE = re.compile(r"^ {0,3}(`{3,}|~{3,})")


def closing_issues(body):
    """Accept only standalone closing references outside fenced code and quotes."""
    numbers = set()
    fence = None
    for line in body.splitlines():
        marker = FENCE.match(line)
        if marker:
            delimiter = marker.group(1)
            if fence is None:
                fence = delimiter[0]
            elif delimiter[0] == fence:
                fence = None
            continue
        if fence or line.lstrip().startswith(">") or line.startswith(("    ", "\t")):
            continue
        match = KEYWORD.fullmatch(line)
        if match:
            numbers.add(int(match.group(1)))
    return sorted(numbers)


def api(*args):
    result = subprocess.run(["gh", "api", *args], check=True, text=True, capture_output=True)
    return json.loads(result.stdout)


def main():
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text(encoding="utf-8"))
    repository = event["repository"]["full_name"]
    pull = event["pull_request"]
    if (not pull["merged"] or not pull["base"]["ref"].startswith("release/v")
            or pull["base"]["repo"]["full_name"] != repository):
        raise ValueError("expected a merged PR targeting this repository's release branch")

    numbers = closing_issues(pull.get("body") or "")
    # Validate all targets first, so a malformed PR reference cannot partially close a batch.
    targets = []
    for number in numbers:
        issue = api(f"repos/{repository}/issues/{number}")
        if "pull_request" in issue:
            raise ValueError(f"#{number} is a pull request, not an issue")
        if issue["state"] == "open":
            targets.append(number)
    for number in targets:
        api("--method", "PATCH", f"repos/{repository}/issues/{number}",
            "-f", "state=closed", "-f", "state_reason=completed")
        print(f"Closed #{number} from merged PR #{pull['number']}")


if __name__ == "__main__":
    main()
