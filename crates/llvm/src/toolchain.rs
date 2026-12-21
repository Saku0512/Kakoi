//! Both emission and doctor go through the same component lookups. Keep
//! lookup lazy so a KIR dump never needs a host compiler or LLVM.
use super::{Emit, LLVM, emit, run};
use std::{
    env,
    ffi::OsStr,
    fs,
    io::Read,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

fn runnable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

fn executable(path: &Path) -> Result<PathBuf, String> {
    if runnable(path) {
        std::path::absolute(path).map_err(|e| e.to_string())
    } else {
        Err(format!("{} is missing or not executable", path.display()))
    }
}

fn resolve(name: &OsStr) -> Result<PathBuf, String> {
    let path = Path::new(name);
    if path.components().count() > 1 || path.is_absolute() {
        return executable(path);
    }
    let search = env::var_os("PATH").unwrap_or_else(|| "/bin:/usr/bin".into());
    for dir in env::split_paths(&search) {
        let candidate = dir.join(path);
        if runnable(&candidate) {
            return executable(&candidate);
        }
    }
    Err(format!(
        "cannot find executable '{}' on PATH",
        path.display()
    ))
}

pub(super) fn llvm(name: &str) -> Result<PathBuf, String> {
    let path = match env::var_os("KAKOI_LLVM_BIN") {
        Some(dir) if dir.is_empty() => return Err("empty KAKOI_LLVM_BIN".into()),
        Some(dir) => executable(&Path::new(&dir).join(name))?,
        None => resolve(OsStr::new(&format!("{name}-19")))?,
    };
    let banner = run(Command::new(&path).arg("--version"))?;
    let version = banner.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        words.find(|&word| word == "LLVM")?;
        (words.next()? == "version").then(|| words.next()).flatten()
    });
    if version != Some(LLVM) {
        return Err(format!(
            "{} expected LLVM {LLVM}, found {}",
            path.display(),
            version.unwrap_or("unknown version")
        ));
    }
    Ok(path)
}

pub(super) fn linker() -> Result<PathBuf, String> {
    resolve(&env::var_os("CC").unwrap_or_else(|| "cc".into()))
}

pub(super) fn runtime() -> Result<PathBuf, String> {
    let archive = "libkakoi_runtime.a";
    let paths = if let Some(path) = env::var_os("KAKOI_RUNTIME") {
        vec![PathBuf::from(path)]
    } else {
        let exe = env::current_exe().map_err(|e| e.to_string())?;
        let bin = exe.parent().ok_or("cannot locate compiler directory")?;
        vec![bin.join(archive), bin.join("../lib/kakoi").join(archive)]
    };
    let path = paths.iter().find(|p| p.is_file()).ok_or_else(|| {
        format!(
            "missing Kakoi runtime archive at {}",
            paths
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(" or ")
        )
    })?;
    let mut magic = [0; 8];
    fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut magic))
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if &magic != b"!<arch>\n" {
        return Err(format!("{} is not a static archive", path.display()));
    }
    path.canonicalize().map_err(|e| e.to_string())
}

/// Probe all components independently and then exercise the actual link
/// path. The caller owns a private temporary directory and removes it.
pub fn doctor(dir: &Path) -> Result<String, String> {
    let mut report = Vec::new();
    let mut ok = true;
    for (label, probe, help) in [
        (
            "opt",
            llvm("opt"),
            "install LLVM 19.1.7 or set KAKOI_LLVM_BIN to its bin directory",
        ),
        (
            "llc",
            llvm("llc"),
            "install LLVM 19.1.7 or set KAKOI_LLVM_BIN to its bin directory",
        ),
        (
            "linker",
            linker(),
            "install gcc and libc6-dev or set CC to the C compiler driver",
        ),
        (
            "runtime",
            runtime(),
            "reinstall with scripts/install.sh or set KAKOI_RUNTIME to the matching libkakoi_runtime.a",
        ),
    ] {
        match probe {
            Ok(path) => {
                let version = if matches!(label, "opt" | "llc") {
                    format!(" (LLVM {LLVM})")
                } else {
                    String::new()
                };
                report.push(format!("{label}: {}{version}", path.display()));
            }
            Err(e) => {
                ok = false;
                report.push(format!("{label}: {e}. To fix, {help}."));
            }
        }
    }
    if ok {
        // Reference every scalar operation and the output ABI so an empty
        // archive or a driver which cannot link fails the compatibility check.
        let source = br#"type N=int[0..2]=>wrap; fn main(){
            print(N(3),-1,!true,1+2,1-2,1*2,1/2,1%2,
                  1==2,1!=2,1<2,1<=2,1>2,1>=2,"ok");
        }"#;
        let link = kakoi_core::check(source)
            .map_err(|d| d.message)
            .and_then(|ir| emit(&ir, Emit::Exe, dir));
        match link {
            Ok(_) => report.push("Native link check passed".into()),
            Err(e) => {
                ok = false;
                report.push(format!("Native link check failed: {e}. Check LLVM, CC and libc6-dev, then rebuild the runtime with scripts/install.sh."));
            }
        }
    }
    let message = report.join("\n");
    if ok { Ok(message) } else { Err(message) }
}

/// A successful command can still be a no-op wrapper or a cross compiler.
/// Check the target and file kind before publishing or executing its output.
pub(super) fn check_output(path: &Path, kind: Emit) -> Result<(), String> {
    if !path.metadata().is_ok_and(|m| m.is_file() && m.len() > 0) {
        return Err(format!("missing or empty output {}", path.display()));
    }
    if matches!(kind, Emit::Obj | Emit::Exe) {
        let mut header = [0; 64];
        fs::File::open(path)
            .and_then(|mut f| f.read_exact(&mut header))
            .map_err(|e| format!("cannot read ELF header for {}: {e}", path.display()))?;
        let file_type = u16::from_le_bytes([header[16], header[17]]);
        let machine = u16::from_le_bytes([header[18], header[19]]);
        // ELF64, little-endian, EM_X86_64. Allow PIE and non-PIE links.
        if !header.starts_with(b"\x7fELF\x02\x01\x01")
            || machine != 62
            || !matches!((kind, file_type), (Emit::Obj, 1) | (Emit::Exe, 2 | 3))
        {
            return Err(format!(
                "unexpected ELF target or file type in {}",
                path.display()
            ));
        }
        if kind == Emit::Exe {
            executable(path)?;
        }
    }
    Ok(())
}
