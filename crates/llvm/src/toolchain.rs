//! Both emission and doctor go through the same component lookups. Keep
//! lookup lazy so a KIR dump never needs a host compiler or LLVM.
use super::{Emit, LLVM, emit, run};
use std::{
    env,
    ffi::OsStr,
    fs,
    io::{BufRead, BufReader, Read},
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

// Keep a single link check for the complete runtime ABI. The scalar
// frontend does not yet generate edges, so wrap its output in a branch
// with a payload. A scalar-only archive must fail here too.
fn link_probe() -> Result<kakoi_core::ir::Program, String> {
    use kakoi_core::{
        Span,
        ir::{Edge, Inst, Step, Type},
    };
    let source = br#"type N=int[0..2]=>wrap; fn main(){
            print(N(3),-1,!true,1+2,1-2,1*2,1/2,1%2,
                  1==2,1!=2,1<2,1<=2,1>2,1>=2,"ok");
        }"#;
    let mut ir = kakoi_core::check(source).map_err(|d| d.message)?;
    let step = |inst, ty| Step {
        inst,
        ty,
        span: Span(0, 1),
    };
    // Inserting the entry marker shifts every scalar register by one.
    for instruction in &mut ir.0 {
        match &mut instruction.inst {
            Inst::Const(_) => {}
            Inst::Apply(_, args) | Inst::Print(args) => {
                for reg in args {
                    *reg += 1;
                }
            }
            _ => return Err("expected scalar link probe".into()),
        }
    }
    ir.0.insert(0, step(Inst::Block, None));
    let flag =
        ir.0.iter()
            .position(|s| s.ty == Some(Type::Bool))
            .ok_or("missing link probe condition")?;
    let target = ir.0.len() + 1;
    let edge = || Edge {
        target,
        args: vec![flag],
    };
    ir.0.extend([
        step(Inst::Branch(flag, edge(), edge()), None),
        step(Inst::Block, None),
        step(Inst::Param, Some(Type::Bool)),
        step(Inst::Print(vec![target + 1]), None),
        step(Inst::Exit, None),
    ]);
    Ok(ir)
}

/// Probe all components independently and then exercise the actual link
/// path. The caller owns a private temporary directory and removes it.
/// Keep component rows separate so the CLI can escape each row, including
/// embedded line breaks in file names and tool diagnostics.
pub fn doctor(dir: Result<&Path, &std::io::Error>) -> Result<Vec<String>, Vec<String>> {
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
        let link = link_probe().and_then(|ir| emit(&ir, Emit::Exe, dir));
        match link {
            Ok(_) => report.push("Native link check passed".into()),
            Err(e) => {
                ok = false;
                report.push(format!("Native link check failed: {e}. Check LLVM, CC and libc6-dev, then rebuild the runtime with scripts/install.sh."));
            }
        }
    }
    if ok { Ok(report) } else { Err(report) }
}

/// A successful command can still be a no-op wrapper or a cross compiler.
/// Check the target and file kind before publishing or executing its output.
pub(super) fn check_output(path: &Path, kind: Emit) -> Result<(), String> {
    let metadata = path
        .symlink_metadata()
        .map_err(|e| format!("missing output {}: {e}", path.display()))?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(format!("missing or empty output {}", path.display()));
    }
    if matches!(kind, Emit::Obj | Emit::Exe) {
        let file =
            fs::File::open(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        if !super::elf::valid(&file, kind)
            .map_err(|e| format!("cannot read ELF records for {}: {e}", path.display()))?
        {
            return Err(format!(
                "invalid ELF target, layout or entry point in {}",
                path.display()
            ));
        }
        // A newly linked artifact must be executable by its owner.
        // Group/other execute bits cannot substitute for the owner's bit.
        if kind == Emit::Exe && metadata.permissions().mode() & 0o100 == 0 {
            return Err(format!("{} is not executable by its owner", path.display()));
        }
    }
    Ok(())
}

/// LLVM accepts empty modules and declarations without definitions. Check
/// the pinned tools' canonical text for the expected target and entry point
/// in addition to LLVM's own verifier.
pub(super) fn check_text(path: &Path, kind: Emit) -> Result<(), String> {
    let reader = BufReader::new(fs::File::open(path).map_err(|e| e.to_string())?);
    let triple = format!("target triple = \"{}\"", super::TARGET);
    let mut target = false;
    for line in reader.lines() {
        let line = line.map_err(|e| e.to_string())?;
        if kind == Emit::Asm {
            if line.starts_with("main:") {
                return Ok(());
            }
        } else if line == triple {
            target = true;
        } else if target && line.starts_with("define ") && line.contains(" i32 @main()") {
            return Ok(());
        }
    }
    Err(format!(
        "expected {} main definition in {}",
        super::TARGET,
        path.display()
    ))
}
