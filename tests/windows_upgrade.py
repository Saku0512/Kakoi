"""Exercise `kakoi upgrade` against a sealed local MSI release on Windows."""
import ctypes
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import native_dist
import windows_msi
from msi_install import (apps_registration, command_output, install_at, path_entries,
                         run, user_path)


MOCK_CURL = r'''
use std::{env, fs, path::PathBuf};
fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let url = args.last().expect("URL");
    let tag = env::var("MOCK_TAG").expect("tag");
    let revision = env::var("MOCK_REVISION").expect("revision");
    let repo = "https://github.com/Saku0512/Kakoi/releases";
    if url == "https://api.github.com/repos/Saku0512/Kakoi/releases/latest" {
        print!("{{\"tag_name\":\"{tag}\",\"draft\":false,\"prerelease\":false,\"html_url\":\"{repo}/tag/{tag}\",\"assets\":[{{\"name\":\"candidate.json\",\"browser_download_url\":\"{repo}/download/{tag}/candidate.json\"}},{{\"name\":\"SHA256SUMS\",\"browser_download_url\":\"{repo}/download/{tag}/SHA256SUMS\"}}]}}");
    } else if url == &format!("https://api.github.com/repos/Saku0512/Kakoi/git/ref/tags/{tag}") {
        print!("{{\"ref\":\"refs/tags/{tag}\",\"object\":{{\"type\":\"commit\",\"sha\":\"{revision}\"}}}}");
    } else if let Some(name) = url.strip_prefix(&format!("{repo}/download/{tag}/")) {
        let index = args.iter().position(|arg| arg == "-o").expect("output flag");
        let output = PathBuf::from(&args[index + 1]);
        let source = PathBuf::from(env::var("MOCK_RELEASES").expect("releases")).join(name);
        fs::copy(source, &output).expect("copy release asset");
        if env::var_os("MOCK_TAMPER_MSI").is_some() && name.ends_with(".msi") {
            use std::io::Write;
            fs::OpenOptions::new().append(true).open(output).unwrap().write_all(b"tampered").unwrap();
        }
    } else {
        std::process::exit(22);
    }
}
'''


def digest(path):
    return native_dist.sha(path.read_bytes())


def make_release(package, stage):
    original = native_dist.verify(package, windows_msi.TARGET)
    version = original["version"]
    major, minor, patch = map(int, version.split("."))
    newer = f"{major}.{minor}.{patch + 1}"
    tag = "v" + newer
    revision = "b" * 40
    stem = f"kakoi-{newer}+g{revision[:12]}-{windows_msi.TARGET}"
    archive = stage / (stem + ".zip")
    archive.write_bytes(b"local MSI upgrade fixture")
    payload = native_dist.archive_contents(package / (package.name + ".zip"),
                                           package.name, windows_msi.TARGET)
    manifest = json.loads(payload["manifest.json"])
    manifest["version"] = newer
    manifest["revision"] = revision
    payload["manifest.json"] = native_dist.json_bytes(manifest)
    source = stage / "source"
    source.mkdir()
    files = {}
    for relative, data in payload.items():
        path = source / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        files[relative] = path
    wxs = source / "newer.wxs"
    wxs.write_text(windows_msi.wxs(files, manifest), encoding="utf-8")
    msi = stage / (stem + ".msi")
    run("wix", "build", "-arch", "x64", "-pdbtype", "none",
        "-ext", "WixToolset.UI.wixext/6.0.2", "-out", str(msi), str(wxs))
    metadata = stage / (msi.name + ".json")
    metadata.write_bytes(native_dist.json_bytes(windows_msi.metadata(msi, archive, manifest)))
    sidecar = stage / (msi.name + ".sha256")
    sidecar.write_text(f"{digest(msi)}  {msi.name}\n", encoding="ascii")
    candidate = {"schema": 2, "tag": tag, "compiler": newer,
                 "revision": revision, "repository": "Saku0512/Kakoi",
                 "targets": {windows_msi.TARGET: {
                     "archive": archive.name, "sbom": stem + ".sbom.spdx.json",
                     "sha256": {archive.name: digest(archive)}}},
                 "installers": {"windows_x64": {
                     "msi": msi.name, "metadata": metadata.name,
                     "code_signing": "unsigned",
                     "sha256": {p.name: digest(p)
                                for p in (msi, sidecar, metadata)}}}}
    index = stage / "candidate.json"
    index.write_bytes(native_dist.json_bytes(candidate))
    sums = stage / "SHA256SUMS"
    sums.write_text("".join(f"{digest(p)}  {p.name}\n"
                            for p in (index, msi, sidecar, metadata)), encoding="ascii")
    return tag, revision, msi


def main():
    if os.name != "nt":
        raise RuntimeError("Windows MSI upgrade tests require Windows")
    output, package = map(Path, sys.argv[1:3])
    current, _ = windows_msi.verify(output, package)
    root = Path(os.environ["LOCALAPPDATA"]) / "Saku0512" / "Kakoi"
    before_path = path_entries(user_path())
    with tempfile.TemporaryDirectory(prefix="kakoi-upgrade-msi-") as tmp:
        stage = Path(tmp)
        releases = stage / "releases"
        releases.mkdir()
        tag, revision, newer = make_release(package, releases)
        msi_api = ctypes.WinDLL("msi")
        msi_api.MsiOpenPackageW.argtypes = (ctypes.c_wchar_p, ctypes.POINTER(ctypes.c_uint))
        msi_api.MsiOpenPackageW.restype = ctypes.c_uint
        msi_api.MsiCloseHandle.argtypes = (ctypes.c_uint,)
        handle = ctypes.c_uint()
        status = msi_api.MsiOpenPackageW(str(newer), ctypes.byref(handle))
        if status:
            raise AssertionError(f"fixture MSI cannot be opened: {status}")
        msi_api.MsiCloseHandle(handle)
        manual_root = stage / "manual"
        for relative, data in native_dist.archive_contents(
                package / (package.name + ".zip"), package.name, windows_msi.TARGET).items():
            path = manual_root / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        manual = subprocess.run([manual_root / "bin/kakoi.exe", "upgrade"],
                                capture_output=True, text=True, timeout=20)
        if manual.returncode == 0 or "manual installation" not in manual.stderr:
            raise AssertionError(f"manual archive was treated as an MSI install: {manual!r}")
        mock_source = stage / "curl.rs"
        mock_source.write_text(MOCK_CURL, encoding="utf-8")
        mock_curl = root / "bin" / "curl.exe"
        installed = False
        try:
            run("msiexec", "/i", str(current), "/qn", "/norestart",
                "ADDLOCAL=Core,PathFeature")
            installed = True
            copied = subprocess.run([manual_root / "bin/kakoi.exe", "upgrade"],
                                    env={**os.environ, "KAKOI_OFFLINE": "1"},
                                    capture_output=True, text=True, timeout=20)
            if copied.returncode == 0 or "manual installation" not in copied.stderr:
                raise AssertionError(f"copied archive matched another MSI registration: {copied!r}")
            run("rustc", str(mock_source), "-o", str(mock_curl))
            binary = root / "bin" / "kakoi.exe"
            env = {**os.environ, "MOCK_TAG": tag, "MOCK_REVISION": revision,
                   "MOCK_RELEASES": str(releases),
                   "LOCALAPPDATA": str(stage / "cache")}
            # Keep the real installation root while using a private cache path.
            cache = Path(env["LOCALAPPDATA"]) / "kakoi"
            cache.mkdir(parents=True)
            command = [str(binary), "upgrade"]
            def upgrade(**extra):
                return subprocess.run(command, cwd=mock_curl.parent,
                                      env={**env, **extra}, capture_output=True,
                                      text=True, timeout=180)
            failed = upgrade(MOCK_TAMPER_MSI="1")
            if failed.returncode == 0 or "checksum mismatch" not in failed.stderr:
                registry_probe = subprocess.run(
                    ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
                     "Get-ItemProperty 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*','HKLM:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*' -ErrorAction SilentlyContinue | Where-Object DisplayName -eq Kakoi | Select-Object DisplayName,DisplayVersion,UninstallString | Format-List"],
                    capture_output=True, text=True, timeout=20)
                raise AssertionError(f"tampered MSI was accepted: {failed!r}; "
                                     f"Apps={apps_registration()!r}; "
                                     f"registry={registry_probe!r}; "
                                     f"manifest_version={json.loads((root / 'manifest.json').read_bytes())['version']!r}")
            if command_output(str(binary), "--version").find(original_version(package).encode()) < 0:
                raise AssertionError("failed upgrade changed the active compiler")
            success = upgrade()
            if success.returncode != 0 or f"Kakoi {tag} installed" not in success.stdout:
                raise AssertionError(f"MSI upgrade failed: {success!r}")
            if json.loads((root / "manifest.json").read_bytes())["version"] != tag[1:]:
                raise AssertionError("MSI upgrade did not activate the newer package")
            selected_bin = str(root / "bin")
            after_path = path_entries(user_path())
            if after_path.count(selected_bin) != 1 or any(x not in after_path for x in before_path):
                raise AssertionError("MSI upgrade changed the selected PATH feature")
        finally:
            mock_curl.unlink(missing_ok=True)
            if installed:
                run("msiexec", "/x", str(newer if (root / "manifest.json").is_file() and
                    json.loads((root / "manifest.json").read_bytes())["version"] == tag[1:]
                    else current), "/qn", "/norestart")
        custom_root = stage / "Unicode 日本語 space" / "Kakoi"
        custom_root.parent.mkdir()
        custom_curl = custom_root / "bin" / "curl.exe"
        custom_installed = False
        try:
            install_at(current, custom_root)
            custom_installed = True
            run("rustc", str(mock_source), "-o", str(custom_curl))
            custom_env = {**env, "LOCALAPPDATA": str(stage / "cache-custom")}
            result = subprocess.run([custom_root / "bin/kakoi.exe", "upgrade"],
                                    cwd=custom_curl.parent, env=custom_env,
                                    capture_output=True, text=True, timeout=180)
            if result.returncode != 0 or f"Kakoi {tag} installed" not in result.stdout:
                raise AssertionError(f"custom-directory MSI upgrade failed: {result!r}")
            if json.loads((custom_root / "manifest.json").read_bytes())["version"] != tag[1:]:
                raise AssertionError("custom-directory MSI upgrade changed the wrong root")
            if (root / "manifest.json").exists():
                raise AssertionError("custom-directory MSI upgrade reinstalled the default root")
        finally:
            custom_curl.unlink(missing_ok=True)
            if custom_installed:
                run("msiexec", "/x", str(newer if (custom_root / "manifest.json").is_file() and
                    json.loads((custom_root / "manifest.json").read_bytes())["version"] == tag[1:]
                    else current), "/qn", "/norestart")
    if path_entries(user_path()) != before_path:
        raise AssertionError("MSI upgrade cleanup changed the user PATH")
    print("Verified managed/default/custom MSI upgrade, checksum failure and PATH retention")


def original_version(package):
    return native_dist.verify(package, windows_msi.TARGET)["version"]


if __name__ == "__main__":
    main()
