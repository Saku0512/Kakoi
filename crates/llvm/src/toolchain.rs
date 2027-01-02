//! Both emission and doctor go through the same component lookups. Keep
//! lookup lazy so a KIR dump never needs a host compiler or LLVM.
use super::{Emit, LLVM, Optimization, Target, artifact, emit_for_run, run, target::Format};
use std::{
    env,
    ffi::OsStr,
    fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::Command,
};

fn runnable(path: &Path) -> bool {
    path.metadata().is_ok_and(|m| {
        if !m.is_file() {
            return false;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            m.permissions().mode() & 0o111 != 0
        }
        #[cfg(windows)]
        {
            path.extension()
                .and_then(OsStr::to_str)
                .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "exe" | "cmd" | "bat"))
        }
        #[cfg(not(any(unix, windows)))]
        {
            false
        }
    })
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
    let search = env::var_os("PATH").unwrap_or_default();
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
    let override_dir = env::var_os("KAKOI_LLVM_BIN");
    if override_dir.as_ref().is_some_and(|d| d.is_empty()) {
        return Err("empty KAKOI_LLVM_BIN".into());
    }
    let names = if override_dir.is_some() || cfg!(target_os = "macos") || cfg!(windows) {
        [name.to_owned(), format!("{name}-19"), format!("{name}19")]
    } else {
        [format!("{name}-19"), format!("{name}19"), name.to_owned()]
    };
    let mut version_error = None;
    for name in names {
        let filename = if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name
        };
        let candidate = match &override_dir {
            Some(dir) => executable(&Path::new(dir).join(filename)),
            None => resolve(OsStr::new(&filename)),
        };
        let Ok(path) = candidate else {
            continue;
        };
        let banner = run(Command::new(&path).arg("--version")).map_err(|error| {
            format!("{error}; verify the LLVM tool executable matches the host OS and architecture")
        })?;
        let version = banner.lines().find_map(|line| {
            let mut words = line.split_whitespace();
            words.find(|&word| word == "LLVM")?;
            (words.next()? == "version").then(|| words.next()).flatten()
        });
        if version == Some(LLVM) {
            return Ok(path);
        }
        version_error = Some(format!(
            "{} expected LLVM {LLVM}, found {}",
            path.display(),
            version.unwrap_or("unknown version")
        ));
    }
    Err(version_error.unwrap_or_else(|| match override_dir {
        Some(dir) => format!(
            "cannot find LLVM {LLVM} {name} in KAKOI_LLVM_BIN={}",
            Path::new(&dir).display()
        ),
        None => {
            format!("cannot find LLVM {LLVM} {name} on PATH (tried {name}-19, {name}19 and {name})")
        }
    }))
}

pub(super) fn linker() -> Result<PathBuf, String> {
    let target = Target::host()?;
    let name = env::var_os("CC").unwrap_or_else(|| target.linker.into());
    if cfg!(windows) && Path::new(&name).extension().is_none() {
        resolve(OsStr::new(&format!("{}.exe", name.to_string_lossy())))
    } else {
        resolve(&name)
    }
}

pub(super) fn runtime() -> Result<PathBuf, String> {
    let archive = Target::host()?.runtime_archive;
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

// Exercise scalar symbols, draws, block transfers and function frames in the
// same link. An archive missing any of them must fail the installation check.
fn link_probe() -> Result<kakoi_core::ir::Program, String> {
    let source = br#"type N is int[0..2]=>wrap;
        type C is int[0..2]=>clamp;
        type B is int[0..2]=>bounce;
        type E is enum{A,B};
        type R is struct{x:int;flag:bool;};
        fn probe(b:bool)->int { if(b){return 1;} if(!b){return 2;} }
        fn native_float(x:float)->float {return x+1.0;}
        fn native_char(x:char)->bool {return x<'z';}
        fn main(){
            let mut x:int=0;
            let chars:array<char>=['a'];
            let floats:array<float>=[1.0];
            let mut ints:array<int>=[1,2];
            ints[0]=3;
            let mut record:R={x:1,flag:true};
            record.x=2;
            if (1 in int[0|2]) { x=1; }
            print(N(18446744073709551616),C(18446744073709551616),B(18446744073709551616),-1,!true,1+2,1-2,1*2,1/2,1%2,
                  1==2,1!=2,1<2,1<=2,1>2,1>=2,"ok" in string[len:2,bytes:2,prefix:"o",suffix:"k",chars:char['a'..'z'],pattern:/o./],
                  'a' in char['a'..'z'],x,?int[1..6],?bool,probe(true),rational(1),1.0,
                  native_float(1.0),native_char('a'),chars[0]<'z',floats[0]+1.0,
                  ?int[18446744073709551615],18446744073709551615,E.A,
                  ints[0],record.x);
        }"#;
    kakoi_core::check(source).map_err(|d| d.message)
}

/// Probe all components independently and then exercise the actual link
/// path. The caller owns a private temporary directory and removes it.
/// Keep component rows separate so the CLI can escape each row, including
/// embedded line breaks in file names and tool diagnostics.
pub fn doctor(dir: Result<&Path, &std::io::Error>) -> Result<Vec<String>, Vec<String>> {
    let mut report = Vec::new();
    let target = match Target::host() {
        Ok(target) => target,
        Err(e) => return Err(vec![format!("target: {e}")]),
    };
    let mut ok = true;
    let linker_help = match target.format {
        Format::Elf => {
            "install gcc and libc development headers or set CC to the C compiler driver"
        }
        Format::MachO => "install Xcode Command Line Tools or set CC to clang",
        Format::Pe => "install LLVM 19 clang and the MSVC toolchain or set CC to clang.exe",
    };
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
        ("linker", linker(), linker_help),
        (
            "runtime",
            runtime(),
            "install the matching runtime archive or set KAKOI_RUNTIME to its path",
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
    let dir = match dir {
        Ok(path) => path,
        Err(e) => {
            report.push(format!(
                "Cannot create a temporary directory: {e}. Set TMPDIR to a writable directory."
            ));
            return Err(report);
        }
    };
    if ok {
        let link = link_probe().and_then(|ir| emit_for_run(&ir, dir, Optimization::O0, Some(0)));
        match link {
            Ok(_) => report.push("Native link check passed".into()),
            Err(e) => {
                ok = false;
                report.push(format!("Native link check failed: {e}. Check LLVM, CC and the native linker/runtime, then rebuild the matching runtime archive."));
            }
        }
    }
    if ok { Ok(report) } else { Err(report) }
}

/// A successful command can still be a no-op wrapper or a cross compiler.
/// Check the target and file kind before publishing or executing its output.
pub(super) fn check_output(path: &Path, kind: Emit) -> Result<(), String> {
    let target = Target::host()?;
    let metadata = path
        .symlink_metadata()
        .map_err(|e| format!("missing output {}: {e}", path.display()))?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(format!("missing or empty output {}", path.display()));
    }
    if matches!(kind, Emit::Obj | Emit::Exe) {
        let mut file =
            fs::File::open(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let format = match target.format {
            Format::Elf => "ELF",
            Format::MachO => "Mach-O",
            Format::Pe => "PE/COFF",
        };
        if !artifact::valid(&mut file, metadata.len(), kind, target)
            .map_err(|e| format!("cannot read {format} records for {}: {e}", path.display()))?
        {
            return Err(format!(
                "invalid {format} target, layout or entry point in {}",
                path.display()
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // A newly linked artifact must be executable by its owner.
            // Group/other execute bits cannot substitute for the owner's bit.
            if kind == Emit::Exe && metadata.permissions().mode() & 0o100 == 0 {
                return Err(format!("{} is not executable by its owner", path.display()));
            }
        }
    }
    Ok(())
}

/// LLVM accepts empty modules and declarations without definitions. Check
/// the pinned tools' canonical text for the expected target and entry point
/// in addition to LLVM's own verifier.
pub(super) fn check_text(path: &Path, kind: Emit) -> Result<(), String> {
    let target = Target::host()?;
    let reader = BufReader::new(fs::File::open(path).map_err(|e| e.to_string())?);
    let triple = format!("target triple = \"{}\"", target.triple);
    let layout = format!("target datalayout = \"{}\"", target.layout);
    let mut target_triple = false;
    let mut data_layout = false;
    for line in reader.lines() {
        let line = line.map_err(|e| e.to_string())?;
        if kind == Emit::Asm {
            if line.starts_with(target.assembly_entry) {
                return Ok(());
            }
        } else if line == triple {
            target_triple = true;
        } else if line == layout {
            data_layout = true;
        } else if target_triple
            && data_layout
            && line.starts_with("define ")
            && line.contains(" i32 @main()")
        {
            return Ok(());
        }
    }
    Err(format!(
        "expected {} main definition in {}",
        target.triple,
        path.display()
    ))
}

#[cfg(test)]
mod tests {
    #[test]
    fn link_probe_includes_character_domain_runtime() {
        let program = super::link_probe().unwrap();
        let llvm = crate::lower(&program).unwrap();
        for symbol in [
            "@koi_v1_chars_in",
            "@koi_v1_pattern_matches",
            "@koi_v1_char_scalar",
            "@koi_v1_float_bits",
            "@koi_v1_int_i64",
            "@koi_v1_int_u64",
            "@koi_v1_zero_divisor",
            "@koi_v1_depth_enter",
            "@koi_v1_depth_leave",
            "@koi_v1_array_set_take",
            "@koi_v1_record_update_take",
        ] {
            assert!(llvm.contains(symbol), "missing {symbol}");
        }
    }
}
