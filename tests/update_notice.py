"""Exercise the interactive compiler notice without contacting the public API."""
import errno
import json
import os
from pathlib import Path
import pty
import select
import subprocess
import sys
import tempfile
import time
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from upgrade_cli import CURRENT, MOCK_CURL, NEW, REV_NEW


class UpdateNotice(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="kakoi-notice-")
        self.addCleanup(self.tmp.cleanup)
        self.work = Path(self.tmp.name)
        self.binary = ROOT / "target/release/kakoi"
        if not self.binary.is_file():
            self.skipTest("build the release compiler before the notice test")
        commands = self.work / "commands"
        commands.mkdir()
        curl = commands / "curl"
        curl.write_text(MOCK_CURL, encoding="utf-8")
        curl.chmod(0o755)
        self.cache = self.work / "cache" / "kakoi"
        self.log = self.work / "urls"
        self.log.write_text("", encoding="utf-8")
        self.env = {key: value for key, value in os.environ.items()
                    if key not in ("CI", "KAKOI_OFFLINE", "KAKOI_NO_UPDATE_NOTIFIER")}
        self.env.update({"PATH": str(commands) + os.pathsep + os.environ["PATH"],
                         "XDG_CACHE_HOME": str(self.cache.parent),
                         "MOCK_LOG": str(self.log), "MOCK_RELEASES": str(self.work),
                         "MOCK_TAG": NEW, "MOCK_REF_REV": REV_NEW})

    def compile_tty(self, **extra):
        master, slave = pty.openpty()
        try:
            child = subprocess.Popen([str(self.binary), "check", str(ROOT / "examples/clock.koi")],
                                     stdin=subprocess.DEVNULL, stdout=slave, stderr=slave,
                                     env={**self.env, **extra})
            os.close(slave)
            slave = -1
            output = bytearray()
            deadline = time.monotonic() + 10
            while time.monotonic() < deadline:
                ready, _, _ = select.select([master], [], [], 0.1)
                if ready:
                    try:
                        data = os.read(master, 65536)
                    except OSError as error:
                        if error.errno != errno.EIO:
                            raise
                        break
                    if not data:
                        break
                    output.extend(data)
                if child.poll() is not None and not ready:
                    break
            self.assertEqual(child.wait(timeout=2), 0)
            return output.decode("utf-8")
        finally:
            os.close(master)
            if slave != -1:
                os.close(slave)

    def wait_for(self, predicate):
        deadline = time.monotonic() + 8
        while time.monotonic() < deadline:
            if predicate():
                return
            time.sleep(0.05)
        self.fail("background release check did not complete")

    def test_cached_notice_once_without_changing_compilation(self):
        self.assertEqual(self.compile_tty(), "")
        cache = self.cache / "stable-release.json"
        self.wait_for(cache.is_file)
        self.assertIn(f"New Kakoi compiler {NEW} available (current {CURRENT})", self.compile_tty())
        self.assertEqual(self.compile_tty(), "")
        self.assertEqual(len(self.log.read_text().splitlines()), 2)
        self.assertEqual(self.compile_tty(KAKOI_NO_UPDATE_NOTIFIER="1"), "")
        self.assertEqual(self.compile_tty(KAKOI_OFFLINE="1"), "")
        (self.cache / "notice-at").unlink()
        self.assertEqual(self.compile_tty(CI="true"), "")
        result = subprocess.run([self.binary, "check", ROOT / "examples/clock.koi"],
                                env=self.env, capture_output=True, text=True, timeout=10)
        self.assertEqual((result.returncode, result.stdout, result.stderr), (0, "", ""))
        result = subprocess.run([self.binary, "check", ROOT / "examples/clock.koi",
                                 "--diagnostic-format=json"], env=self.env,
                                capture_output=True, text=True, timeout=10)
        self.assertEqual((result.returncode, result.stdout, result.stderr), (0, "", ""))
        self.assertIn("Kakoi 0.3.0", subprocess.check_output([self.binary, "--version"],
                                                              text=True))

    def test_stale_cache_and_invalid_releases_are_silent(self):
        self.cache.mkdir(parents=True)
        (self.cache / "stable-release.json").write_text(json.dumps({
            "schema": 1, "checked_at": int(time.time()) - 7 * 3600,
            "tag": NEW, "revision": REV_NEW}), encoding="utf-8")
        self.assertEqual(self.compile_tty(MOCK_BAD_API="1"), "")
        self.wait_for(lambda: len(self.log.read_text().splitlines()) == 1)
        self.assertEqual(self.compile_tty(MOCK_BAD_API="1"), "")
        self.assertEqual(len(self.log.read_text().splitlines()), 1)
        (self.cache / "refresh-at").unlink()
        self.assertEqual(self.compile_tty(MOCK_TAG=f"{NEW}-rc.1"), "")
        self.wait_for(lambda: len(self.log.read_text().splitlines()) >= 2)
        self.assertFalse((self.cache / "notice-at").exists())


if __name__ == "__main__":
    unittest.main()
