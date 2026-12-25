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
    result = subprocess.run(command, text=True, capture_output=True)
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
        args = ("msiexec", "/i", str(msi), "/qn", "/norestart",
                f"INSTALLFOLDER={destination}", "ADDLOCAL=Core")
        try:
            run(*args)
            for relative in (*manifest["files"], "manifest.json"):
                expected = native_dist.archive_contents(package / (package.name + ".zip"),
                                                        package.name, windows_msi.TARGET)[relative]
                actual = destination / relative
                if not actual.is_file() or actual.read_bytes() != expected:
                    raise AssertionError(f"MSI payload differs from tested archive: {relative}")
            run(str(destination / "bin" / "kakoi.exe"), "run", str(destination / "examples" / "clock.koi"))
        finally:
            run("msiexec", "/x", str(msi), "/qn", "/norestart")
        if any((destination / name).exists() for name in manifest["files"]):
            raise AssertionError("MSI uninstall left installed files")
        if sentinel.read_text() != "unrelated":
            raise AssertionError("MSI removed unrelated files")
    print("Installed and uninstalled the exact tested MSI payload")


if __name__ == "__main__":
    main()
