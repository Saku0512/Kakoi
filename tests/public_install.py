"""Run the published POSIX bootstrap against sealed local release fixtures."""
import hashlib
import json
import os
from pathlib import Path
import pty
import select
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import native_dist

REVISION = "a" * 40
TARGET = "x86_64-unknown-linux-gnu"
SCRIPT = ROOT / "site/install.sh"
FILES = {
    "bin/kakoi": b"#!/bin/sh\necho kakoi fixture\n",
    "bin/kakoic": b"#!/bin/sh\necho kakoic fixture\n",
    "lib/kakoi/libkakoi_runtime.a": b"runtime",
    "LICENSE": b"license",
    "NOTICES.md": b"notices",
    "INSTALL.md": b"instructions",
    "install.py": b"manual recovery",
    "examples/clock.koi": b"clock",
    "examples/battle.koi": b"battle",
    "examples/sum.koi": b"sum",
    "examples/functions.koi": b"functions",
}
RESERVATION_FILES = {
    "examples/reservation.koi": b"reservation",
    "examples/rejected/reservation-reversed.koi": b"reversed",
    "examples/rejected/reservation-empty.koi": b"empty",
    "examples/rejected/reservation-name.koi": b"name",
    "examples/rejected/reservation-swapped-ids.koi": b"swapped",
}
V040_FILES = {
    "examples/prorated-charge.koi": b"charge",
    "examples/booking-batch.koi": b"batch",
    "examples/rejected/prorated-charge-zero-divisor.koi": b"zero divisor",
    "examples/rejected/prorated-charge-overflow.koi": b"overflow",
    "examples/rejected/prorated-charge-invalid-correction.koi": b"correction",
    "examples/rejected/booking-batch-duplicate.koi": b"duplicate",
    "examples/rejected/booking-batch-unsorted.koi": b"unsorted",
    "examples/rejected/booking-batch-index.koi": b"index",
    "examples/rejected/booking-batch-invariant.koi": b"invariant",
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def release(base, tag, target=TARGET, revision=REVISION, files=FILES):
    directory = base / tag
    directory.mkdir(parents=True)
    stem = native_dist.archive_name(tag[1:], target, revision)
    payload = {**files, "manifest.json": native_dist.json_bytes({
        "schema": 1, "version": tag[1:], "target": target, "revision": revision,
        "files": {name: digest(data) for name, data in files.items()},
    })}
    archive_name = stem + ".tar.gz"
    archive = native_dist.archive_bytes(stem, target, payload)
    assets = {
        archive_name: archive,
        stem + ".sha256": f"{digest(archive)}  {archive_name}\n".encode(),
        stem + ".dependencies.json": native_dist.json_bytes({
            "schema": 1, "name": stem, "target": target, "version": tag[1:],
            "revision": revision, "archive_sha256": digest(archive),
            "cargo": [{"name": "example", "version": "1.0.0", "license": "MIT",
                       "copyright": "fixture", "source_sha256": "a" * 64,
                       "scope": "normal"}],
        }),
        "candidate.json": native_dist.json_bytes({
            "schema": 2, "tag": tag, "compiler": tag[1:], "revision": revision,
        }),
    }
    assets["SHA256SUMS"] = "".join(
        f"{digest(data)}  {name}\n" for name, data in sorted(assets.items())
    ).encode()
    for name, data in assets.items():
        (directory / name).write_bytes(data)
    return directory


def mock_commands(path):
    commands = {
        "uname": '''#!/bin/sh
case "$1" in -s) echo "${MOCK_SYSTEM:-Linux}";; -m) echo "${MOCK_ARCH:-x86_64}";; esac
''',
        "getconf": '''#!/bin/sh
case "${MOCK_LIBC:-gnu}" in gnu) echo 'glibc 2.40';; *) exit 1;; esac
''',
        "ldd": '''#!/bin/sh
case "${MOCK_LIBC:-gnu}" in gnu) echo 'ldd (GNU libc)';; musl) echo 'musl libc';; *) exit 1;; esac
''',
        "curl": '''#!/bin/sh
output=
url=
while [ "$#" -gt 0 ]; do
  case "$1" in -o) output=$2; shift 2;; -w) shift 2;; --proto|--tlsv1.2) shift; if [ "$1" = '=https' ]; then shift; fi;; -*) shift;; *) url=$1; shift;; esac
done
printf '%s\\n' "$url" >> "$MOCK_LOG"
case "$url" in
  https://saku0512.github.io/Kakoi/install.sh) cat "$MOCK_SCRIPT" ;;
  */releases/latest) printf 'https://github.com/Saku0512/Kakoi/releases/tag/%s' "${MOCK_LATEST:-v0.2.0}" ;;
  */releases/download/*)
    tag=${url#*/releases/download/}; name=${tag#*/}; tag=${tag%%/*}
    [ "$name" != "${MOCK_MISSING:-not-an-asset}" ] || exit 22
    if [ "$name" = "${MOCK_TRUNCATE:-not-an-asset}" ]; then
      dd if="$MOCK_RELEASES/$tag/$name" of="$output" bs=1 count=16 2>/dev/null
      exit 23
    fi
    cp "$MOCK_RELEASES/$tag/$name" "$output" ;;
  *) exit 22 ;;
esac
''',
    }
    for name, content in commands.items():
        file = path / name
        file.write_text(content)
        file.chmod(0o755)


class PublicInstaller(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.assets = self.root / "releases"
        release(self.assets, "v0.2.0")
        release(self.assets, "v0.2.1", revision="b" * 40)
        self.mocks = self.root / "commands"
        self.mocks.mkdir()
        mock_commands(self.mocks)
        self.prefix = self.root / "user 日本語" / ".local"
        self.log = self.root / "urls"
        self.stage_root = self.root / "temporary downloads"
        self.stage_root.mkdir()
        self.env = {**os.environ, "PATH": str(self.mocks) + os.pathsep + os.environ["PATH"],
                    "MOCK_RELEASES": str(self.assets), "MOCK_LOG": str(self.log),
                    "MOCK_SCRIPT": str(SCRIPT), "TMPDIR": str(self.stage_root),
                    "KAKOI_INSTALL_PREFIX": str(self.prefix)}

    def run_install(self, *args, ok=True, **env):
        result = subprocess.run(["sh", str(SCRIPT), *args], env={**self.env, **env},
                                text=True, capture_output=True, timeout=30)
        if ok:
            self.assertEqual(result.returncode, 0, result.stderr)
        else:
            self.assertNotEqual(result.returncode, 0, result.stdout)
        return result

    def active(self):
        return (self.prefix / "opt/kakoi/current").read_text().strip()

    def assert_prior_intact(self, selected, launcher):
        self.assertEqual(self.active(), selected)
        self.assertEqual((self.prefix / "bin/kakoi").read_bytes(), launcher)
        self.assertEqual([p.name for p in (self.prefix / "opt/kakoi/versions").iterdir()],
                         [selected])
        self.assertFalse((self.prefix / "opt/kakoi/.install-lock").exists())
        self.assertEqual(list(self.stage_root.iterdir()), [])

    def test_latest_pinned_install_repeat_rollback_and_uninstall(self):
        self.run_install("install", "v0.2.0")
        first = self.active()
        self.assertEqual(subprocess.check_output([str(self.prefix / "bin/kakoi")], text=True),
                         "kakoi fixture\n")
        self.run_install("install", "v0.2.0")
        self.assertEqual(self.active(), first)
        self.run_install(MOCK_LATEST="v0.2.1")
        self.assertNotEqual(self.active(), first)
        self.assertEqual(self.log.read_text().count("/releases/latest"), 1)
        self.assertTrue(all("/v0.2.1/" in url for url in
                            self.log.read_text().splitlines()[-5:]))
        self.run_install("rollback", "v0.2.0")
        self.assertEqual(self.active(), first)
        self.run_install("uninstall", "v0.2.1")
        self.assertEqual(self.active(), first)
        self.run_install("uninstall")
        self.assertFalse((self.prefix / "opt/kakoi/current").exists())
        self.assertFalse((self.prefix / "bin/kakoi").exists())

    def test_checksum_and_missing_download_preserve_prior_version(self):
        self.run_install("install", "v0.2.0")
        first = self.active()
        launcher = (self.prefix / "bin/kakoi").read_bytes()
        failed = self.run_install("install", "v0.2.1", ok=False, MOCK_MISSING="candidate.json")
        self.assertIn("Kakoi install: download failed", failed.stderr)
        self.assertNotIn("Kakoi install:", failed.stdout)
        self.assert_prior_intact(first, launcher)
        newer = self.assets / "v0.2.1"
        archive = next(newer.glob("*.tar.gz"))
        archive.write_bytes(archive.read_bytes() + b"tampered")
        self.run_install("install", "v0.2.1", ok=False)
        self.assert_prior_intact(first, launcher)

    def test_legacy_current_v040_and_mixed_payload_inventories(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            assets = root / "releases"
            release(assets, "v0.2.0")
            release(assets, "v0.2.1", files={**FILES, **RESERVATION_FILES})
            release(assets, "v0.2.2", files={**FILES, **RESERVATION_FILES, **V040_FILES})
            mixed = dict(FILES)
            mixed.pop("examples/clock.koi")
            mixed["examples/reservation.koi"] = RESERVATION_FILES["examples/reservation.koi"]
            release(assets, "v0.2.3", files=mixed)
            common = {"MOCK_RELEASES": str(assets)}
            self.run_install("install", "v0.2.0", **common)
            self.run_install("install", "v0.2.1", **common)
            self.run_install("install", "v0.2.2", **common)
            selected = self.active()
            self.run_install("install", "v0.2.3", ok=False, **common)
            self.assertEqual(self.active(), selected)

    def test_interrupted_download_and_stale_metadata_preserve_prior_version(self):
        self.run_install("install", "v0.2.0")
        first = self.active()
        launcher = (self.prefix / "bin/kakoi").read_bytes()
        newer = self.assets / "v0.2.1"
        archive = next(newer.glob("*.tar.gz"))
        self.run_install("install", "v0.2.1", ok=False, MOCK_TRUNCATE=archive.name)
        self.assert_prior_intact(first, launcher)
        metadata = next(newer.glob("*.dependencies.json"))
        document = json.loads(metadata.read_bytes())
        document["target"] = "aarch64-apple-darwin"
        metadata.write_bytes(native_dist.json_bytes(document))
        sums = newer / "SHA256SUMS"
        original = sums.read_text("ascii")
        from hashlib import sha256
        sums.write_text(original.replace(
            next(line for line in original.splitlines() if line.endswith("  " + metadata.name)),
            f"{sha256(metadata.read_bytes()).hexdigest()}  {metadata.name}"), encoding="ascii")
        self.run_install("install", "v0.2.1", ok=False)
        self.assert_prior_intact(first, launcher)

    def test_pipe_usage_and_modified_existing_package(self):
        result = subprocess.run(["sh", "-c",
                                 "curl -fsSL https://saku0512.github.io/Kakoi/install.sh | sh"],
                                env=self.env, text=True, capture_output=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Kakoi compiler installer", result.stdout)
        self.assertIn("Downloading v0.2.0", result.stdout)
        self.assertIn("Verifying release checksums", result.stdout)
        self.assertIn("Activating Kakoi", result.stdout)
        self.assertNotIn("\x1b", result.stdout + result.stderr)
        self.assertNotIn("[#####]", result.stdout)
        self.assertEqual(self.log.read_text().splitlines()[:2],
                         ["https://saku0512.github.io/Kakoi/install.sh",
                          "https://github.com/Saku0512/Kakoi/releases/latest"])
        active = self.active()
        package = self.prefix / "opt/kakoi/versions" / active
        (package / "examples/clock.koi").write_text("changed")
        self.run_install("install", "v0.2.0", ok=False)
        self.assertEqual(self.active(), active)
        self.run_install("uninstall", ok=False)
        self.assertEqual(self.active(), active)

    def test_terminal_color_and_plain_accessible_output(self):
        master, slave = pty.openpty()
        try:
            process = subprocess.Popen(["sh", str(SCRIPT), "install", "v0.2.0"],
                                       env={**self.env, "TERM": "xterm", "NO_COLOR": ""},
                                       stdin=subprocess.DEVNULL,
                                       stdout=slave, stderr=slave)
            os.close(slave)
            slave = -1
            chunks = []
            while True:
                ready, _, _ = select.select([master], [], [], 30)
                self.assertTrue(ready, "interactive installer stopped producing output")
                try:
                    data = os.read(master, 4096)
                except OSError:
                    break
                if not data:
                    break
                chunks.append(data)
            self.assertEqual(process.wait(timeout=30), 0)
            display = b"".join(chunks)
            self.assertIn(b"\x1b[1;36m", display)
            self.assertIn(b"KAKOI / compiler installer", display)
            self.assertIn(b"[#----]", display)
            self.assertIn(b"[#####]", display)
            self.assertIn(b"[OK] Kakoi is ready", display)
        finally:
            os.close(master)
            if slave != -1:
                os.close(slave)
        plain = self.run_install("install", "v0.2.0", NO_COLOR="1")
        self.assertNotIn("\x1b", plain.stdout + plain.stderr)

    def test_extra_package_directory_is_not_removed(self):
        self.run_install("install", "v0.2.0")
        active = self.active()
        package = self.prefix / "opt/kakoi/versions" / active
        (package / "mine").mkdir()
        self.run_install("uninstall", ok=False)
        self.assertTrue((package / "mine").exists())
        self.assertEqual(self.active(), active)

    def test_simultaneous_install_does_not_nest_a_second_package(self):
        barrier = self.root / "barrier"
        barrier.mkdir()
        mkdir = self.mocks / "mkdir"
        mkdir.write_text('''#!/bin/sh
case "$1" in */.install-lock)
  touch "$MOCK_BARRIER/start-$$"
  while [ "$(find "$MOCK_BARRIER" -name 'start-*' | wc -l)" -lt 2 ]; do sleep 0.02; done
  /bin/mkdir "$@"
  status=$?
  touch "$MOCK_BARRIER/done-$$"
  while [ "$(find "$MOCK_BARRIER" -name 'done-*' | wc -l)" -lt 2 ]; do sleep 0.02; done
  exit "$status"
  ;;
esac
exec /bin/mkdir "$@"
''')
        mkdir.chmod(0o755)
        env = {**self.env, "MOCK_BARRIER": str(barrier)}
        processes = [subprocess.Popen(["sh", str(SCRIPT), "install", "v0.2.0"],
                                      env=env, text=True, stdout=subprocess.PIPE,
                                      stderr=subprocess.PIPE) for _ in range(2)]
        results = [(process.returncode, stderr)
                   for process in processes
                   for _, stderr in [process.communicate(timeout=30)]]
        self.assertEqual(sorted(code for code, _ in results), [0, 1], results)
        versions = self.prefix / "opt/kakoi/versions"
        self.assertFalse(list(versions.glob("*/package")))
        self.assertEqual(subprocess.check_output([str(self.prefix / "bin/kakoi")], text=True),
                         "kakoi fixture\n")
        mkdir.unlink()
        self.run_install("install", "v0.2.0")
        self.run_install("uninstall")

    def test_unsupported_host_and_libc_fail_before_download(self):
        for args in ({"MOCK_ARCH": "mips64"}, {"MOCK_LIBC": "unknown"},
                     {"MOCK_SYSTEM": "FreeBSD"},
                     {"KAKOI_INSTALL_PREFIX": "///"}):
            with self.subTest(args=args):
                self.run_install(ok=False, **args)
                self.assertFalse(self.log.exists())

    def test_other_supported_target_selection(self):
        for system, arch, libc, target in (
            ("Linux", "aarch64", "musl", "aarch64-unknown-linux-musl"),
            ("Darwin", "arm64", "gnu", "aarch64-apple-darwin"),
            ("Darwin", "x86_64", "gnu", "x86_64-apple-darwin"),
        ):
            with self.subTest(target=target), tempfile.TemporaryDirectory() as tmp:
                assets = Path(tmp) / "releases"
                release(assets, "v0.2.0", target=target)
                self.run_install("install", "v0.2.0", MOCK_SYSTEM=system, MOCK_ARCH=arch,
                                 MOCK_LIBC=libc, MOCK_RELEASES=str(assets),
                                 KAKOI_INSTALL_PREFIX=str(Path(tmp) / "prefix"))

    def test_real_host_detection_and_native_shell_tools(self):
        target = native_dist.installer.host_target()
        assets = self.root / "native-releases"
        release(assets, "v0.2.0", target=target)
        commands = self.root / "curl-only"
        commands.mkdir()
        curl = commands / "curl"
        curl.write_bytes((self.mocks / "curl").read_bytes())
        curl.chmod(0o755)
        prefix = self.root / "native-prefix"
        result = subprocess.run(["sh", str(SCRIPT), "install", "v0.2.0"],
                                env={**self.env, "PATH": str(commands) + os.pathsep + os.environ["PATH"],
                                     "MOCK_RELEASES": str(assets),
                                     "KAKOI_INSTALL_PREFIX": str(prefix)},
                                text=True, capture_output=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue((prefix / "opt/kakoi/current").read_text().strip().endswith("-" + target))
        self.assertEqual(subprocess.check_output([str(prefix / "bin/kakoi")], text=True),
                         "kakoi fixture\n")


if __name__ == "__main__":
    unittest.main()
