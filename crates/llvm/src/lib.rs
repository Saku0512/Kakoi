//! The only crate that invokes LLVM. Use text IR and pinned command-line
//! tools to avoid passing pointers or LLVM-owned resources across Rust FFI.
#![forbid(unsafe_code)]
mod elf;
mod toolchain;
use kakoi_core::ir::{Inst, Op, Program, Type};
use std::{
    collections::BTreeSet,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
pub use toolchain::doctor;
use toolchain::{linker, llvm, runtime};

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
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Emit {
    Kir,
    Llvm,
    Asm,
    Obj,
    Exe,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Optimization {
    #[default]
    O0,
    O1,
    O2,
    O3,
}

impl Optimization {
    fn level(self) -> &'static str {
        match self {
            Self::O0 => "O0",
            Self::O1 => "O1",
            Self::O2 => "O2",
            Self::O3 => "O3",
        }
    }
}

/// Preserve the unoptimized API for callers that do not select a level.
pub fn emit(ir: &Program, kind: Emit, dir: &Path) -> Result<PathBuf, String> {
    emit_with(ir, kind, dir, Optimization::default())
}

/// All intermediate files live in the caller's private scratch directory.
pub fn emit_with(
    ir: &Program,
    kind: Emit,
    dir: &Path,
    optimization: Optimization,
) -> Result<PathBuf, String> {
    let result = dir.join("output");
    if kind == Emit::Kir {
        ir.verify()?;
        fs::write(&result, ir.to_string()).map_err(|e| e.to_string())?;
        return Ok(result);
    }
    // lower verifies the entire KIR before creating even the first file.
    let raw = dir.join("input.ll");
    fs::write(&raw, lower(ir)?).map_err(|e| e.to_string())?;
    let module = dir.join("module.ll");
    let opt = llvm("opt")?;
    let level = optimization.level();
    // A stable input basename keeps private build paths out of ModuleID
    // and source_filename, even when dumping at different destinations.
    run(Command::new(&opt)
        .current_dir(dir)
        .arg(format!("-passes=verify,default<{level}>,verify"))
        .args(["-verify-each", "-S", "-o", "module.ll", "input.ll"]))?;
    toolchain::check_output(&module, Emit::Llvm)?;
    // Verify the serialized artifact that llc or the caller will consume.
    run(Command::new(opt)
        .args(["-passes=verify", "-disable-output"])
        .arg(&module))?;
    toolchain::check_text(&module, Emit::Llvm)?;
    if kind == Emit::Llvm {
        return Ok(module);
    }
    let (flag, filename) = if kind == Emit::Asm {
        ("-filetype=asm", "module.s")
    } else {
        ("-filetype=obj", "module.o")
    };
    let obj = dir.join(filename);
    run(Command::new(llvm("llc")?)
        .args([flag, "-relocation-model=pic"])
        .arg(format!("-{level}"))
        .arg("-o")
        .arg(&obj)
        .arg(&module))?;
    toolchain::check_output(
        &obj,
        if kind == Emit::Asm {
            Emit::Asm
        } else {
            Emit::Obj
        },
    )?;
    if kind == Emit::Asm {
        toolchain::check_text(&obj, kind)?;
    }
    if kind != Emit::Exe {
        return Ok(obj);
    }
    run(Command::new(linker()?)
        .arg(obj)
        .arg(runtime()?)
        .args(["-ldl", "-lpthread", "-lm", "-o"])
        .arg(&result))?;
    toolchain::check_output(&result, Emit::Exe)?;
    Ok(result)
}
