#![forbid(unsafe_code)]
mod diagnostics;
mod explain;
mod format;
mod ja;
mod project;
mod release_update;
mod repl;
use diagnostics::Language;
use kakoi_core::sampling::Choices;
use kakoi_llvm::{Emit, LLVM, Optimization, Target};
use std::{
    env,
    ffi::OsString,
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    process::{self, Command, ExitCode},
};

struct Temp(PathBuf);
impl Temp {
    fn make(parent: &Path) -> io::Result<Self> {
        let parent = parent.canonicalize()?;
        for i in 0..256 {
            let path = parent.join(format!(".kakoi-{}-{i}", process::id()));
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&path) {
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

const DRIVER: &str = "Usage: kakoi new PATH [--lib] [--name NAME] | init [--lib] [--name NAME] | check [FILE] [--manifest-path PATH] | explain CODE | fmt [--check] [--declarations] [FILE|-] | repl | build [FILE] [--manifest-path PATH] [-O0..-O3] [-o PATH] | run [FILE] [--manifest-path PATH] [--bin NAME] [--seed N] [--interpret | -O0..-O3] | clean [--manifest-path PATH] | doctor | upgrade | --version\nOptional for compilation commands: --diagnostic-format=json, --lang en|ja";
const COMPILER: &str = "Usage: kakoic FILE [-O0..-O3] [--emit kir|lowered|llvm-ir|asm|obj|exe] [-o PATH] | --version\nOptional for file commands: --diagnostic-format=json";
struct Options {
    file: PathBuf,
    output: Option<PathBuf>,
    emit: Emit,
    command: String,
    interpret: bool,
    seed: Option<u64>,
    language: Language,
    optimization: Optimization,
    declarations: bool,
}
const JSON_FLAG: &str = "--diagnostic-format=json";

// Select the renderer before validating the command. A malformed option
// earlier in argv must not force a text response. Preserve literal -o paths.
fn requests_json(tool: &str, args: &[OsString]) -> bool {
    // Only build commands take an output path. On run, an invalid seed
    // such as "-o" must not hide a following JSON request.
    let builds = tool == "kakoic" || args.first().is_some_and(|arg| arg == "build");
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if builds && arg == "-o" {
            args.next();
        } else if arg == JSON_FLAG {
            return true;
        }
    }
    false
}

fn parse(tool: &str, args: Vec<OsString>) -> Option<Options> {
    let mut args = args.into_iter().peekable();
    let mut seen_json = args.next_if(|arg| arg == JSON_FLAG).is_some();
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
    let mut seed = None;
    let mut language = None;
    let mut optimization = None;
    let mut declarations = false;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some(JSON_FLAG) if !seen_json => seen_json = true,
            Some("--declarations") if command == "check" && !declarations => declarations = true,
            Some("-o") if output.is_none() && command == "build" => {
                output = Some(args.next()?.into())
            }
            Some("--lang") if command == "check" && language.is_none() => {
                language = Some(match args.next()?.to_str()? {
                    "en" => Language::English,
                    "ja" => Language::Japanese,
                    _ => return None,
                });
            }
            Some("--seed") if command == "run" && seed.is_none() => {
                let value = args.next()?;
                let digits = value.to_str()?;
                if !digits.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                seed = Some(digits.parse::<u64>().ok()?);
            }
            Some("--interpret") if !interpret && command == "run" => interpret = true,
            Some("--emit") if tool == "kakoic" && emit.is_none() => {
                emit = Some(match args.next()?.to_str()? {
                    "kir" => Emit::Kir,
                    "lowered" => Emit::Lowered,
                    "llvm-ir" => Emit::Llvm,
                    "asm" => Emit::Asm,
                    "obj" => Emit::Obj,
                    "exe" => Emit::Exe,
                    _ => return None,
                })
            }
            Some(flag)
                if flag.starts_with("-O") && optimization.is_none() && command != "check" =>
            {
                optimization = Some(match flag {
                    "-O0" => Optimization::O0,
                    "-O1" => Optimization::O1,
                    "-O2" => Optimization::O2,
                    "-O3" => Optimization::O3,
                    _ => return None,
                });
            }
            // An invalid UTF-8 suffix must not turn an option into a path.
            _ if arg.as_encoded_bytes().starts_with(b"-") => return None,
            _ if file.is_none() => file = Some(arg.into()),
            _ => return None,
        }
    }
    if interpret && optimization.is_some() {
        return None;
    }
    Some(Options {
        optimization: optimization.unwrap_or_default(),
        command,
        file: file?,
        output,
        emit: emit.unwrap_or(Emit::Exe),
        interpret,
        seed,
        language: language.unwrap_or(Language::English),
        declarations,
    })
}
type Error = (u8, String);
fn failed(e: impl std::fmt::Display) -> Error {
    (5, e.to_string())
}

fn execute(opts: Options, json: bool) -> Result<u8, Error> {
    let file = &opts.file;
    let input = fs::read(file).map_err(|e| {
        if !json && opts.language == Language::Japanese {
            failed(format!("{}: {}", file.display(), ja::read_error(&e)))
        } else {
            failed(format!("{}: {e}", file.display()))
        }
    })?;
    let result = if opts.command == "check" {
        if opts.declarations {
            kakoi_core::validate_declarations(&input).map(|()| None)
        } else {
            kakoi_core::validate(&input).map(|()| None)
        }
    } else {
        kakoi_core::check_all(&input).map(Some)
    };
    let ir = match result {
        Ok(None) => return Ok(0),
        Ok(Some(program)) => program,
        Err(errors) => {
            let code = diagnostics::status(errors[0].code);
            // A secondary stderr failure must preserve the primary status.
            let _ = diagnostics::report(file, &input, &errors, json, opts.language);
            return Ok(code);
        }
    };
    if opts.interpret {
        let mut choices = opts
            .seed
            .map_or_else(Choices::from_env, Choices::seeded_from_env);
        choices
            .bind_program(kakoi_core::sampling::trace_fingerprint(&input))
            .map_err(|code| (1, format!("Kakoi runtime error: {code}")))?;
        ir.interpret_with(io::stdout().lock(), &mut choices)
            .map_err(|e| {
                if let Some(cause) = e
                    .get_ref()
                    .and_then(|cause| cause.downcast_ref::<kakoi_core::ir::RuntimeError>())
                {
                    (cause.exit_status(), format!("Kakoi runtime error: {e}"))
                } else {
                    kakoi_core::output_failure(e)
                }
            })?;
        return Ok(0);
    }
    if opts.command == "run" {
        // Never select an existing executable by its source basename.
        let temp = Temp::make(&env::temp_dir()).map_err(failed)?;
        let exe = kakoi_llvm::emit_for_run_traced(
            &ir,
            &temp.0,
            opts.optimization,
            opts.seed,
            kakoi_core::sampling::trace_fingerprint(&input),
        )
        .map_err(failed)?;
        if json {
            let output = Command::new(exe)
                .stdout(process::Stdio::inherit())
                .output()
                .map_err(failed)?;
            let code = output.status.code().unwrap_or(5) as u8;
            if !output.status.success() || !output.stderr.is_empty() {
                let message = if output.stderr.is_empty() {
                    format!("program exited with {}", output.status)
                } else {
                    String::from_utf8_lossy(&output.stderr)
                        .trim_end()
                        .to_owned()
                };
                return Err((code, message));
            }
            return Ok(0);
        }
        let status = Command::new(exe).status().map_err(failed)?;
        return Ok(status.code().unwrap_or(5) as u8);
    }
    let target = Target::host().map_err(failed)?;
    let out = opts.output.unwrap_or_else(|| {
        file.with_extension(match opts.emit {
            Emit::Kir => "kir",
            Emit::Lowered => "lowered",
            Emit::Llvm => "ll",
            Emit::Asm => "s",
            Emit::Obj => target.object_extension,
            Emit::Exe => target.executable_extension,
        })
    });
    if let Ok(existing) = out.metadata() {
        let source = kakoi_platform::snapshot(file).map_err(failed)?;
        let output = kakoi_platform::snapshot(&out).map_err(failed)?;
        if source.identity == output.identity {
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
    let built = kakoi_llvm::emit_with_trace(
        &ir,
        opts.emit,
        &temp.0,
        opts.optimization,
        kakoi_core::sampling::trace_fingerprint(&input),
    )
    .map_err(failed)?;
    fs::rename(built, &out).map_err(failed)?;
    Ok(0)
}

fn version(tool: &str) -> String {
    let target = Target::host().map_or("unsupported", |target| target.triple);
    format!(
        "{tool} {} | Kakoi language 0.4.0 (partial core) | extensions: odds | {target} | LLVM {LLVM} (required)",
        env!("CARGO_PKG_VERSION")
    )
}

fn doctor() -> Result<u8, Error> {
    let temp = Temp::make(&env::temp_dir());
    let (rows, status) = match kakoi_llvm::doctor(temp.as_ref().map(|t| t.0.as_path())) {
        Ok(report) => (report, 0),
        Err(report) => (report, 5),
    };
    let header = version("kakoi");
    let message = rows
        .iter()
        .map(|line| diagnostics::clean(line))
        .collect::<Vec<_>>()
        .join("\n");
    if status == 0 {
        let mut out = io::stdout().lock();
        writeln!(out, "{header}\n{message}")
            .and_then(|_| out.flush())
            .map_err(kakoi_core::output_failure)?;
    } else {
        let _ = writeln!(io::stderr().lock(), "{header}\n{message}");
    }
    Ok(status)
}

fn dispatch(tool: &str, json: &mut bool, file: &mut Option<PathBuf>) -> Result<u8, Error> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let usage = if tool == "kakoi" { DRIVER } else { COMPILER };
    if tool == "kakoi" {
        if let Some(result) = project::scaffold_command(&args) {
            return result.map(|()| 0).map_err(failed);
        }
    }
    if tool == "kakoi" && args == ["doctor"] {
        return doctor();
    }
    if tool == "kakoi" && args == ["upgrade"] {
        return release_update::upgrade().map_err(failed);
    }
    if tool == "kakoi" && args == ["--refresh-release-cache"] {
        release_update::refresh_cache();
        return Ok(0);
    }
    if args == ["--version"] || args == ["--help"] {
        let mut out = io::stdout().lock();
        let line = if args == ["--version"] {
            writeln!(out, "{}", version(tool))
        } else {
            writeln!(out, "{usage}")
        };
        line.and_then(|_| out.flush())
            .map_err(kakoi_core::output_failure)?;
        return Ok(0);
    }
    *json = requests_json(tool, &args);
    if tool == "kakoi" && args == ["repl"] {
        return repl::run();
    }
    let start = usize::from(args.first().is_some_and(|arg| arg == JSON_FLAG));
    if tool == "kakoi" && args.get(start).is_some_and(|arg| arg == "fmt") {
        return format::run(&args[start + 1..], start == 1, file);
    }
    if tool == "kakoi" && !*json && args.first().is_some_and(|arg| arg == "explain") {
        let [_, code] = args.as_slice() else {
            return Err((2, "Usage: kakoi explain CODE".into()));
        };
        return explain::run(code.to_str().unwrap_or_default());
    }
    if tool == "kakoi" {
        *json = requests_json(tool, &args);
        if let Some(options) = project::parse_project_command(&args) {
            let options = options.map_err(|error| (2, error.to_string()))?;
            *file = options
                .manifest
                .clone()
                .or_else(|| Some(PathBuf::from("Kakoi.toml")));
            return project::execute_project(options, *json);
        }
    }
    let opts = parse(tool, args).ok_or_else(|| (2, usage.to_owned()))?;
    *file = Some(opts.file.clone());
    execute(opts, *json)
}

pub fn main_run(tool: &str) -> ExitCode {
    let compilation = tool == "kakoic"
        || matches!(
            env::args_os()
                .nth(1)
                .and_then(|arg| arg.into_string().ok())
                .as_deref(),
            Some("check" | "build" | "run")
        );
    let mut json = false;
    let mut file = None;
    let result = match dispatch(tool, &mut json, &mut file) {
        Ok(code) => ExitCode::from(code),
        Err((code, msg)) => {
            if msg != diagnostics::REPORTED_ERROR {
                diagnostics::driver(json, file.as_deref(), code, &msg);
            }
            ExitCode::from(code)
        }
    };
    if compilation && file.is_some() && !json {
        release_update::notice();
    }
    result
}
