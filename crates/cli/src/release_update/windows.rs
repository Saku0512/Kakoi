//! Verify a published x64 MSI before handing the upgrade to Windows Installer.
use super::*;

const TARGET: &str = "x86_64-pc-windows-msvc";
const REPOSITORY: &str = "Saku0512/Kakoi";
const HELPER: &str = include_str!("windows_helper.ps1");

fn managed_root() -> Result<PathBuf, String> {
    let executable = env::current_exe().map_err(|e| e.to_string())?;
    let bin = executable.parent().ok_or(MANUAL)?;
    let root = bin.parent().ok_or(MANUAL)?;
    if executable
        .file_name()
        .is_none_or(|name| name != "kakoi.exe")
        || bin.file_name().is_none_or(|name| name != "bin")
        || root
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
        || !root.join("bin/kakoic.exe").is_file()
    {
        return Err(format!("{MANUAL} (unexpected executable layout)"));
    }
    let data: Value = serde_json::from_slice(
        &fs::read(root.join("manifest.json")).map_err(|_| MANUAL.to_owned())?,
    )
    .map_err(|_| MANUAL.to_owned())?;
    if data["version"] != env!("CARGO_PKG_VERSION")
        || data["target"] != TARGET
        || !data["revision"].as_str().is_some_and(revision)
    {
        return Err(format!("{MANUAL} (package manifest differs)"));
    }
    if !msi_registered(&executable) {
        return Err(format!(
            "{MANUAL} (Windows Installer registration not found)"
        ));
    }
    Ok(root.to_path_buf())
}

fn msi_registered(executable: &Path) -> bool {
    // The component GUID is uuid5(windows_msi.NAMESPACE, "bin/kakoi.exe").
    // A registration for the same version is insufficient: an archive copy
    // can coexist with the MSI, but must not be passed as INSTALLFOLDER.
    const PROBE: &str = r#"
$items = @(Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*','HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -eq 'Kakoi' -and $_.DisplayVersion -eq $env:KAKOI_CURRENT_VERSION -and $_.UninstallString -match 'msiexec' })
if ($items.Count -eq 1) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class KakoiMsiRegistration {
    [DllImport("msi.dll", EntryPoint="MsiGetComponentPathW", CharSet=CharSet.Unicode)]
    public static extern int GetComponentPath(string product, string component, StringBuilder path, ref uint length);
}
'@
    $path = New-Object System.Text.StringBuilder 32768
    $length = [uint32]$path.Capacity
    $state = [KakoiMsiRegistration]::GetComponentPath(
        $items[0].PSChildName, '{F3A3035E-D517-5C01-9A4C-E444C6398F6E}', $path, [ref]$length)
    if ($state -eq 3 -and [string]::Equals(
        [IO.Path]::GetFullPath($path.ToString()),
        [IO.Path]::GetFullPath($env:KAKOI_CURRENT_EXE),
        [StringComparison]::OrdinalIgnoreCase)) { 'managed' }
}
"#;
    let Ok(output) = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", PROBE])
        .env("KAKOI_CURRENT_VERSION", env!("CARGO_PKG_VERSION"))
        .env("KAKOI_CURRENT_EXE", installer_path(executable))
        .stderr(Stdio::null())
        .output()
    else {
        return false;
    };
    output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == "managed"
}

fn download(tag: &str, name: &str, destination: &Path) -> Result<(), String> {
    let url = format!("{RELEASE}/download/{tag}/{name}");
    let status = Command::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--tlsv1.2",
            "--connect-timeout",
            "5",
            "--max-time",
            "120",
            "--max-filesize",
            "104857600",
            "-o",
        ])
        .arg(destination)
        .arg(url)
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("release download unavailable: {e}"))?;
    if !status.success()
        || !destination.is_file()
        || destination.metadata().is_ok_and(|m| m.len() == 0)
    {
        return Err(format!("release download failed: {name}"));
    }
    Ok(())
}

fn read_json(path: &Path) -> Result<Value, String> {
    if path.metadata().map_err(|e| e.to_string())?.len() > 262_144 {
        return Err("release metadata exceeded its size limit".into());
    }
    serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|_| "malformed release metadata".into())
}

fn sha256(path: &Path) -> Result<String, String> {
    let system = env::var_os("SystemRoot").ok_or("Windows system directory unavailable")?;
    let output = Command::new(PathBuf::from(system).join("System32/certutil.exe"))
        .arg("-hashfile")
        .arg(path)
        .arg("SHA256")
        .stderr(Stdio::null())
        .output()
        .map_err(|e| format!("SHA-256 verification unavailable: {e}"))?;
    let digests: Vec<_> = output
        .stdout
        .split(|byte| *byte == b'\n')
        .map(|line| {
            line.iter()
                .copied()
                .filter(|byte| !byte.is_ascii_whitespace())
                .collect::<Vec<_>>()
        })
        .filter(|line| line.len() == 64 && line.iter().all(u8::is_ascii_hexdigit))
        .collect();
    if !output.status.success() || digests.len() != 1 {
        return Err("SHA-256 verification failed".into());
    }
    Ok(String::from_utf8_lossy(&digests[0]).to_ascii_lowercase())
}

fn expected_sum(sums: &str, name: &str) -> Result<String, String> {
    let matches: Vec<_> = sums
        .lines()
        .filter_map(|line| line.split_once("  "))
        .filter(|(_, file)| *file == name)
        .collect();
    if matches.len() != 1
        || matches[0].0.len() != 64
        || !matches[0]
            .0
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err(format!("missing or duplicate release checksum: {name}"));
    }
    Ok(matches[0].0.to_owned())
}

fn verify_index(
    index: &Value,
    release: &StableRelease,
    msi: &str,
    metadata: &str,
    hashes: &[(&str, String)],
) -> Result<(), String> {
    let installer = &index["installers"]["windows_x64"];
    let stem = msi.strip_suffix(".msi").ok_or("invalid MSI name")?;
    if index["schema"] != 2
        || index["tag"] != release.tag
        || index["compiler"] != release.tag.trim_start_matches('v')
        || index["revision"] != release.revision
        || index["repository"] != REPOSITORY
        || index["targets"][TARGET]["archive"] != format!("{stem}.zip")
        || installer["msi"] != msi
        || installer["metadata"] != metadata
        || installer["code_signing"] != "unsigned"
        || hashes
            .iter()
            .any(|(name, hash)| installer["sha256"][name] != *hash)
    {
        return Err("Windows MSI release identity or checksum differs".into());
    }
    Ok(())
}

fn verify_metadata(
    data: &Value,
    index: &Value,
    release: &StableRelease,
    msi: &str,
    hash: &str,
) -> Result<(), String> {
    let stem = msi.strip_suffix(".msi").ok_or("invalid MSI name")?;
    if data["schema"] != 1
        || data["version"] != release.tag.trim_start_matches('v')
        || data["revision"] != release.revision
        || data["target"] != TARGET
        || data["msi"] != msi
        || data["msi_sha256"] != hash
        || data["archive"] != format!("{stem}.zip")
        || data["archive_sha256"] != index["targets"][TARGET]["sha256"][format!("{stem}.zip")]
        || data["sbom"] != index["targets"][TARGET]["sbom"]
        || data["code_signing"] != "unsigned"
    {
        return Err("Windows MSI metadata does not match the release".into());
    }
    Ok(())
}

fn path_feature_enabled() -> bool {
    let Some(system) = env::var_os("SystemRoot") else {
        return false;
    };
    let Ok(output) = Command::new(PathBuf::from(system).join("System32/reg.exe"))
        .args([
            "query",
            r"HKCU\Software\Saku0512\Kakoi",
            "/v",
            "PathFeature",
        ])
        .output()
    else {
        return false;
    };
    output.status.success() && String::from_utf8_lossy(&output.stdout).contains("0x1")
}

fn installer_path(path: &Path) -> PathBuf {
    // `canonicalize` yields a verbatim path on Windows. Windows Installer's
    // command-line package reader rejects that prefix with error 1619.
    let text = path.to_string_lossy();
    if let Some(normal) = text.strip_prefix(r"\\?\") {
        if normal.as_bytes().get(1) == Some(&b':') {
            return PathBuf::from(normal);
        }
        if let Some(server) = normal.strip_prefix(r"UNC\") {
            return PathBuf::from(format!(r"\\{server}"));
        }
    }
    path.to_path_buf()
}

pub(super) fn upgrade() -> Result<u8, String> {
    let root = managed_root()?;
    if env::var_os("KAKOI_OFFLINE").is_some() {
        return Err("offline: an explicit upgrade requires release downloads".into());
    }
    let current =
        version(&format!("v{}", env!("CARGO_PKG_VERSION"))).ok_or("invalid compiler version")?;
    let Some(release) = latest(current, false)? else {
        println!("Kakoi is already current.");
        return Ok(0);
    };
    let stem = format!(
        "kakoi-{}+g{}-{TARGET}",
        release.tag.trim_start_matches('v'),
        &release.revision[..12]
    );
    let msi = format!("{stem}.msi");
    let sidecar = format!("{msi}.sha256");
    let metadata = format!("{msi}.json");
    let temp = super::super::Temp::make(&env::temp_dir()).map_err(|e| e.to_string())?;
    for name in ["candidate.json", "SHA256SUMS", &msi, &sidecar, &metadata] {
        download(&release.tag, name, &temp.0.join(name))?;
    }
    let sums = fs::read_to_string(temp.0.join("SHA256SUMS")).map_err(|e| e.to_string())?;
    if sums.len() > 1_048_576 {
        return Err("release checksums exceeded the size limit".into());
    }
    let mut hashes = Vec::new();
    for name in ["candidate.json", &msi, &sidecar, &metadata] {
        let digest = sha256(&temp.0.join(name))?;
        if digest != expected_sum(&sums, name)? {
            return Err(format!("release checksum mismatch: {name}"));
        }
        hashes.push((name, digest));
    }
    let index = read_json(&temp.0.join("candidate.json"))?;
    verify_index(&index, &release, &msi, &metadata, &hashes[1..])?;
    let msi_hash = &hashes[1].1;
    let sidecar_text = fs::read_to_string(temp.0.join(&sidecar)).map_err(|e| e.to_string())?;
    if sidecar_text != format!("{msi_hash}  {msi}\n")
        && sidecar_text != format!("{msi_hash}  {msi}\r\n")
    {
        return Err("Windows MSI checksum sidecar differs".into());
    }
    verify_metadata(
        &read_json(&temp.0.join(&metadata))?,
        &index,
        &release,
        &msi,
        msi_hash,
    )?;
    let script = temp.0.join("upgrade.ps1");
    fs::write(&script, HELPER).map_err(|e| e.to_string())?;
    let system = env::var_os("SystemRoot").ok_or("Windows system directory unavailable")?;
    let mut command =
        Command::new(PathBuf::from(system).join("System32/WindowsPowerShell/v1.0/powershell.exe"));
    command
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(installer_path(&script))
        .env("KAKOI_UPGRADE_PARENT_PID", std::process::id().to_string())
        .env("KAKOI_UPGRADE_TEMP", installer_path(&temp.0))
        .env("KAKOI_UPGRADE_MSI", installer_path(&temp.0.join(&msi)))
        .env("KAKOI_UPGRADE_ROOT", installer_path(&root))
        .env("KAKOI_UPGRADE_TAG", &release.tag)
        .env(
            "KAKOI_UPGRADE_FEATURE",
            if path_feature_enabled() {
                "Core,PathFeature"
            } else {
                "Core"
            },
        )
        .env(
            "KAKOI_UPGRADE_INTERACTIVE",
            if env::var_os("CI").is_some() {
                "0"
            } else {
                "1"
            },
        )
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    command
        .spawn()
        .map_err(|e| format!("Windows Installer helper unavailable: {e}"))?;
    println!(
        "Verified Kakoi {} MSI; Windows Installer will start after this command exits.",
        release.tag
    );
    let _ = std::io::stdout().flush();
    std::mem::forget(temp); // the helper removes its private files after installation
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_wrong_windows_release_identity() {
        let release = StableRelease {
            tag: "v0.4.1".into(),
            version: (0, 4, 1),
            revision: "a".repeat(40),
        };
        let msi = format!("kakoi-0.4.1+g{}-{TARGET}.msi", "a".repeat(12));
        let meta = format!("{msi}.json");
        let hashes = [
            (msi.as_str(), "b".repeat(64)),
            (meta.as_str(), "c".repeat(64)),
        ];
        let index = serde_json::json!({"schema":2,"tag":"v0.4.1","compiler":"0.4.1",
            "revision":release.revision,"repository":REPOSITORY,
            "targets":{TARGET:{"archive":msi.replace(".msi", ".zip"),
                "sbom":"fixture.sbom.spdx.json",
                "sha256":{msi.replace(".msi", ".zip"):"e".repeat(64)}}},
            "installers":{"windows_x64":{"msi":msi,"metadata":meta,
                "code_signing":"unsigned","sha256":{msi.clone():"b".repeat(64),
                                                      meta.clone():"c".repeat(64)}}}});
        assert!(verify_index(&index, &release, &msi, &meta, &hashes).is_ok());
        let mut wrong = index.clone();
        wrong["revision"] = serde_json::json!("d".repeat(40));
        assert!(verify_index(&wrong, &release, &msi, &meta, &hashes).is_err());
        let metadata = serde_json::json!({"schema":1,"version":"0.4.1",
            "target":TARGET,"revision":release.revision,"msi":msi,
            "msi_sha256":"b".repeat(64),"archive":msi.replace(".msi", ".zip"),
            "archive_sha256":"e".repeat(64),"sbom":"fixture.sbom.spdx.json",
            "code_signing":"unsigned"});
        assert!(verify_metadata(&metadata, &index, &release, &msi, &"b".repeat(64)).is_ok());
        let mut wrong = metadata.clone();
        wrong["archive_sha256"] = serde_json::json!("f".repeat(64));
        assert!(verify_metadata(&wrong, &index, &release, &msi, &"b".repeat(64)).is_err());
        assert_eq!(
            installer_path(Path::new(r"\\?\C:\Users\A\package.msi")),
            PathBuf::from(r"C:\Users\A\package.msi")
        );
    }
}
