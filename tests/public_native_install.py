"""Exercise the documented one-liner with the exact native package tested on this host."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import native_dist
import native_install
from public_install import release as fixture_release

SITE = "https://saku0512.github.io/Kakoi/install.sh"
ONE_LINER = f"curl -fsSL {SITE} | sh"


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def run(args, env, cwd, expected=0):
    result = subprocess.run(args, cwd=cwd, env=env, capture_output=True, timeout=120)
    require(result.returncode == expected,
            f"{args!r}: exit {result.returncode}, expected {expected}\n"
            + result.stdout.decode("utf-8", "replace") + result.stderr.decode("utf-8", "replace"))
    return result


def main(package_root):
    target = native_install.host_target()
    packages = list(package_root.iterdir())
    require(len(packages) == 1 and packages[0].is_dir(), "expected one qualified native package")
    package = packages[0]
    manifest = native_dist.verify(package, target)
    tag = "v" + manifest["version"]
    with tempfile.TemporaryDirectory(prefix="kakoi-public-native-") as tmp:
        work = Path(tmp)
        assets = work / "releases" / tag
        assets.mkdir(parents=True)
        for asset in package.iterdir():
            shutil.copy2(asset, assets / asset.name)
        candidate = assets / "candidate.json"
        candidate.write_bytes(native_dist.json_bytes({
            "schema": 2, "tag": tag, "compiler": manifest["version"],
            "revision": manifest["revision"],
        }))
        (assets / "SHA256SUMS").write_text("".join(
            f"{native_install.digest(path)}  {path.name}\n"
            for path in sorted(assets.iterdir()) if path.is_file()
        ), encoding="ascii")
        older_tag = "v0.0.0"
        require(tag != older_tag, "native upgrade fixture needs an older version")
        older_revision = "0" * 40
        fixture_release(assets.parent, older_tag, target, older_revision)
        older_selected = native_dist.archive_name("0.0.0", target, older_revision)
        commands = work / "commands"
        commands.mkdir()
        curl = commands / "curl"
        curl.write_text('''#!/bin/sh
output=
url=
while [ "$#" -gt 0 ]; do
  case "$1" in
    -o) output=$2; shift 2;;
    -w) shift 2;;
    --proto) shift 2;;
    --tlsv1.2|-*) shift;;
    *) url=$1; shift;;
  esac
done
printf '%s\\n' "$url" >> "$MOCK_LOG"
case "$url" in
  https://saku0512.github.io/Kakoi/install.sh)
    if [ -n "$output" ]; then cp "$MOCK_SCRIPT" "$output"; else cat "$MOCK_SCRIPT"; fi ;;
  https://github.com/Saku0512/Kakoi/releases/latest)
    printf 'https://github.com/Saku0512/Kakoi/releases/tag/%s' "$MOCK_TAG" ;;
  https://github.com/Saku0512/Kakoi/releases/download/*)
    item=${url#*/releases/download/}; tag=${item%%/*}; name=${item#*/}
    cp "$MOCK_RELEASES/$tag/$name" "$output" ;;
  *) exit 22 ;;
esac
''', encoding="utf-8")
        curl.chmod(0o755)
        home = work / "user space 日本語"
        home.mkdir()
        prefix = home / ".local"
        log = work / "urls"
        env = {**os.environ, "PATH": str(commands) + os.pathsep + os.environ["PATH"],
               "HOME": str(home), "MOCK_LOG": str(log),
               "MOCK_SCRIPT": str(ROOT / "site/install.sh"), "MOCK_TAG": tag,
               "MOCK_RELEASES": str(assets.parent)}
        env.pop("KAKOI_INSTALL_PREFIX", None)
        outside = work / "empty source-independent directory"
        outside.mkdir()
        run(["sh", "-c", ONE_LINER], env, outside)
        calls = log.read_text("utf-8").splitlines()
        require(calls[:2] == [SITE, "https://github.com/Saku0512/Kakoi/releases/latest"]
                and calls.count(calls[1]) == 1 and len(calls) == 7
                and all(f"/releases/download/{tag}/" in url for url in calls[2:]),
                f"one-liner did not pin a single release: {calls}")
        selected = (prefix / "opt/kakoi/current").read_text("utf-8").strip()
        require(selected == package.name and selected.endswith("-" + target),
                "wrong native package selected")
        binary = prefix / "bin/kakoi"
        banner = run([str(binary), "--version"], env, outside).stdout.decode("utf-8")
        require(manifest["version"] in banner and f"| {target} |" in banner,
                f"installed compiler version/target differs: {banner}")
        require(run(["sh", "-c", 'export PATH="$HOME/.local/bin:$PATH"; kakoi --version'],
                    env, outside).stdout.decode("utf-8") == banner,
                "documented PATH command did not select the installed launcher")
        doctor = run([str(binary), "doctor"], env, outside)
        require(b"Native link check passed" in doctor.stdout, "installed doctor failed")
        clock = prefix / "opt/kakoi/versions" / selected / "examples/clock.koi"
        require(run([str(binary), "run", str(clock), "-O0"], env, outside).stdout == b"Saku 0\n",
                "installed clock failed")
        built = outside / "clock 日本語"
        run([str(binary), "build", str(clock), "-O0", "-o", str(built)], env, outside)
        require(run([str(built)], env, outside).stdout == b"Saku 0\n", "native build failed")
        saved = outside / "install.sh"
        run(["curl", "-fsSL", SITE, "-o", str(saved)], env, outside)
        require(saved.read_bytes() == (ROOT / "site/install.sh").read_bytes(),
                "saved installer differs from the reviewed script")
        run(["sh", "install.sh", "install", tag], env, outside)
        require((prefix / "opt/kakoi/current").read_text("utf-8").strip() == selected,
                "repeat install changed the active package")
        run(["sh", "install.sh", "install", older_tag], env, outside)
        require((prefix / "opt/kakoi/current").read_text("utf-8").strip() == older_selected,
                "older fixture did not activate")
        require(run([str(binary)], env, outside).stdout == b"kakoi fixture\n",
                "older launcher did not select the older package")
        run(["sh", "-c", ONE_LINER], env, outside)
        require((prefix / "opt/kakoi/current").read_text("utf-8").strip() == selected,
                "upgrade did not reactivate the qualified native package")
        require(run([str(binary), "--version"], env, outside).stdout.decode("utf-8") == banner,
                "upgrade did not select the qualified compiler")
        run(["sh", "install.sh", "rollback", older_tag], env, outside)
        require((prefix / "opt/kakoi/current").read_text("utf-8").strip() == older_selected,
                "rollback did not activate the older package")
        require(run([str(binary)], env, outside).stdout == b"kakoi fixture\n",
                "rollback did not switch the launcher")
        run(["sh", "install.sh", "rollback", tag], env, outside)
        require(run([str(binary), "--version"], env, outside).stdout.decode("utf-8") == banner,
                "reactivation did not restore the qualified compiler")
        run(["sh", "install.sh", "uninstall", older_tag], env, outside)
        require(not (prefix / "opt/kakoi/versions" / older_selected).exists(),
                "older package remains after uninstall")
        run(["sh", "install.sh", "uninstall", tag], env, outside)
        require(not (prefix / "bin/kakoi").exists() and
                not (prefix / "opt/kakoi/versions" / selected).exists(),
                "uninstall left a managed native package")
    print(f"Qualified documented one-liner, doctor, clock and native build on {target}")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
