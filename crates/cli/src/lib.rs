#![forbid(unsafe_code)]
use kakoi_llvm::{Emit, LLVM, TARGET};
use std::{
    env,
    ffi::OsString,
    fs, io,
    io::Write,
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
    process::{self, Command, ExitCode},
};

struct Temp(PathBuf);
impl Temp {
    fn make(parent: &Path) -> io::Result<Self> {
        let parent = parent.canonicalize()?;
        for i in 0..256 {
            let path = parent.join(format!(".kakoi-{}-{i}", process::id()));
            match fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other(
            "cannot allocate a private build directory",
        ))
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const DRIVER: &str =
    "Usage: kakoi check FILE | build FILE [-o PATH] | run FILE [--interpret] | --version";
const COMPILER: &str = "Usage: kakoic FILE [--emit kir|llvm-ir|asm|obj|exe] [-o PATH] | --version";
struct Options {
    file: PathBuf,
    output: Option<PathBuf>,
    emit: Emit,
    command: String,
    interpret: bool,
}
fn parse(tool: &str, args: Vec<OsString>) -> Option<Options> {
    let mut args = args.into_iter();
    let command = if tool == "kakoi" {
        args.next()?.into_string().ok()?
    } else {
        "build".into()
    };
    if !matches!(command.as_str(), "check" | "build" | "run") {
        return None;
    }
    let mut file = None;
    let mut output = None;
    let mut emit = None;
    let mut interpret = false;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-o") if output.is_none() && command == "build" => {
                output = Some(args.next()?.into())
            }
            Some("--interpret") if !interpret && command == "run" => interpret = true,
            Some("--emit") if tool == "kakoic" && emit.is_none() => {
                emit = Some(match args.next()?.to_str()? {
                    "kir" => Emit::Kir,
                    "llvm-ir" => Emit::Llvm,
                    "asm" => Emit::Asm,
                    "obj" => Emit::Obj,
                    "exe" => Emit::Exe,
                    _ => return None,
                })
            }
            Some(s) if s.starts_with('-') => return None,
            _ if file.is_none() => file = Some(arg.into()),
            _ => return None,
        }
    }
    Some(Options {
        command,
        file: file?,
        output,
        emit: emit.unwrap_or(Emit::Exe),
        interpret,
    })
}
type Error = (u8, String);
fn failed(e: impl std::fmt::Display) -> Error {
    (5, e.to_string())
}

fn execute(opts: Options) -> Result<u8, Error> {
    let file = &opts.file;
    let input = fs::read(file).map_err(|e| failed(format!("{}: {e}", file.display())))?;
    let ir = kakoi_core::check(&input).map_err(|e| {
        let code = match e.code {
            "UnsupportedCore" | "UnsupportedExtension" => 3,
            "ResourceLimit" => 4,
            "InternalError" => 5,
            _ => 1,
        };
        let at = e.span.0;
        let line = input[..at].iter().filter(|&&b| b == b'\n').count() + 1;
        let column = at
            - input[..at]
                .iter()
                .rposition(|&b| b == b'\n')
                .map_or(0, |i| i + 1)
            + 1;
        (
            code,
            format!(
                "{}:{line}:{column}: {} [bytes {at}..{}]: {}",
                file.display(),
                e.code,
                e.span.1,
                e.message
            ),
        )
    })?;
    if opts.command == "check" {
        return Ok(0);
    }
    if opts.interpret {
        ir.interpret(io::stdout().lock())
            .map_err(kakoi_core::output_failure)?;
        return Ok(0);
    }
    if opts.command == "run" {
        // Never select an existing executable by its source basename.
        let temp = Temp::make(&env::temp_dir()).map_err(failed)?;
        let exe = kakoi_llvm::emit(&ir, Emit::Exe, &temp.0).map_err(failed)?;
        let status = Command::new(exe).status().map_err(failed)?;
        return Ok(status.code().unwrap_or(5) as u8);
    }
    let out = opts.output.unwrap_or_else(|| {
        file.with_extension(match opts.emit {
            Emit::Kir => "kir",
            Emit::Llvm => "ll",
            Emit::Asm => "s",
            Emit::Obj => "o",
            Emit::Exe => "",
        })
    });
    if let Ok(existing) = out.metadata() {
        let source = file.metadata().map_err(failed)?;
        if (source.dev(), source.ino()) == (existing.dev(), existing.ino()) {
            return Err(failed("refusing to overwrite the source file"));
        }
        if !existing.is_file() {
            return Err(failed("expected a regular output file"));
        }
    }
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temp = Temp::make(parent).map_err(failed)?;
    let built = kakoi_llvm::emit(&ir, opts.emit, &temp.0).map_err(failed)?;
    fs::rename(built, &out).map_err(failed)?;
    Ok(0)
}

fn dispatch(tool: &str) -> Result<u8, Error> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let usage = if tool == "kakoi" { DRIVER } else { COMPILER };
    if args == ["--version"] || args == ["--help"] {
        let mut out = io::stdout().lock();
        let line = if args == ["--version"] {
            writeln!(
                out,
                "{tool} {} | Kakoi 0.3.0 (partial core) | extensions: none | {TARGET} | LLVM {LLVM} (required)",
                env!("CARGO_PKG_VERSION")
            )
        } else {
            writeln!(out, "{usage}")
        };
        line.and_then(|_| out.flush())
            .map_err(kakoi_core::output_failure)?;
        return Ok(0);
    }
    execute(parse(tool, args).ok_or_else(|| (2, usage.to_owned()))?)
}

pub fn main_run(tool: &str) -> ExitCode {
    match dispatch(tool) {
        Ok(code) => ExitCode::from(code),
        Err((code, msg)) => {
            let _ = writeln!(io::stderr().lock(), "{msg}");
            ExitCode::from(code)
        }
    }
}
