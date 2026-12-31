"""Exercise the Windows MSI outside the source checkout."""
import ctypes
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import uuid
import winreg

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import native_dist
from site_walkthrough import html_code_blocks
import windows_msi


def log_tail(path):
    if path is None or not path.exists():
        return ""
    data = path.read_bytes()
    encoding = "utf-16" if data.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8"
    return data.decode(encoding, errors="replace")[-4000:]


def run(*command):
    print("MSI qualification:", *(ascii(str(part)) for part in command[:3]), flush=True)
    log = None
    if command[0] == "msiexec":
        log = Path(tempfile.gettempdir()) / f"kakoi-msi-{uuid.uuid4().hex}.log"
        command = (*command, "/L*v", str(log))
    try:
        result = subprocess.run(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                timeout=120)
    except subprocess.TimeoutExpired:
        print(ascii(log_tail(log)), flush=True)
        for probe in (("sc.exe", "query", "msiserver"),
                      ("tasklist", "/FI", "IMAGENAME eq msiexec.exe")):
            status = subprocess.run(probe, text=True, capture_output=True, timeout=15)
            print(probe, ascii(status.stdout), ascii(status.stderr), flush=True)
        raise
    if result.returncode not in (0, 3010):
        raise RuntimeError(f"{command!r}: {result.returncode}\n{log_tail(log)}")
    if log is not None:
        log.unlink(missing_ok=True)


def command_output(*command):
    result = subprocess.run(command, capture_output=True, timeout=90)
    if result.returncode:
        raise RuntimeError(f"{command!r}: {result.returncode}\n{result.stderr!r}")
    return result.stdout


def user_path():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, "Environment") as key:
            value, _ = winreg.QueryValueEx(key, "Path")
            return value
    except FileNotFoundError:
        return ""


def path_entries(value):
    return [entry for entry in value.split(";") if entry]


def check_documented_checksum(msi):
    sources = [(Path(__file__).resolve().parents[1] / "site" / lang / "setup" / "index.html")
               .read_text("utf-8") for lang in ("en", "ja")]
    snippets = [html_code_blocks(source, "powershell") for source in sources]
    if len(snippets[0]) != 1 or snippets[0] != snippets[1]:
        raise AssertionError("bilingual MSI checksum commands differ")
    result = subprocess.run(["pwsh", "-NoProfile", "-NonInteractive", "-Command", snippets[0][0]],
                            cwd=msi.parent, capture_output=True, timeout=30)
    if result.returncode:
        raise RuntimeError(f"documented MSI checksum check failed: {result.stderr!r}")
    sidecar = msi.with_name(msi.name + ".sha256")
    original = sidecar.read_bytes()
    try:
        sidecar.write_text("0" * 64 + "  " + msi.name + "\n", encoding="ascii")
        changed = subprocess.run(["pwsh", "-NoProfile", "-NonInteractive", "-Command", snippets[0][0]],
                                 cwd=msi.parent, capture_output=True, timeout=30)
        if changed.returncode == 0:
            raise AssertionError("documented MSI checksum check accepted a changed checksum")
    finally:
        sidecar.write_bytes(original)


def apps_registration():
    root = r"Software\Microsoft\Windows\CurrentVersion\Uninstall"
    matches = []
    for hive in (winreg.HKEY_CURRENT_USER, winreg.HKEY_LOCAL_MACHINE):
        try:
            with winreg.OpenKey(hive, root) as parent:
                for index in range(winreg.QueryInfoKey(parent)[0]):
                    with winreg.OpenKey(parent, winreg.EnumKey(parent, index)) as entry:
                        try:
                            if winreg.QueryValueEx(entry, "DisplayName")[0] == "Kakoi":
                                matches.append((winreg.QueryValueEx(entry, "DisplayVersion")[0],
                                                winreg.QueryValueEx(entry, "UninstallString")[0]))
                        except FileNotFoundError:
                            continue
        except FileNotFoundError:
            continue
    return matches


def install_at(msi, destination):
    """Pass a Unicode directory property directly to the Windows Installer API."""
    log = Path(tempfile.gettempdir()) / f"kakoi-msi-{uuid.uuid4().hex}.log"
    print("MSI qualification: custom directory", ascii(str(destination)), flush=True)
    command = (sys.executable, __file__, "--api-install", str(msi), str(destination), str(log))
    try:
        result = subprocess.run(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                timeout=120)
    except subprocess.TimeoutExpired:
        print(ascii(log_tail(log)), flush=True)
        raise
    if result.returncode not in (0, 3010):
        raise RuntimeError(f"Windows Installer API returned {result.returncode}\n{log_tail(log)}")
    log.unlink(missing_ok=True)


def api_install():
    dll = ctypes.WinDLL("msi")
    dll.MsiSetInternalUI.argtypes = (ctypes.c_uint, ctypes.c_void_p)
    dll.MsiSetInternalUI.restype = ctypes.c_uint
    dll.MsiEnableLogW.argtypes = (ctypes.c_uint, ctypes.c_wchar_p, ctypes.c_uint)
    dll.MsiEnableLogW.restype = ctypes.c_uint
    dll.MsiInstallProductW.argtypes = (ctypes.c_wchar_p, ctypes.c_wchar_p)
    dll.MsiInstallProductW.restype = ctypes.c_uint
    dll.MsiSetInternalUI(2, None)  # INSTALLUILEVEL_NONE
    status = dll.MsiEnableLogW(0x1fff, sys.argv[4], 0)
    if status:
        raise RuntimeError(f"MSI logging failed: {status}")
    sys.exit(dll.MsiInstallProductW(sys.argv[2],
             f'INSTALLFOLDER="{sys.argv[3]}" ADDLOCAL=Core REBOOT=ReallySuppress'))


def main():
    if os.name != "nt":
        raise RuntimeError("MSI tests require Windows")
    output, package = map(Path, sys.argv[1:3])
    msi, _ = windows_msi.verify(output, package)
    check_documented_checksum(msi)
    manifest = native_dist.verify(package, windows_msi.TARGET)
    with tempfile.TemporaryDirectory(prefix="kakoi-msi-") as tmp:
        default = Path(os.environ["LOCALAPPDATA"]) / "Saku0512" / "Kakoi"
        destination = Path(tmp) / "Unicode 日本語 space" / "Kakoi"
        destination.parent.mkdir()
        sentinel = destination / "other-project.txt"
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
        older_banner = f"Kakoi MSI fixture {older}".encode()
        stub = old_source / "older.rs"
        stub.write_text(f'fn main() {{ println!("Kakoi MSI fixture {older}"); }}\n', encoding="utf-8")
        run("rustc", "--edition=2021", str(stub), "-o", str(payload["bin/kakoi.exe"]))
        old_wxs = old_source / "older.wxs"
        old_wxs.write_text(windows_msi.wxs(payload, {"version": older}), encoding="utf-8")
        old_msi = old_source / "older.msi"
        run("wix", "build", "-arch", "x64", "-pdbtype", "none",
            "-ext", "WixToolset.UI.wixext/6.0.2",
            "-out", str(old_msi), str(old_wxs))
        args = ("msiexec", "/i", str(msi), "/qn", "/norestart", "ADDLOCAL=Core")
        before = path_entries(user_path())
        selected_bin = str(default / "bin")
        if selected_bin in before:
            raise AssertionError("test user PATH already contains the Kakoi bin directory")
        try:
            run("msiexec", "/i", str(old_msi), "/qn", "/norestart", "ADDLOCAL=Core")
            if command_output(str(default / "bin/kakoi.exe")).strip() != older_banner:
                raise AssertionError("older MSI did not install its distinct compiler fixture")
            run(*args)
            if path_entries(user_path()) != before:
                raise AssertionError("explicit Core-only install changed the user PATH")
            if manifest["version"].encode() not in command_output(str(default / "bin/kakoi.exe"), "--version"):
                raise AssertionError("MSI upgrade did not replace the older compiler fixture")
            if not (default / "manifest.json").is_file():
                raise AssertionError(f"default per-user MSI location missing: {default}")
            registration = apps_registration()
            if len(registration) != 1 or registration[0][0] != manifest["version"] or \
                    "msiexec" not in registration[0][1].lower():
                raise AssertionError(f"MSI is missing from the user Apps listing: {registration}")
            old_removal = subprocess.run(("msiexec", "/x", str(old_msi), "/qn", "/norestart"),
                                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                         timeout=120)
            if old_removal.returncode != 1605:
                raise AssertionError(f"older MSI remains registered: {old_removal.returncode}")
            run(*args)
        finally:
            run("msiexec", "/x", str(msi), "/qn", "/norestart")
        if apps_registration():
            raise AssertionError("MSI uninstall left an Apps listing")
        older_restored = False
        try:
            run("msiexec", "/i", str(old_msi), "/qn", "/norestart", "ADDLOCAL=Core")
            older_restored = True
            registration = apps_registration()
            if len(registration) != 1 or registration[0][0] != older:
                raise AssertionError(f"older MSI could not be restored: {registration}")
            for relative, path in payload.items():
                actual = default / relative
                if not actual.is_file() or actual.read_bytes() != path.read_bytes():
                    raise AssertionError(f"restored MSI payload differs: {relative}")
            if command_output(str(default / "bin/kakoi.exe")).strip() != older_banner:
                raise AssertionError("MSI rollback did not restore the older compiler fixture")
        finally:
            if older_restored:
                run("msiexec", "/x", str(old_msi), "/qn", "/norestart")
        if apps_registration():
            raise AssertionError("MSI rollback/uninstall left an Apps listing")
        custom_installed = False
        try:
            install_at(msi, destination)
            custom_installed = True
            sentinel.write_text("unrelated")
            for relative in (*manifest["files"], "manifest.json"):
                expected = contents[relative]
                actual = destination / relative
                if not actual.is_file() or actual.read_bytes() != expected:
                    raise AssertionError(f"MSI payload differs from tested archive: {relative}")
            binary = str(destination / "bin" / "kakoi.exe")
            clock = str(destination / "examples" / "clock.koi")
            banner = command_output(binary, "--version")
            if manifest["version"].encode() not in banner or windows_msi.TARGET.encode() not in banner:
                raise AssertionError(f"installed MSI compiler identity differs: {banner!r}")
            if b"Native link check passed" not in command_output(binary, "doctor"):
                raise AssertionError("installed MSI doctor failed")
            if command_output(binary, "run", clock, "-O0") != b"Saku 0\n":
                raise AssertionError("installed MSI clock output differs")
            built = Path(tmp) / "built 日本語.exe"
            run(binary, "build", clock, "-O0", "-o", str(built))
            if command_output(str(built)) != b"Saku 0\n":
                raise AssertionError("MSI native build output differs")
            install_at(msi, destination)
            if sentinel.read_text() != "unrelated":
                raise AssertionError("repeat MSI install removed unrelated files")
        finally:
            if custom_installed:
                run("msiexec", "/x", str(msi), "/qn", "/norestart")
        if any((destination / name).exists() for name in manifest["files"]):
            raise AssertionError("MSI uninstall left installed files")
        if sentinel.read_text() != "unrelated":
            raise AssertionError("MSI removed unrelated files")
        path_installed = False
        try:
            run("msiexec", "/i", str(msi), "/qn", "/norestart")
            path_installed = True
            selected = path_entries(user_path())
            if selected.count(selected_bin) != 1 or any(entry not in selected for entry in before):
                raise AssertionError("default MSI install did not append to the user PATH")
        finally:
            if path_installed:
                run("msiexec", "/x", str(msi), "/qn", "/norestart")
        if path_entries(user_path()) != before:
            raise AssertionError("MSI uninstall did not restore the user PATH")
    print("Upgraded, repeated, and uninstalled the MSI with default PATH and Core-only opt-out")


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--api-install":
        api_install()
    else:
        main()
