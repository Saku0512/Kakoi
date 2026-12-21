//! The only crate that invokes LLVM. Use text IR and pinned command-line
//! tools to avoid passing pointers or LLVM-owned resources across Rust FFI.
#![forbid(unsafe_code)]
use kakoi_core::ir::{Inst, Op, Program, Type};
use std::{
    collections::BTreeSet,
    env,
    ffi::OsStr,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

pub const TARGET: &str = "x86_64-unknown-linux-gnu";
pub const LLVM: &str = "19.1.7";

fn symbol(op: Op) -> &'static str {
    use Op::*;
    match op {
        Neg => "neg",
        Not => "not",
        Add => "add",
        Sub => "sub",
        Mul => "mul",
        Div => "div",
        Rem => "rem",
        Eq => "eq",
        Ne => "ne",
        Lt => "lt",
        Le => "le",
        Gt => "gt",
        Ge => "ge",
        Wrap => "wrap",
    }
}

pub fn lower(ir: &Program) -> Result<String, String> {
    ir.verify()?;
    let mut header = format!(
        "target triple = \"{TARGET}\"\n\
        declare void @koi_v1_init()\n\
        declare i64 @koi_v1_literal(ptr, i64, i8 zeroext)\n\
        declare void @koi_v1_print(i64, i8 zeroext)\n\
        declare void @koi_v1_line()\n\
        declare void @koi_v1_finish()\n"
    );
    let mut body = String::from("\ndefine i32 @main() {\nentry:\n  call void @koi_v1_init()\n");
    let mut declared = BTreeSet::new();
    for (id, step) in ir.0.iter().enumerate() {
        writeln!(body, "  ; bytes {}..{}", step.span.0, step.span.1).unwrap();
        match &step.inst {
            Inst::Const(v) => {
                let text = v.to_string();
                let kind = match v.ty() {
                    Type::Int => 0,
                    Type::Bool => 1,
                    Type::String => 2,
                };
                write!(
                    header,
                    "@lit{id} = private unnamed_addr constant [{} x i8] c\"",
                    text.len() + 1
                )
                .unwrap();
                for b in text.bytes() {
                    write!(header, "\\{b:02X}").unwrap()
                }
                header.push_str("\\00\"\n");
                writeln!(
                    body,
                    "  %r{id} = call i64 @koi_v1_literal(ptr @lit{id}, i64 {}, i8 zeroext {kind})",
                    text.len()
                )
                .unwrap();
            }
            Inst::Apply(op, args) => {
                let name = symbol(*op);
                if declared.insert(name) {
                    writeln!(
                        header,
                        "declare i64 @koi_v1_{name}({})",
                        vec!["i64"; args.len()].join(", ")
                    )
                    .unwrap();
                }
                let operands = args
                    .iter()
                    .map(|i| format!("i64 %r{i}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                writeln!(body, "  %r{id} = call i64 @koi_v1_{name}({operands})").unwrap();
            }
            Inst::Print(args) => {
                for (i, arg) in args.iter().enumerate() {
                    writeln!(
                        body,
                        "  call void @koi_v1_print(i64 %r{arg}, i8 zeroext {})",
                        u8::from(i > 0)
                    )
                    .unwrap();
                }
                body.push_str("  call void @koi_v1_line()\n")
            }
        }
    }
    body.push_str("  call void @koi_v1_finish()\n  ret i32 0\n}\n");
    Ok(header + &body)
}

fn run(cmd: &mut Command) -> Result<String, String> {
    let tool = cmd.get_program().to_string_lossy().into_owned();
    let output = cmd.output().map_err(|e| format!("{tool}: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "{tool} failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
fn llvm(name: &str) -> Result<Command, String> {
    let tool = match env::var_os("KAKOI_LLVM_BIN") {
        Some(dir) => PathBuf::from(dir).join(name),
        None => PathBuf::from(format!("{name}-19")),
    };
    let version = run(Command::new(&tool).arg("--version"))?;
    if !version
        .lines()
        .any(|l| l.contains("LLVM version") && l.split_whitespace().any(|word| word == LLVM))
    {
        return Err(format!(
            "{}: expected LLVM {LLVM}, found {}",
            tool.display(),
            version.lines().next().unwrap_or("unknown")
        ));
    }
    Ok(Command::new(tool))
}

fn runtime() -> Result<PathBuf, String> {
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let bin = exe.parent().ok_or("cannot locate compiler directory")?;
    let archive = "libkakoi_runtime.a";
    let paths = match env::var_os("KAKOI_RUNTIME") {
        Some(p) => vec![PathBuf::from(p)],
        None => vec![bin.join(archive), bin.join("../lib/kakoi").join(archive)],
    };
    paths
        .into_iter()
        .find(|p| p.is_file())
        .and_then(|p| p.canonicalize().ok())
        .ok_or("missing Kakoi runtime archive, build the workspace or set KAKOI_RUNTIME".into())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Emit {
    Kir,
    Llvm,
    Asm,
    Obj,
    Exe,
}

/// All intermediate files live in the caller's private scratch directory.
pub fn emit(ir: &Program, kind: Emit, dir: &Path) -> Result<PathBuf, String> {
    ir.verify()?;
    let result = dir.join("output");
    if kind == Emit::Kir {
        fs::write(&result, ir.to_string()).map_err(|e| e.to_string())?;
        return Ok(result);
    }
    let module = dir.join("module.ll");
    fs::write(&module, lower(ir)?).map_err(|e| e.to_string())?;
    run(llvm("opt")?
        .args(["-passes=verify", "-disable-output"])
        .arg(&module))?;
    if kind == Emit::Llvm {
        return Ok(module);
    }
    let obj = dir.join("module.o");
    let flag = if kind == Emit::Asm {
        "-filetype=asm"
    } else {
        "-filetype=obj"
    };
    run(llvm("llc")?
        .args([flag, "-relocation-model=pic", "-O0", "-o"])
        .arg(&obj)
        .arg(&module))?;
    if kind != Emit::Exe {
        return Ok(obj);
    }
    let cc = env::var_os("CC").unwrap_or_else(|| OsStr::new("cc").to_owned());
    run(Command::new(cc)
        .arg(obj)
        .arg(runtime()?)
        .args(["-ldl", "-lpthread", "-lm", "-o"])
        .arg(&result))?;
    Ok(result)
}
