//! The only crate that invokes LLVM. Use text IR and pinned command-line
//! tools to avoid passing pointers or LLVM-owned resources across Rust FFI.
#![forbid(unsafe_code)]
mod artifact;
mod elf;
mod macho;
mod pe;
mod target;
mod toolchain;
use kakoi_core::ir::{Edge, Inst, Leaf, Op, Program, Type, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
pub use target::Target;
pub use toolchain::doctor;
use toolchain::{linker, llvm, runtime};

pub const LLVM: &str = "19.1.7";

fn symbol(op: Op) -> &'static str {
    use Op::*;
    match op {
        Index => "index",
        ArraySet => "array_set",
        ArrayLen => "array_len",
        ArrayUnique => "array_unique",
        ArraySortedAsc => "array_sorted_asc",
        ArraySortedDesc => "array_sorted_desc",
        ToRational => "to_rational",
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
        Clamp => "clamp",
        Bounce => "bounce",
        Choose => "choose",
        ScalarRank => "scalar_rank",
        ByteCount => "byte_count",
        StartsWith => "starts_with",
        EndsWith => "ends_with",
        CharsIn => "chars_in",
        PatternMatches => "pattern_matches",
        Both => "both",
        ScalarCount => "scalar_count",
        Between => "between",
        Either => "either",
    }
}

fn transfer(body: &mut String, edge: &Edge) {
    for reg in &edge.args {
        writeln!(body, "  call void @koi_v1_stage(i64 %r{reg})").unwrap();
    }
    body.push_str("  call void @koi_v1_enter()\n");
    writeln!(body, "  br label %bb{}", edge.target).unwrap();
}

const FINISH: &str = "  call void @koi_v1_finish()\n  ret i32 0\n";

// Binary populations and UTF-8 literals are both length-delimited. Include
// one extra byte so even an empty payload has a valid non-null address.
fn global_bytes(header: &mut String, name: &str, id: usize, bytes: &[u8]) {
    write!(
        header,
        "@{name}{id} = private unnamed_addr constant [{} x i8] c\"",
        bytes.len() + 1
    )
    .unwrap();
    for b in bytes {
        write!(header, "\\{b:02X}").unwrap();
    }
    header.push_str("\\00\"\n");
}

pub fn lower(ir: &Program) -> Result<String, String> {
    lower_with_seed(ir, None)
}

fn lower_with_seed(ir: &Program, seed: Option<u64>) -> Result<String, String> {
    ir.verify()?;
    let module = ir.has_functions();
    let target = Target::host()?;
    let mut header = format!(
        "target datalayout = \"{}\"\n\
        target triple = \"{}\"\n\
        declare void @koi_v1_init()\n\
        declare i64 @koi_v1_literal(ptr, i64, i8 zeroext)\n\
        declare void @koi_v1_print(i64, i8 zeroext)\n\
        declare void @koi_v1_line()\n\
        declare void @koi_v1_finish()\n",
        target.layout, target.triple
    );
    let mut body = if module {
        header.push_str("declare void @koi_v1_call_enter()\ndeclare i64 @koi_v1_call_leave(i64, i8 zeroext)\ndeclare void @koi_v1_trap()\n");
        String::new()
    } else {
        String::from("\ndefine i32 @main() {\nentry:\n  call void @koi_v1_init()\n")
    };
    if seed.is_some() {
        header.push_str("declare void @koi_v1_seed(i64)\n");
    }
    if let Some(seed) = seed.filter(|_| !module) {
        writeln!(body, "  call void @koi_v1_seed(i64 {seed})").unwrap();
    }
    if ir.has_blocks() {
        header.push_str("declare zeroext i8 @koi_v1_condition(i64)\ndeclare void @koi_v1_stage(i64)\ndeclare void @koi_v1_enter()\n");
        if !module {
            body.push_str("  br label %bb0\n");
        }
    }
    let mut param = 0;
    let mut declared = BTreeSet::new();
    let globals = ir.draw_globals();
    let mut populations = BTreeMap::new();
    let mut function_index = 0;
    let mut main_index = None;
    for (id, step) in ir.0.iter().enumerate() {
        writeln!(body, "  ; bytes {}..{}", step.span.0, step.span.1).unwrap();
        match &step.inst {
            Inst::Function { name, .. } => {
                if function_index > 0 {
                    body.push_str("}\n");
                }
                if name == "main" {
                    main_index = Some(function_index);
                }
                writeln!(
                    body,
                    "define internal i64 @kakoi_fn{function_index}() {{\nentry:\n  br label %bb{}",
                    id + 1
                )
                .unwrap();
                function_index += 1;
            }
            Inst::Block => {
                param = 0;
                writeln!(body, "bb{id}:").unwrap();
            }
            Inst::Param => {
                // koi_v1_enter assigns consecutive handles to the selected
                // edge's arguments. No predecessor handles survive the edge.
                writeln!(body, "  %r{id} = add i64 0, {param}").unwrap();
                param += 1;
            }
            Inst::Jump(edge) => transfer(&mut body, edge),
            Inst::Branch(cond, yes, no) => {
                writeln!(
                    body,
                    "  %flag{id} = call zeroext i8 @koi_v1_condition(i64 %r{cond})"
                )
                .unwrap();
                writeln!(body, "  %test{id} = icmp ne i8 %flag{id}, 0").unwrap();
                writeln!(body, "  br i1 %test{id}, label %yes{id}, label %no{id}").unwrap();
                // Distinct edge blocks also handle two different transfers
                // from the same branch into the very same join.
                writeln!(body, "yes{id}:").unwrap();
                transfer(&mut body, yes);
                writeln!(body, "no{id}:").unwrap();
                transfer(&mut body, no);
            }
            Inst::Exit if module => {
                writeln!(body, "  %rv{id} = call i64 @koi_v1_call_leave(i64 0, i8 zeroext 0)\n  ret i64 %rv{id}").unwrap();
            }
            Inst::Exit => body.push_str(FINISH),
            Inst::Call { function, args } => {
                for reg in args {
                    writeln!(body, "  call void @koi_v1_stage(i64 %r{reg})").unwrap();
                }
                body.push_str("  call void @koi_v1_call_enter()\n");
                writeln!(body, "  %r{id} = call i64 @kakoi_fn{function}()").unwrap();
            }
            Inst::Return(value) => {
                let (reg, present) = value.map_or(("0".to_owned(), 0), |r| (format!("%r{r}"), 1));
                writeln!(body, "  %rv{id} = call i64 @koi_v1_call_leave(i64 {reg}, i8 zeroext {present})\n  ret i64 %rv{id}").unwrap();
            }
            Inst::Trap => body.push_str("  call void @koi_v1_trap()\n  unreachable\n"),
            Inst::Const(Value::Float(x)) => {
                if declared.insert("float") {
                    header.push_str("declare i64 @koi_v1_float(i64)\n");
                }
                writeln!(
                    body,
                    "  %r{id} = call i64 @koi_v1_float(i64 {})",
                    x.get().to_bits()
                )
                .unwrap();
            }
            Inst::Const(Value::Char(c)) => {
                if declared.insert("char") {
                    header.push_str("declare i64 @koi_v1_char(i32)\n");
                }
                writeln!(
                    body,
                    "  %r{id} = call i64 @koi_v1_char(i32 {})",
                    u32::from(*c)
                )
                .unwrap();
            }
            Inst::Const(Value::Enum(owner, variant)) => {
                if declared.insert("enum") {
                    header.push_str("declare i64 @koi_v1_enum(i64, ptr, i64)\n");
                }
                global_bytes(&mut header, "lit", id, variant.as_bytes());
                writeln!(
                    body,
                    "  %r{id} = call i64 @koi_v1_enum(i64 {owner}, ptr @lit{id}, i64 {})",
                    variant.len()
                )
                .unwrap();
            }
            Inst::Const(v) => {
                let text = v.to_string();
                let kind = match v.ty() {
                    Type::Int => 0,
                    Type::Rational => 3,
                    Type::Bool => 1,
                    Type::String => 2,
                    Type::Char | Type::Float => unreachable!("handled above"),
                    Type::Array(_) => return Err("array constants require construction".into()),
                    Type::Record(_) => return Err("record constants require construction".into()),
                    Type::Enum(_) => unreachable!("handled above"),
                };
                global_bytes(&mut header, "lit", id, text.as_bytes());
                writeln!(
                    body,
                    "  %r{id} = call i64 @koi_v1_literal(ptr @lit{id}, i64 {}, i8 zeroext {kind})",
                    text.len()
                )
                .unwrap();
            }
            Inst::Array { ty, elements } => {
                if declared.insert("array") {
                    header.push_str("declare i64 @koi_v1_array(i64, i64, i64)\n");
                }
                if !ir.has_blocks() && declared.insert("stage") {
                    header.push_str("declare void @koi_v1_stage(i64)\n");
                }
                for reg in elements {
                    writeln!(body, "  call void @koi_v1_stage(i64 %r{reg})").unwrap();
                }
                let (kind, owner) = match ty.leaf {
                    Leaf::Int => (0, 0),
                    Leaf::Bool => (1, 0),
                    Leaf::Char => (2, 0),
                    Leaf::String => (3, 0),
                    Leaf::Record(id) => (4, id),
                    Leaf::Enum(id) => (5, id),
                    Leaf::Float => (6, 0),
                    Leaf::Rational => (7, 0),
                };
                writeln!(
                    body,
                    "  %r{id} = call i64 @koi_v1_array(i64 {kind}, i64 {owner}, i64 {})",
                    ty.depth
                )
                .unwrap();
            }
            Inst::Record { owner, fields, .. } => {
                if declared.insert("record") {
                    header.push_str("declare i64 @koi_v1_record(i64, i64)\n");
                    if !ir.has_blocks() && declared.insert("stage") {
                        header.push_str("declare void @koi_v1_stage(i64)\n");
                    }
                }
                for reg in fields {
                    writeln!(body, "  call void @koi_v1_stage(i64 %r{reg})").unwrap();
                }
                writeln!(
                    body,
                    "  %r{id} = call i64 @koi_v1_record(i64 {owner}, i64 {})",
                    fields.len()
                )
                .unwrap();
            }
            Inst::Field { record, index, .. } => {
                if declared.insert("field") {
                    header.push_str("declare i64 @koi_v1_field(i64, i64)\n");
                }
                writeln!(
                    body,
                    "  %r{id} = call i64 @koi_v1_field(i64 %r{record}, i64 {index})"
                )
                .unwrap();
            }
            Inst::Draw(population) => {
                // Share only the immutable data. Every evaluation must call
                // the runtime, even for an unused result or a singleton.
                if populations.is_empty() {
                    header.push_str("declare i64 @koi_v1_draw(ptr, i64)\n");
                }
                let global = globals[&id];
                let len = *populations.entry(global).or_insert_with(|| {
                    let bytes = population.encode();
                    global_bytes(&mut header, "population", global, &bytes);
                    bytes.len()
                });
                writeln!(
                    body,
                    "  %r{id} = call i64 @koi_v1_draw(ptr @population{global}, i64 {len})"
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
    if module {
        body.push_str("}\n\ndefine i32 @main() {\nentry:\n  call void @koi_v1_init()\n");
        if let Some(seed) = seed {
            writeln!(body, "  call void @koi_v1_seed(i64 {seed})").unwrap();
        }
        body.push_str("  call void @koi_v1_call_enter()\n");
        writeln!(body, "  call i64 @kakoi_fn{}()", main_index.unwrap()).unwrap();
        body.push_str(FINISH);
    } else if !ir.has_blocks() {
        body.push_str(FINISH);
    }
    body.push_str("}\n");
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    emit_artifact(ir, kind, dir, optimization, None)
}

/// Only the temporary executable used by `run` can carry a replay seed.
/// The call is in the entry block, before any loop or draw.
pub fn emit_for_run(
    ir: &Program,
    dir: &Path,
    optimization: Optimization,
    seed: Option<u64>,
) -> Result<PathBuf, String> {
    emit_artifact(ir, Emit::Exe, dir, optimization, seed)
}

fn emit_artifact(
    ir: &Program,
    kind: Emit,
    dir: &Path,
    optimization: Optimization,
    seed: Option<u64>,
) -> Result<PathBuf, String> {
    let target = Target::host()?;
    let result = dir.join(format!(
        "output{}",
        if kind == Emit::Exe && !target.executable_extension.is_empty() {
            ".exe"
        } else {
            ""
        }
    ));
    if kind == Emit::Kir {
        ir.verify()?;
        fs::write(&result, ir.to_string()).map_err(|e| e.to_string())?;
        return Ok(result);
    }
    // lower verifies the entire KIR before creating even the first file.
    let raw = dir.join("input.ll");
    fs::write(&raw, lower_with_seed(ir, seed)?).map_err(|e| e.to_string())?;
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
        ("-filetype=asm", "module.s".to_owned())
    } else {
        (
            "-filetype=obj",
            format!("module.{}", target.object_extension),
        )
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
    let mut link = Command::new(linker()?);
    if target.format == target::Format::Pe {
        link.arg(format!("--target={}", target.triple));
    }
    link.arg(obj).arg(runtime()?);
    if target.format == target::Format::Elf {
        link.args(["-ldl", "-lpthread", "-lm"]);
    } else if target.format == target::Format::Pe {
        link.args([
            "-ladvapi32",
            "-lbcrypt",
            "-ldbghelp",
            "-lkernel32",
            "-lntdll",
            "-lsynchronization",
            "-luserenv",
            "-lws2_32",
        ]);
    }
    let linked = link
        .arg("-o")
        .arg(&result)
        .output()
        .map_err(|e| e.to_string())?;
    if !linked.status.success() {
        return Err(format!(
            "native link failed ({}): stdout: {}\nstderr: {}",
            linked.status,
            String::from_utf8_lossy(&linked.stdout),
            String::from_utf8_lossy(&linked.stderr)
        ));
    }
    toolchain::check_output(&result, Emit::Exe)?;
    Ok(result)
}
