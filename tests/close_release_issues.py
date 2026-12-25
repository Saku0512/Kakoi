"""Checks that release issue automation closes only intended issue references."""

import contextlib
import io
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import close_release_issues as closure


class ClosingIssues(unittest.TestCase):
    def test_only_standalone_keywords_outside_examples_and_quotes(self):
        body = """Closes #148
Fixes: #149
Resolves #148
```text
Closes #900
```
> Closes #901
    Closes #906
`Closes #902`
Includes #903 and closes #904
<!-- Closes #905 -->
"""
        self.assertEqual(closure.closing_issues(body), [148, 149])

    def run_event(self, event, responses):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "event.json"
            path.write_text(json.dumps(event), encoding="utf-8")
            with patch.dict(os.environ, {"GITHUB_EVENT_PATH": str(path)}):
                with patch.object(closure, "api", side_effect=responses) as api:
                    with contextlib.redirect_stdout(io.StringIO()):
                        closure.main()
                    return [call.args for call in api.call_args_list]

    def test_closes_only_open_issues_after_validating_all_targets(self):
        event = {"repository": {"full_name": "Saku0512/Kakoi"}, "pull_request": {
            "number": 179, "merged": True, "body": "Closes #148\nCloses #149\n",
            "base": {"ref": "release/v0.3.0", "repo": {"full_name": "Saku0512/Kakoi"}}}}
        calls = self.run_event(event, [{"state": "open"}, {"state": "closed"},
                                       {"state": "closed"}])
        self.assertEqual(calls, [
            ("repos/Saku0512/Kakoi/issues/148",),
            ("repos/Saku0512/Kakoi/issues/149",),
            ("--method", "PATCH", "repos/Saku0512/Kakoi/issues/148", "-f", "state=closed",
             "-f", "state_reason=completed")])

        with self.assertRaisesRegex(ValueError, "not an issue"):
            self.run_event(event, [{"state": "open"}, {"state": "open", "pull_request": {}}])

    def test_refuses_unmerged_or_wrong_target(self):
        event = {"repository": {"full_name": "Saku0512/Kakoi"}, "pull_request": {
            "number": 179, "merged": False, "body": "Closes #148",
            "base": {"ref": "release/v0.3.0", "repo": {"full_name": "Saku0512/Kakoi"}}}}
        with self.assertRaisesRegex(ValueError, "merged PR"):
            self.run_event(event, [])
        event["pull_request"]["merged"] = True
        event["pull_request"]["base"]["ref"] = "main"
        with self.assertRaisesRegex(ValueError, "release branch"):
            self.run_event(event, [])


if __name__ == "__main__":
    unittest.main()
