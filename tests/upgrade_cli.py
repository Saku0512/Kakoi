"""Exercise `kakoi upgrade` with a real managed compiler and sealed local releases."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import native_install
from public_install import FILES, release

CURRENT = "v" + tomllib.loads((ROOT / "Cargo.toml").read_text("utf-8"))["workspace"]["package"]["version"]
NEW = CURRENT.rsplit(".", 1)[0] + "." + str(int(CURRENT.rsplit(".", 1)[1]) + 1)
REV_OLD = "a" * 40
REV_NEW = "b" * 40

MOCK_CURL = '''#!/usr/bin/env python3
import json, os, pathlib, shutil, sys
args = iter(sys.argv[1:]); url = None; output = None
for arg in args:
    if arg in ('-o', '-w', '--proto', '--connect-timeout', '--max-time', '--max-filesize', '-H'):
        value = next(args)
        if arg == '-o': output = value
    elif arg.startswith('-'):
        pass
    else:
        url = arg
with open(os.environ['MOCK_LOG'], 'a', encoding='utf-8') as log:
    print(url, file=log)
repo = 'https://github.com/Saku0512/Kakoi/releases'
tag = os.environ.get('MOCK_TAG', 'v0.4.1')
if url == 'https://api.github.com/repos/Saku0512/Kakoi/releases/latest':
    if os.environ.get('MOCK_BAD_API'): sys.exit(22)
    if os.environ.get('MOCK_MALFORMED_API'): print('{'); sys.exit(0)
    data = {'tag_name':tag, 'draft':False, 'prerelease':False,
            'html_url':repo+'/tag/'+os.environ.get('MOCK_PAGE_TAG', tag),
            'assets':[{'name':name,'browser_download_url':repo+'/download/'+tag+'/'+name}
                      for name in ('candidate.json','SHA256SUMS')]}
    print(json.dumps(data))
elif url.startswith('https://api.github.com/repos/Saku0512/Kakoi/git/ref/tags/'):
    print(json.dumps({'ref':'refs/tags/'+os.environ.get('MOCK_REF_TAG',tag),
                      'object':{'type':'commit','sha':os.environ.get('MOCK_REF_REV','b'*40)}}))
elif url.startswith(repo+'/download/'):
    item = url[len(repo+'/download/'):]; version, name = item.split('/',1)
    if name == os.environ.get('MOCK_MISSING'): sys.exit(22)
    source = pathlib.Path(os.environ['MOCK_RELEASES'])/version/name
    if not source.is_file(): sys.exit(22)
    shutil.copyfile(source, output)
else:
    sys.exit(22)
'''


class UpgradeCLI(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="kakoi-upgrade-")
        self.addCleanup(self.tmp.cleanup)
        self.work = Path(self.tmp.name)
        binary = ROOT / "target/release/kakoi"
        if not binary.is_file():
            self.skipTest("build the release compiler before the installed upgrade test")
        self.target = native_install.host_target()
        self.assets = self.work / "releases"
        release(self.assets, CURRENT, self.target, REV_OLD,
                {**FILES, "bin/kakoi": binary.read_bytes()})
        self.new = release(self.assets, NEW, self.target, REV_NEW,
            {**FILES, "bin/kakoi": b'#!/bin/sh\n[ "$1" != doctor ] || [ "${MOCK_DOCTOR_FAIL:-0}" != 1 ]\n'})
        self.commands = self.work / "commands"
        self.commands.mkdir()
        curl = self.commands / "curl"
        curl.write_text(MOCK_CURL, encoding="utf-8")
        curl.chmod(0o755)
        self.prefix = self.work / "user 日本語" / ".local"
        self.log = self.work / "urls"
        self.cache = self.work / "cache"
        self.env = {**os.environ, "PATH": str(self.commands) + os.pathsep + os.environ["PATH"],
                    "MOCK_RELEASES": str(self.assets), "MOCK_LOG": str(self.log),
                    "XDG_CACHE_HOME": str(self.cache), "KAKOI_INSTALL_PREFIX": str(self.prefix),
                    "MOCK_TAG": CURRENT, "MOCK_REF_REV": REV_OLD}
        self.run_command(["sh", str(ROOT / "site/install.sh"), "install", CURRENT])
        self.old = (self.prefix / "opt/kakoi/current").read_text().strip()
        self.binary = self.prefix / "bin/kakoi"
        self.log.write_text("")

    def run_command(self, command, ok=True, **override):
        result = subprocess.run(command, env={**self.env, **override}, cwd=self.work,
                                capture_output=True, text=True, timeout=30)
        if ok:
            self.assertEqual(result.returncode, 0, result.stderr)
        else:
            self.assertNotEqual(result.returncode, 0, result.stdout)
        return result

    def clear_cache(self):
        (self.cache / "kakoi/stable-release.json").unlink(missing_ok=True)

    def assert_old(self):
        self.assertEqual((self.prefix / "opt/kakoi/current").read_text().strip(), self.old)
        self.assertEqual([p.name for p in (self.prefix / "opt/kakoi/versions").iterdir()], [self.old])

    def test_current_offline_and_wrong_release_metadata(self):
        self.assertIn("already current", self.run_command([str(self.binary), "upgrade"]).stdout)
        first = self.log.read_text().splitlines()
        self.assertEqual(len(first), 2)
        self.run_command([str(self.binary), "upgrade"], ok=False, MOCK_BAD_API="1")
        self.assertEqual(len(self.log.read_text().splitlines()), len(first) + 1)
        self.clear_cache()
        self.assertIn("already current", self.run_command([str(self.binary), "upgrade"],
                       MOCK_TAG="v0.0.0", MOCK_REF_REV="0" * 40).stdout)
        before_offline = self.log.read_text().splitlines()
        self.clear_cache()
        self.run_command([str(self.binary), "upgrade"], ok=False,
                         KAKOI_OFFLINE="1", MOCK_TAG=NEW)
        self.assertEqual(self.log.read_text().splitlines(), before_offline)
        for bad in ({"MOCK_BAD_API":"1"}, {"MOCK_MALFORMED_API":"1"},
                    {"MOCK_PAGE_TAG":"v0.4.2"},
                    {"MOCK_REF_TAG":"v0.4.2"}):
            self.run_command([str(self.binary), "upgrade"], ok=False,
                             MOCK_TAG=NEW, MOCK_REF_REV=REV_NEW, **bad)
            self.assert_old()

    def test_explicit_upgrade_refreshes_a_current_version_cache(self):
        self.assertIn("already current", self.run_command([str(self.binary), "upgrade"]).stdout)
        self.assertEqual(len(self.log.read_text().splitlines()), 2)
        self.run_command([str(self.binary), "upgrade"], MOCK_TAG=NEW, MOCK_REF_REV=REV_NEW)
        self.assertEqual((self.prefix / "opt/kakoi/current").read_text().strip().split("+", 1)[0],
                         f"kakoi-{NEW[1:]}")
        self.assertGreater(len(self.log.read_text().splitlines()), 2)

    def test_failed_download_checksum_revision_and_doctor_keep_prior(self):
        newer = {"MOCK_TAG": NEW, "MOCK_REF_REV": REV_NEW}
        for failure in ({"MOCK_MISSING":"candidate.json"},
                        {"MOCK_REF_REV":"c" * 40},
                        {"MOCK_DOCTOR_FAIL":"1"}):
            self.clear_cache()
            self.run_command([str(self.binary), "upgrade"], ok=False, **{**newer, **failure})
            self.assert_old()
        archive = next(self.new.glob("*.tar.gz"))
        original = archive.read_bytes()
        archive.write_bytes(original + b"changed")
        self.clear_cache()
        self.run_command([str(self.binary), "upgrade"], ok=False, **newer)
        self.assert_old()
        archive.write_bytes(original)
        self.clear_cache()
        self.run_command([str(self.binary), "upgrade"], **newer)
        selected = (self.prefix / "opt/kakoi/current").read_text().strip()
        self.assertTrue(selected.startswith(f"kakoi-{NEW[1:]}+g"))
        for name in FILES:
            self.assertTrue((self.prefix / "opt/kakoi/versions" / selected / name).is_file(), name)
        self.assertTrue((self.prefix / "opt/kakoi/versions" / self.old).is_dir())

    def test_manual_build_is_not_treated_as_managed(self):
        result = self.run_command([str(ROOT / "target/release/kakoi"), "upgrade"], ok=False)
        self.assertIn("manual installation", result.stderr)
        self.assertEqual(self.log.read_text(), "")


if __name__ == "__main__":
    unittest.main()
