"""Exercise the Windows MSI outside the source checkout."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import native_dist
import windows_msi


def run(*command):
    print("MSI qualification:", command[0], command[1:3], flush=True)
    result = subprocess.run(command, text=True, capture_output=True, timeout=180)
    if result.returncode not in (0, 3010):
        raise RuntimeError(f"{command!r}: {result.returncode}\n{result.stdout}\n{result.stderr}")


def main():
    if os.name != "nt":
        raise RuntimeError("MSI tests require Windows")
    output, package = map(Path, sys.argv[1:3])
    msi, _ = windows_msi.verify(output, package)
    manifest = native_dist.verify(package, windows_msi.TARGET)
    with tempfile.TemporaryDirectory(prefix="kakoi-msi-") as tmp:
        destination = Path(tmp) / "Unicode 日本語 space" / "Kakoi"
        destination.parent.mkdir()
        sentinel = destination.parent / "other-project.txt"
        sentinel.write_text("unrelated")
        contents = native_dist.archive_contents(package / (package.name + ".zip"),
                                                package.name, windows_msi.TARGET)
        major, minor, patch = map(int, manifest["version"].split("."))
        older = (f"{major}.{minor}.{patch-1}" if patch else
                 f"{major}.{minor-1}.99" if minor else f"{major-1}.99.99")
        if older.startswith("-"):
            raise AssertionError("version has no testable predecessor")
        old_source = Path(tmp) / "older"
        old_source.mkdir()
        payload = {}
        for relative, data in contents.items():
            path = old_source / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
            payload[relative] = path
        old_wxs = old_source / "older.wxs"
        old_wxs.write_text(windows_msi.wxs(payload, {"version": older}), encoding="utf-8")
        old_msi = old_source / "older.msi"
        run("wix", "build", "-arch", "x64", "-pdbtype", "none",
            "-ext", "WixToolset.UI.wixext/6.0.2",
            "-out", str(old_msi), str(old_wxs))
        args = ("msiexec", "/i", str(msi), "/qn", "/norestart",
                f"INSTALLFOLDER={destination}", "ADDLOCAL=Core")
        try:
            run("msiexec", "/i", str(old_msi), "/qn", "/norestart",
                f"INSTALLFOLDER={destination}", "ADDLOCAL=Core")
            run(*args)
            for relative in (*manifest["files"], "manifest.json"):
                expected = contents[relative]
                actual = destination / relative
                if not actual.is_file() or actual.read_bytes() != expected:
                    raise AssertionError(f"MSI payload differs from tested archive: {relative}")
            run(str(destination / "bin" / "kakoi.exe"), "run", str(destination / "examples" / "clock.koi"))
            old_removal = subprocess.run(("msiexec", "/x", str(old_msi), "/qn", "/norestart"),
                                         capture_output=True, timeout=180)
            if old_removal.returncode != 1605:
                raise AssertionError(f"older MSI remains registered: {old_removal.returncode}")
            run(*args)
        finally:
            run("msiexec", "/x", str(msi), "/qn", "/norestart")
        if any((destination / name).exists() for name in manifest["files"]):
            raise AssertionError("MSI uninstall left installed files")
        if sentinel.read_text() != "unrelated":
            raise AssertionError("MSI removed unrelated files")
    print("Upgraded, repeated, and uninstalled the exact tested MSI payload")


if __name__ == "__main__":
    main()
