"""Exercise the Windows MSI outside the source checkout."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import uuid

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import native_dist
import windows_msi


def log_tail(path):
    if path is None or not path.exists():
        return ""
    data = path.read_bytes()
    encoding = "utf-16" if data.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8"
    return data.decode(encoding, errors="replace")[-4000:]


def run(*command):
    print("MSI qualification:", command[0], command[1:3], flush=True)
    log = None
    if command[0] == "msiexec":
        log = Path(tempfile.gettempdir()) / f"kakoi-msi-{uuid.uuid4().hex}.log"
        command = (*command, "/L*v", str(log))
    try:
        result = subprocess.run(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                timeout=120)
    except subprocess.TimeoutExpired:
        print(log_tail(log), flush=True)
        for probe in (("sc.exe", "query", "msiserver"),
                      ("tasklist", "/FI", "IMAGENAME eq msiexec.exe")):
            status = subprocess.run(probe, text=True, capture_output=True, timeout=15)
            print(probe, status.stdout, status.stderr, flush=True)
        raise
    if result.returncode not in (0, 3010):
        raise RuntimeError(f"{command!r}: {result.returncode}\n{log_tail(log)}")
    if log is not None:
        log.unlink(missing_ok=True)


def main():
    if os.name != "nt":
        raise RuntimeError("MSI tests require Windows")
    output, package = map(Path, sys.argv[1:3])
    msi, _ = windows_msi.verify(output, package)
    manifest = native_dist.verify(package, windows_msi.TARGET)
    with tempfile.TemporaryDirectory(prefix="kakoi-msi-") as tmp:
        default = Path(os.environ["LOCALAPPDATA"]) / "Saku0512" / "Kakoi"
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
        args = ("msiexec", "/i", str(msi), "/qn", "/norestart", "ADDLOCAL=Core")
        try:
            run("msiexec", "/i", str(old_msi), "/qn", "/norestart", "ADDLOCAL=Core")
            run(*args)
            if not (default / "manifest.json").is_file():
                raise AssertionError(f"default per-user MSI location missing: {default}")
            old_removal = subprocess.run(("msiexec", "/x", str(old_msi), "/qn", "/norestart"),
                                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                         timeout=120)
            if old_removal.returncode != 1605:
                raise AssertionError(f"older MSI remains registered: {old_removal.returncode}")
            run(*args)
        finally:
            run("msiexec", "/x", str(msi), "/qn", "/norestart")
        custom_args = ("msiexec", "/i", str(msi), "/qn", "/norestart",
                       f'INSTALLFOLDER="{destination}"', "ADDLOCAL=Core")
        custom_installed = False
        try:
            run(*custom_args)
            custom_installed = True
            for relative in (*manifest["files"], "manifest.json"):
                expected = contents[relative]
                actual = destination / relative
                if not actual.is_file() or actual.read_bytes() != expected:
                    raise AssertionError(f"MSI payload differs from tested archive: {relative}")
            run(str(destination / "bin" / "kakoi.exe"), "run", str(destination / "examples" / "clock.koi"))
            run(*custom_args)
        finally:
            if custom_installed:
                run("msiexec", "/x", str(msi), "/qn", "/norestart")
        if any((destination / name).exists() for name in manifest["files"]):
            raise AssertionError("MSI uninstall left installed files")
        if sentinel.read_text() != "unrelated":
            raise AssertionError("MSI removed unrelated files")
    print("Upgraded, repeated, and uninstalled the exact tested MSI payload")


if __name__ == "__main__":
    main()
