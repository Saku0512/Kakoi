//! Stable compiler release discovery, managed upgrades, and interactive notices.
use serde_json::Value;
use std::{
    env, fs,
    io::{IsTerminal, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const API: &str = "https://api.github.com/repos/Saku0512/Kakoi";
const RELEASE: &str = "https://github.com/Saku0512/Kakoi/releases";
const CACHE_AGE: u64 = 6 * 60 * 60;
#[cfg(unix)]
const INSTALLER: &str = include_str!("../../../site/install.sh");
const MANUAL: &str =
    "manual installation: use the public installer or your package manager to upgrade";

#[derive(Clone, Debug, PartialEq, Eq)]
struct StableRelease {
    tag: String,
    version: (u64, u64, u64),
    revision: String,
}

fn version(text: &str) -> Option<(u64, u64, u64)> {
    let mut parts = text.strip_prefix('v')?.split('.');
    let mut number = || {
        let part = parts.next()?;
        if part.is_empty()
            || (part.len() > 1 && part.starts_with('0'))
            || !part.bytes().all(|byte| byte.is_ascii_digit())
        {
            return None;
        }
        part.parse().ok()
    };
    let result = (number()?, number()?, number()?);
    parts.next().is_none().then_some(result)
}

fn revision(text: &str) -> bool {
    text.len() == 40
        && text
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn release_tag(data: &Value) -> Result<(String, (u64, u64, u64)), String> {
    let tag = data["tag_name"].as_str().ok_or("missing release tag")?;
    let parsed = version(tag).ok_or("not a stable compiler release tag")?;
    if data["draft"] != false
        || data["prerelease"] != false
        || data["html_url"].as_str() != Some(&format!("{RELEASE}/tag/{tag}"))
    {
        return Err("release is unpublished, prerelease or points to another tag".into());
    }
    let assets = data["assets"].as_array().ok_or("missing release assets")?;
    for name in ["candidate.json", "SHA256SUMS"] {
        let expected = format!("{RELEASE}/download/{tag}/{name}");
        if assets
            .iter()
            .filter(|asset| {
                asset["name"] == name
                    && asset["browser_download_url"].as_str() == Some(expected.as_str())
            })
            .count()
            != 1
            || assets.iter().filter(|asset| asset["name"] == name).count() != 1
        {
            return Err(format!(
                "release asset {name} points to another tag or is missing"
            ));
        }
    }
    Ok((tag.to_owned(), parsed))
}

fn tag_revision(tag: &str, reference: &Value, annotated: Option<&Value>) -> Result<String, String> {
    if reference["ref"].as_str() != Some(&format!("refs/tags/{tag}")) {
        return Err("repository tag reference differs from release".into());
    }
    let object = &reference["object"];
    let commit = match object["type"].as_str() {
        Some("commit") => object["sha"].as_str(),
        Some("tag") => {
            let tag_object = annotated.ok_or("annotated tag was not resolved")?;
            if tag_object["tag"].as_str() != Some(tag) || tag_object["object"]["type"] != "commit" {
                return Err("annotated tag points to another release".into());
            }
            tag_object["object"]["sha"].as_str()
        }
        _ => return Err("release tag is not a commit".into()),
    }
    .ok_or("release tag has no commit")?;
    if !revision(commit) {
        return Err("release tag has an invalid revision".into());
    }
    Ok(commit.to_owned())
}

fn curl_json(url: &str) -> Result<Value, String> {
    let output = Command::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--tlsv1.2",
            "--connect-timeout",
            "2",
            "--max-time",
            "5",
            "--max-filesize",
            "262144",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: kakoi-upgrade",
            url,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| format!("release request unavailable: {e}"))?;
    if !output.status.success() || output.stdout.len() > 262_144 {
        return Err("release request failed or exceeded its size limit".into());
    }
    serde_json::from_slice(&output.stdout).map_err(|_| "malformed release metadata".into())
}

fn cache_path() -> Option<PathBuf> {
    #[cfg(unix)]
    let base = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))?;
    #[cfg(windows)]
    let base = env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    base.is_absolute()
        .then(|| base.join("kakoi/stable-release.json"))
}

fn read_cache(path: &Path, now: u64) -> Option<StableRelease> {
    if path.symlink_metadata().ok()?.file_type().is_symlink() {
        return None;
    }
    let data: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    let checked = data["checked_at"].as_u64()?;
    if data["schema"] != 1 || checked > now || now - checked >= CACHE_AGE {
        return None;
    }
    let tag = data["tag"].as_str()?;
    let commit = data["revision"].as_str()?;
    Some(StableRelease {
        tag: tag.into(),
        version: version(tag)?,
        revision: revision(commit).then(|| commit.to_owned())?,
    })
}

fn write_cache(path: &Path, release: &StableRelease, now: u64) {
    let Some(parent) = path.parent() else {
        return;
    };
    if fs::create_dir_all(parent).is_err()
        || parent
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
    {
        return;
    }
    let temporary = parent.join(format!(".stable-release-{}", std::process::id()));
    let data = serde_json::json!({"schema":1,"checked_at":now,"tag":release.tag,
                                  "revision":release.revision});
    if let Ok(mut file) = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
    {
        if file.write_all(data.to_string().as_bytes()).is_ok() && file.sync_all().is_ok() {
            let _ = fs::rename(&temporary, path);
        }
    }
    let _ = fs::remove_file(temporary);
}

fn latest(current: (u64, u64, u64), use_cache: bool) -> Result<Option<StableRelease>, String> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let path = cache_path();
    if use_cache {
        if let Some(cached) = path.as_deref().and_then(|p| read_cache(p, now)) {
            return Ok((cached.version > current).then_some(cached));
        }
    }
    if env::var_os("KAKOI_OFFLINE").is_some() {
        return Err("offline: no fresh stable release cache".into());
    }
    let data = curl_json(&format!("{API}/releases/latest"))?;
    let (tag, version) = release_tag(&data)?;
    let reference = curl_json(&format!("{API}/git/ref/tags/{tag}"))?;
    let annotated = if reference["object"]["type"] == "tag" {
        let sha = reference["object"]["sha"]
            .as_str()
            .ok_or("missing annotated tag SHA")?;
        if !revision(sha) {
            return Err("invalid annotated tag SHA".into());
        }
        Some(curl_json(&format!("{API}/git/tags/{sha}"))?)
    } else {
        None
    };
    let release = StableRelease {
        tag: tag.clone(),
        version,
        revision: tag_revision(&tag, &reference, annotated.as_ref())?,
    };
    if let Some(path) = path.as_deref() {
        write_cache(path, &release, now);
    }
    Ok((release.version > current).then_some(release))
}

// A marker is claimed before writing to stderr or starting a background check.
// Failed requests are also throttled, so a disconnected terminal never makes
// another request for each compilation.
fn claim_marker(path: &Path, now: u64) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    if fs::create_dir_all(parent).is_err()
        || parent
            .symlink_metadata()
            .is_ok_and(|metadata| metadata.file_type().is_symlink())
    {
        return false;
    }
    // Serialize the check and replacement across compiler processes. A
    // create_new marker alone is insufficient when the previous one expires.
    let Ok(lock) = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))
    else {
        return false;
    };
    if fs2::FileExt::try_lock_exclusive(&lock).is_err() {
        return false;
    }
    if fs::read_to_string(path)
        .ok()
        .and_then(|text| text.parse::<u64>().ok())
        .is_some_and(|then| then <= now && now - then < CACHE_AGE)
    {
        return false;
    }
    // Never follow an existing path when writing a marker.
    let _ = fs::remove_file(path);
    let Ok(mut file) = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    else {
        return false;
    };
    file.write_all(now.to_string().as_bytes()).is_ok()
}

pub(crate) fn refresh_cache() {
    if env::var_os("KAKOI_OFFLINE").is_some() {
        return;
    }
    if let Some(current) = version(&format!("v{}", env!("CARGO_PKG_VERSION"))) {
        let _ = latest(current, true);
    }
}

pub(crate) fn notice() {
    if env::var_os("CI").is_some()
        || env::var_os("KAKOI_OFFLINE").is_some()
        || env::var_os("KAKOI_NO_UPDATE_NOTIFIER").is_some()
        || !std::io::stdout().is_terminal()
        || !std::io::stderr().is_terminal()
    {
        return;
    }
    let Some(path) = cache_path() else { return };
    let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        return;
    };
    let now = now.as_secs();
    let Some(current) = version(&format!("v{}", env!("CARGO_PKG_VERSION"))) else {
        return;
    };
    if let Some(release) = read_cache(&path, now) {
        if release.version > current && claim_marker(&path.with_file_name("notice-at"), now) {
            eprintln!(
                "New Kakoi compiler {} available (current v{}). Run `kakoi upgrade`.",
                release.tag,
                env!("CARGO_PKG_VERSION")
            );
        }
        return;
    }
    if !claim_marker(&path.with_file_name("refresh-at"), now) {
        return;
    }
    let Ok(executable) = env::current_exe() else {
        return;
    };
    let mut command = Command::new(executable);
    command
        .arg("--refresh-release-cache")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let _ = command.spawn();
}

#[cfg(unix)]
fn managed_prefix() -> Result<PathBuf, String> {
    let executable = env::current_exe().map_err(|e| e.to_string())?;
    let package = executable.parent().and_then(Path::parent).ok_or(MANUAL)?;
    let versions = package.parent().ok_or(MANUAL)?;
    let root = versions.parent().ok_or(MANUAL)?;
    let opt = root.parent().ok_or(MANUAL)?;
    let prefix = opt.parent().ok_or(MANUAL)?;
    let expected = format!("kakoi-{}+g", env!("CARGO_PKG_VERSION"));
    let name = package
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let target = kakoi_llvm::Target::host().map_err(|e| e.to_string())?;
    let suffix = format!("-{}", target.triple);
    let valid_revision = name
        .strip_prefix(&expected)
        .and_then(|tail| tail.strip_suffix(&suffix))
        .is_some_and(|tail| {
            tail.len() == 12
                && tail
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        });
    let valid = executable.file_name().is_some_and(|name| name == "kakoi")
        && versions.file_name().is_some_and(|name| name == "versions")
        && root.file_name().is_some_and(|name| name == "kakoi")
        && opt.file_name().is_some_and(|name| name == "opt")
        && valid_revision
        && fs::read_to_string(root.join("current")).is_ok_and(|active| active.trim_end() == name)
        && prefix.join("bin/kakoi").is_file();
    if !valid {
        return Err(MANUAL.into());
    }
    Ok(prefix.to_path_buf())
}

#[cfg(unix)]
pub(crate) fn upgrade() -> Result<u8, String> {
    let prefix = managed_prefix()?;
    if env::var_os("KAKOI_OFFLINE").is_some() {
        return Err("offline: an explicit upgrade requires release downloads".into());
    }
    let current =
        version(&format!("v{}", env!("CARGO_PKG_VERSION"))).ok_or("invalid compiler version")?;
    let Some(release) = latest(current, false)? else {
        println!("Kakoi is already current.");
        return Ok(0);
    };
    let temp = super::Temp::make(&env::temp_dir()).map_err(|e| e.to_string())?;
    let script = temp.0.join("install.sh");
    fs::write(&script, INSTALLER).map_err(|e| e.to_string())?;
    let status = Command::new("sh")
        .arg(&script)
        .arg("install")
        .arg(&release.tag)
        .env("KAKOI_INSTALL_PREFIX", prefix)
        .env("KAKOI_EXPECT_REVISION", &release.revision)
        .env("KAKOI_REQUIRE_DOCTOR", "1")
        .status()
        .map_err(|e| e.to_string())?;
    Ok(status.code().unwrap_or(5).try_into().unwrap_or(5))
}

#[cfg(windows)]
pub(crate) fn upgrade() -> Result<u8, String> {
    windows::upgrade()
}

#[cfg(windows)]
mod windows;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_versions_and_repository_identity() {
        assert_eq!(version("v0.4.10"), Some((0, 4, 10)));
        assert!(version("v0.4.10") > version("v0.4.9"));
        assert!(version("v0.5.0") > version("v0.4.99"));
        for bad in [
            "v01.2.3",
            "v1.2.3-rc.1",
            "spec-v1.2.3",
            "v1.2",
            "v1.2.3.4",
            "v1.x.3",
        ] {
            assert_eq!(version(bad), None);
        }
        let assets = ["candidate.json", "SHA256SUMS"].map(|name|
            serde_json::json!({"name":name,"browser_download_url":format!("{RELEASE}/download/v0.4.1/{name}")}));
        let data = serde_json::json!({"tag_name":"v0.4.1","draft":false,"prerelease":false,
            "html_url":format!("{RELEASE}/tag/v0.4.1"),"assets":assets});
        assert_eq!(release_tag(&data).unwrap().1, (0, 4, 1));
        for changed in [
            serde_json::json!({"tag_name":"v0.4.1","draft":true,"prerelease":false,
                             "html_url":format!("{RELEASE}/tag/v0.4.1"),"assets":assets}),
            serde_json::json!({"tag_name":"v0.4.1","draft":false,"prerelease":false,
                             "html_url":format!("{RELEASE}/tag/v0.4.2"),"assets":assets}),
            serde_json::json!({"tag_name":"v0.4.1","draft":false,"prerelease":true,
                             "html_url":format!("{RELEASE}/tag/v0.4.1"),"assets":assets}),
            serde_json::json!({"tag_name":"spec-v0.4.1","draft":false,"prerelease":false,
                             "html_url":format!("{RELEASE}/tag/spec-v0.4.1"),"assets":assets}),
        ] {
            assert!(release_tag(&changed).is_err());
        }
        let reference = serde_json::json!({"ref":"refs/tags/v0.4.1",
                                           "object":{"type":"commit","sha":"a".repeat(40)}});
        assert_eq!(
            tag_revision("v0.4.1", &reference, None).unwrap(),
            "a".repeat(40)
        );
        assert!(tag_revision("v0.4.2", &reference, None).is_err());
        assert!(
            tag_revision(
                "v0.4.1",
                &serde_json::json!({"ref":"refs/tags/v0.4.1",
            "object":{"type":"commit","sha":"wrong"}}),
                None
            )
            .is_err()
        );
    }
    #[test]
    fn cache_expiry_and_offline_data() {
        let path = env::temp_dir().join(format!("kakoi-update-test-{}", std::process::id()));
        let release = StableRelease {
            tag: "v0.4.1".into(),
            version: (0, 4, 1),
            revision: "a".repeat(40),
        };
        write_cache(&path, &release, 1000);
        assert_eq!(read_cache(&path, 1000 + CACHE_AGE - 1), Some(release));
        assert_eq!(read_cache(&path, 1000 + CACHE_AGE), None);
        assert_eq!(read_cache(&path, 999), None);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn concurrent_expired_marker_has_one_claimant() {
        use std::sync::{Arc, Barrier};
        let root = env::temp_dir().join(format!("kakoi-marker-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let marker = root.join("notice-at");
        fs::write(&marker, "1").unwrap();
        let barrier = Arc::new(Barrier::new(16));
        let threads: Vec<_> = (0..16)
            .map(|_| {
                let barrier = Arc::clone(&barrier);
                let marker = marker.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    usize::from(claim_marker(&marker, CACHE_AGE + 2))
                })
            })
            .collect();
        let claims: usize = threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .sum();
        assert_eq!(claims, 1);
        fs::remove_dir_all(root).unwrap();
    }
}
