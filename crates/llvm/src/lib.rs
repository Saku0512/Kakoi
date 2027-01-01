//! The only crate that invokes LLVM. Use text IR and pinned command-line
//! tools to avoid passing pointers or LLVM-owned resources across Rust FFI.
#![forbid(unsafe_code)]
mod artifact;
mod elf;
mod facts;
mod lower_ir;
mod macho;
mod pe;
mod target;
mod toolchain;
use kakoi_core::ir::{Edge, Inst, Leaf, Op, Program, Type, Value};
use lower_ir::{Kind, Plan, Repr, Rewrite, Rewrites, integer_repr};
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

fn handle(body: &mut String, ir: &Program, plan: &Plan, reg: usize, label: &str) -> String {
    let Some(repr) = plan.steps[reg].repr else {
        unreachable!("verified value operand")
    };
    if !repr.native() {
        return format!("%r{reg}");
    }
    if plan.steps[reg].kind == Kind::Runtime {
        return format!("%r{reg}");
    }
    let name = format!("%box{label}");
    match repr {
        Repr::Bool => {
            writeln!(body, "  %byte{label} = zext i1 %n{reg} to i8").unwrap();
            writeln!(
                body,
                "  {name} = call i64 @koi_v1_bool(i8 zeroext %byte{label})"
            )
            .unwrap();
        }
        Repr::UnicodeScalar => {
            writeln!(body, "  {name} = call i64 @koi_v1_char(i32 %n{reg})").unwrap()
        }
        Repr::Binary64 => {
            writeln!(body, "  %bits{label} = bitcast double %n{reg} to i64").unwrap();
            writeln!(body, "  {name} = call i64 @koi_v1_float(i64 %bits{label})").unwrap();
        }
        Repr::NativeInt { signed, bits } => {
            let function = if signed { "i64" } else { "u64" };
            let value = if bits < 64 {
                let conversion = if signed { "sext" } else { "zext" };
                writeln!(body, "  %wide{label} = {conversion} i{bits} %n{reg} to i64").unwrap();
                format!("%wide{label}")
            } else {
                format!("%n{reg}")
            };
            writeln!(body, "  {name} = call i64 @koi_v1_{function}(i64 {value})").unwrap()
        }
        Repr::EnumTag(_) => {
            let Inst::Const(Value::Enum(owner, variant)) = &ir.0[reg].inst else {
                unreachable!("only enum constants are directly represented")
            };
            writeln!(
                body,
                "  {name} = call i64 @koi_v1_enum(i64 {owner}, ptr @lit{reg}, i64 {})",
                variant.len()
            )
            .unwrap();
        }
        _ => unreachable!("verified boxed representation"),
    }
    name
}

fn block_params(ir: &Program, target: usize) -> Vec<usize> {
    (target + 1..ir.0.len())
        .take_while(|&id| matches!(ir.0[id].inst, Inst::Param))
        .collect()
}

fn edge_value_name(plan: &Plan, reg: usize, param: usize, label: &str, index: usize) -> String {
    if plan.steps[reg].repr == plan.steps[param].repr {
        format!("%n{reg}")
    } else {
        format!("%edge{label}_{index}")
    }
}

fn native_edge_value(
    body: &mut String,
    plan: &Plan,
    reg: usize,
    param: usize,
    label: &str,
    index: usize,
) {
    let target = plan.steps[param].repr.unwrap();
    let name = edge_value_name(plan, reg, param, label, index);
    native_value(body, plan, reg, target, &name);
}

fn native_value(body: &mut String, plan: &Plan, reg: usize, target: Repr, name: &str) -> String {
    let source = plan.steps[reg].repr.unwrap();
    if source == target {
        return format!("%n{reg}");
    }
    let Repr::NativeInt { signed, bits } = target else {
        unreachable!("only integer edge widths can differ")
    };
    match source {
        Repr::NativeInt { .. } => {
            let wide = wide_int(body, plan, reg, &format!("cast{}", &name[1..]));
            writeln!(body, "  {name} = trunc i128 {wide} to i{bits}").unwrap();
        }
        Repr::BigInt => {
            let conversion = if signed { "i64" } else { "u64" };
            let raw = format!("%raw{}", &name[1..]);
            writeln!(
                body,
                "  {raw} = call i64 @koi_v1_int_{conversion}(i64 %r{reg})"
            )
            .unwrap();
            if bits < 64 {
                writeln!(body, "  {name} = trunc i64 {raw} to i{bits}").unwrap();
            } else {
                writeln!(body, "  {name} = add i64 0, {raw}").unwrap();
            }
        }
        _ => unreachable!("verified same-type edge representation"),
    }
    name.to_owned()
}

fn incoming_phis(ir: &Program, plan: &Plan) -> BTreeMap<usize, Vec<(String, String)>> {
    let mut incoming = BTreeMap::<usize, Vec<(String, String)>>::new();
    let mut add = |edge: &Edge, label: String| {
        for (index, (param, reg)) in block_params(ir, edge.target)
            .into_iter()
            .zip(&edge.args)
            .enumerate()
        {
            if plan.steps[param].kind == Kind::NativeParam {
                incoming.entry(param).or_default().push((
                    edge_value_name(plan, *reg, param, &label, index),
                    label.clone(),
                ));
            }
        }
    };
    for (id, step) in ir.0.iter().enumerate() {
        match &step.inst {
            Inst::Jump(edge) => add(edge, format!("jump{id}")),
            Inst::Branch(_, yes, no) => {
                add(yes, format!("yes{id}"));
                add(no, format!("no{id}"));
            }
            _ => {}
        }
    }
    incoming
}

fn transfer(
    body: &mut String,
    ir: &Program,
    plan: &Plan,
    edge: &Edge,
    label: &str,
    recycle_arena: bool,
) {
    for (index, (param, reg)) in block_params(ir, edge.target)
        .into_iter()
        .zip(&edge.args)
        .enumerate()
    {
        if plan.steps[param].kind == Kind::NativeParam {
            native_edge_value(body, plan, *reg, param, label, index);
        } else {
            let value = handle(body, ir, plan, *reg, &format!("{label}_{index}"));
            writeln!(body, "  call void @koi_v1_stage(i64 {value})").unwrap();
        }
    }
    if recycle_arena {
        body.push_str("  call void @koi_v1_enter()\n");
    }
    writeln!(body, "  br label %bb{}", edge.target).unwrap();
}

struct FunctionAbi {
    parameters: Vec<usize>,
    result: Option<Type>,
    native_result: Option<Repr>,
    native_only: bool,
}

impl FunctionAbi {
    fn llvm_result(&self) -> &'static str {
        match (self.result, self.native_result) {
            (None, _) => "void",
            (Some(_), Some(repr)) => repr.llvm(),
            (Some(_), None) => "i64",
        }
    }

    fn typed_arguments(&self, plan: &Plan) -> String {
        self.parameters
            .iter()
            .filter(|&&id| plan.steps[id].kind == Kind::NativeParam)
            .map(|&id| format!("{} %n{id}", plan.steps[id].repr.unwrap().llvm()))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn function_abis(ir: &Program, plan: &Plan) -> Vec<FunctionAbi> {
    let starts =
        ir.0.iter()
            .enumerate()
            .filter_map(|(id, step)| matches!(step.inst, Inst::Function { .. }).then_some(id))
            .collect::<Vec<_>>();
    let mut functions = starts
        .iter()
        .enumerate()
        .map(|(index, &start)| {
            let Inst::Function { result, .. } = &ir.0[start].inst else {
                unreachable!()
            };
            let result = *result;
            let end = starts.get(index + 1).copied().unwrap_or(ir.0.len());
            let parameters = block_params(ir, start + 1);
            let mut native_result = match result {
                Some(Type::Bool) => Some(Repr::Bool),
                Some(Type::Char) => Some(Repr::UnicodeScalar),
                Some(Type::Float) => Some(Repr::Binary64),
                Some(Type::Int) => {
                    let fact = ir.0[start + 1..end]
                        .iter()
                        .enumerate()
                        .filter(|(_, step)| matches!(step.inst, Inst::Return(Some(_))))
                        .fold(facts::Fact::Unreachable, |result, (offset, _)| {
                            result.join(&plan.steps[start + 1 + offset].fact)
                        });
                    integer_repr(&fact)
                }
                _ => None,
            };
            if result == Some(Type::Int)
                && ir.0.iter().enumerate().any(|(id, step)| {
                    matches!(&step.inst, Inst::Call { function, .. } if *function == index)
                        && (plan.steps[id].kind != Kind::NativeCall
                            || plan.steps[id].repr != native_result)
                })
            {
                native_result = None;
            }
            let native_only = parameters
                .iter()
                .all(|&id| plan.steps[id].kind == Kind::NativeParam)
                && (result.is_none() || native_result.is_some())
                && ir.0[start + 1..end]
                    .iter()
                    .enumerate()
                    .all(|(offset, step)| {
                        let kind = plan.steps[start + 1 + offset].kind;
                        match &step.inst {
                            Inst::Block
                            | Inst::Jump(_)
                            | Inst::Branch(..)
                            | Inst::Return(_)
                            | Inst::Exit => true,
                            Inst::Param => kind == Kind::NativeParam,
                            Inst::Const(_) => kind == Kind::NativeConst,
                            Inst::Apply(..) => kind == Kind::NativeApply,
                            Inst::Call { .. } => step.ty.is_none() || kind == Kind::NativeCall,
                            _ => false,
                        }
                    });
            FunctionAbi {
                parameters,
                result,
                native_result,
                native_only,
            }
        })
        .collect::<Vec<_>>();
    // A native-only function may call another native-only function, including
    // a mutually recursive one. Remove any caller that reaches a generic
    // callee until the call graph reaches its greatest fixed point.
    loop {
        let mut changed = false;
        for (index, &start) in starts.iter().enumerate() {
            if !functions[index].native_only {
                continue;
            }
            let end = starts.get(index + 1).copied().unwrap_or(ir.0.len());
            if ir.0[start + 1..end].iter().any(|step| {
                matches!(&step.inst, Inst::Call { function, .. } if !functions[*function].native_only)
            }) {
                functions[index].native_only = false;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    functions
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
    lower_with_seed(ir, None, None, false)
}

/// Inspect the verified representation and effect plan without invoking LLVM.
pub fn lowered_ir(ir: &Program) -> Result<String, String> {
    let plan = Plan::build(ir)?;
    Ok(plan.dump(ir))
}

fn optimized_ir(ir: &Program) -> Result<String, String> {
    let plan = Plan::build(ir)?;
    let rewrites = Rewrites::build(ir, &plan)?;
    let mut dump = plan.dump(ir);
    dump.push_str("; Verified native scalar rewrites (register order is unchanged)\n");
    for (id, action) in rewrites.0.iter().enumerate() {
        if *action != Rewrite::Keep {
            writeln!(dump, "%{id}: {action:?}").unwrap();
        }
    }
    Ok(dump)
}

fn native_constant(
    body: &mut String,
    header: &mut String,
    id: usize,
    value: &Value,
    repr: Repr,
    enum_tags: &BTreeMap<(usize, String), u32>,
) {
    match value {
        Value::Bool(value) => writeln!(body, "  %n{id} = or i1 false, {value}").unwrap(),
        Value::Char(value) => {
            writeln!(body, "  %n{id} = add i32 0, {}", u32::from(*value)).unwrap()
        }
        Value::Float(value) => writeln!(
            body,
            "  %n{id} = bitcast i64 {} to double",
            value.get().to_bits()
        )
        .unwrap(),
        Value::Int(value) => {
            writeln!(body, "  %n{id} = add {} 0, {value}", repr.llvm()).unwrap();
        }
        Value::Enum(owner, variant) => {
            global_bytes(header, "lit", id, variant.as_bytes());
            writeln!(
                body,
                "  %n{id} = add i32 0, {}",
                enum_tags[&(*owner, variant.to_string())]
            )
            .unwrap();
        }
        _ => unreachable!("verified native constant"),
    }
}

/// Every supported native integer, including u64::MAX, fits as a signed
/// i128. Promote before arithmetic so LLVM never observes narrow overflow.
fn wide_int(body: &mut String, plan: &Plan, reg: usize, label: &str) -> String {
    let Repr::NativeInt { signed, bits } = plan.steps[reg].repr.unwrap() else {
        unreachable!("verified native integer operand")
    };
    let name = format!("%wide{label}");
    let extension = if signed { "sext" } else { "zext" };
    writeln!(body, "  {name} = {extension} i{bits} %n{reg} to i128").unwrap();
    name
}

fn integer_op_width(plan: &Plan, id: usize, op: Op, args: &[usize]) -> (u8, bool) {
    let mut facts = args
        .iter()
        .map(|&reg| plan.steps[reg].fact.as_int().expect("native integer fact"))
        .collect::<Vec<_>>();
    if matches!(
        op,
        Op::Neg | Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem
    ) {
        facts.push(plan.steps[id].fact.as_int().expect("native result fact"));
    }
    for bits in [8, 16, 32, 64] {
        if facts.iter().all(|fact| fact.fits_signed(bits)) {
            if matches!(op, Op::Div | Op::Rem) {
                let minimum = kakoi_core::BigInt::from(-(1_i128 << (bits - 1)));
                let minus_one = kakoi_core::BigInt::from(-1);
                let numerator = facts[0];
                let divisor = facts[1];
                if numerator.lower.as_ref().is_some_and(|lo| lo <= &minimum)
                    && numerator.upper.as_ref().is_some_and(|hi| hi >= &minimum)
                    && divisor.lower.as_ref().is_some_and(|lo| lo <= &minus_one)
                    && divisor.upper.as_ref().is_some_and(|hi| hi >= &minus_one)
                {
                    return (if bits == 64 { 128 } else { bits * 2 }, true);
                }
            }
            return (bits, true);
        }
        if facts.iter().all(|fact| fact.fits_unsigned(bits)) {
            return (bits, false);
        }
    }
    // Any pair of supported native integers and a native result fits signed
    // i128 except a u64*u64 product exceeding i128, which cannot have a
    // proven <=64-bit result and is therefore never a NativeApply.
    (128, true)
}

fn promote_int(body: &mut String, plan: &Plan, reg: usize, bits: u8, label: &str) -> String {
    let Repr::NativeInt {
        signed,
        bits: source_bits,
    } = plan.steps[reg].repr.unwrap()
    else {
        unreachable!("verified native integer operand")
    };
    if source_bits == bits {
        return format!("%n{reg}");
    }
    let name = format!("%promote{label}");
    let instruction = if source_bits < bits {
        if signed { "sext" } else { "zext" }
    } else {
        "trunc"
    };
    writeln!(
        body,
        "  {name} = {instruction} i{source_bits} %n{reg} to i{bits}"
    )
    .unwrap();
    name
}

fn native_apply(body: &mut String, ir: &Program, plan: &Plan, id: usize, op: Op, args: &[usize]) {
    let repr = plan.steps[id].repr.unwrap();
    if matches!(op, Op::Wrap | Op::Clamp | Op::Bounce) {
        // Every operand is at most 64 bits. Even the largest inclusive width
        // and reflected period therefore fit safely in a signed i128.
        let n = wide_int(body, plan, args[0], &format!("{id}n"));
        let lo = wide_int(body, plan, args[1], &format!("{id}lo"));
        let hi = wide_int(body, plan, args[2], &format!("{id}hi"));
        let fact = plan.steps[args[0]].fact.as_int().unwrap();
        let lower = plan.steps[args[1]]
            .fact
            .as_int()
            .and_then(|x| x.singleton());
        let upper = plan.steps[args[2]]
            .fact
            .as_int()
            .and_then(|x| x.singleton());
        let admitted = fact
            .lower
            .as_ref()
            .zip(fact.upper.as_ref())
            .zip(lower.zip(upper))
            .is_some_and(|((a, b), (lo, hi))| a >= lo && b <= hi);
        let value = if admitted {
            n
        } else if op == Op::Clamp {
            writeln!(body, "  %below{id} = icmp slt i128 {n}, {lo}\n  %above{id} = icmp sgt i128 {n}, {hi}\n  %clamp_low{id} = select i1 %below{id}, i128 {lo}, i128 {n}\n  %correct{id} = select i1 %above{id}, i128 {hi}, i128 %clamp_low{id}").unwrap();
            format!("%correct{id}")
        } else {
            writeln!(body, "  %span{id} = sub i128 {hi}, {lo}").unwrap();
            if op == Op::Wrap {
                writeln!(body, "  %period{id} = add i128 %span{id}, 1").unwrap();
            } else {
                writeln!(body, "  %singleton{id} = icmp eq i128 %span{id}, 0\n  %double{id} = mul i128 %span{id}, 2\n  %period{id} = select i1 %singleton{id}, i128 1, i128 %double{id}").unwrap();
            }
            writeln!(body, "  %offset{id} = sub i128 {n}, {lo}\n  %rem{id} = srem i128 %offset{id}, %period{id}\n  %negative{id} = icmp slt i128 %rem{id}, 0\n  %shift{id} = add i128 %rem{id}, %period{id}\n  %positive{id} = select i1 %negative{id}, i128 %shift{id}, i128 %rem{id}").unwrap();
            if op == Op::Bounce {
                writeln!(body, "  %back{id} = sub i128 %period{id}, %positive{id}\n  %reflect{id} = icmp slt i128 %positive{id}, %back{id}\n  %distance{id} = select i1 %reflect{id}, i128 %positive{id}, i128 %back{id}\n  %correct{id} = add i128 {lo}, %distance{id}").unwrap();
            } else {
                writeln!(body, "  %correct{id} = add i128 {lo}, %positive{id}").unwrap();
            }
            format!("%correct{id}")
        };
        writeln!(body, "  %n{id} = trunc i128 {value} to {}", repr.llvm()).unwrap();
        return;
    }
    let a = format!("%n{}", args[0]);
    let b = args.get(1).map(|r| format!("%n{r}"));
    let result = format!("%n{id}");
    use Op::*;
    if ir.0[args[0]].ty == Some(Type::Int) {
        let (bits, signed) = integer_op_width(plan, id, op, args);
        let lhs = promote_int(body, plan, args[0], bits, &format!("{id}a"));
        let rhs = args
            .get(1)
            .map(|reg| promote_int(body, plan, *reg, bits, &format!("{id}b")));
        match op {
            Eq | Ne | Lt | Le | Gt | Ge => {
                let predicate = match op {
                    Eq => "eq",
                    Ne => "ne",
                    Lt => {
                        if signed {
                            "slt"
                        } else {
                            "ult"
                        }
                    }
                    Le => {
                        if signed {
                            "sle"
                        } else {
                            "ule"
                        }
                    }
                    Gt => {
                        if signed {
                            "sgt"
                        } else {
                            "ugt"
                        }
                    }
                    _ => {
                        if signed {
                            "sge"
                        } else {
                            "uge"
                        }
                    }
                };
                writeln!(
                    body,
                    "  {result} = icmp {predicate} i{bits} {lhs}, {}",
                    rhs.unwrap()
                )
                .unwrap();
            }
            Neg | Add | Sub | Mul | Div | Rem => {
                if matches!(op, Div | Rem) {
                    let divisor = rhs.as_ref().unwrap();
                    writeln!(body, "  %zero{id} = icmp eq i{bits} {divisor}, 0").unwrap();
                    writeln!(
                        body,
                        "  br i1 %zero{id}, label %divzero{id}, label %nonzero{id}"
                    )
                    .unwrap();
                    writeln!(body, "divzero{id}:").unwrap();
                    body.push_str("  call void @koi_v1_zero_divisor()\n  unreachable\n");
                    writeln!(body, "nonzero{id}:").unwrap();
                }
                let (instruction, lhs, rhs) = match op {
                    Neg => ("sub", "0".to_owned(), lhs),
                    Add => ("add", lhs, rhs.unwrap()),
                    Sub => ("sub", lhs, rhs.unwrap()),
                    Mul => ("mul", lhs, rhs.unwrap()),
                    Div => (if signed { "sdiv" } else { "udiv" }, lhs, rhs.unwrap()),
                    Rem => (if signed { "srem" } else { "urem" }, lhs, rhs.unwrap()),
                    _ => unreachable!(),
                };
                writeln!(body, "  %exact{id} = {instruction} i{bits} {lhs}, {rhs}").unwrap();
                let Repr::NativeInt {
                    bits: result_bits, ..
                } = repr
                else {
                    unreachable!("verified native integer result")
                };
                if result_bits < bits {
                    writeln!(
                        body,
                        "  {result} = trunc i{bits} %exact{id} to i{result_bits}"
                    )
                    .unwrap();
                } else {
                    writeln!(body, "  {result} = add i{bits} 0, %exact{id}").unwrap();
                }
            }
            _ => unreachable!("verified native integer operation"),
        }
        return;
    }
    match op {
        Not => writeln!(body, "  {result} = xor i1 {a}, true").unwrap(),
        Both | Either => writeln!(
            body,
            "  {result} = {} i1 {a}, {}",
            if op == Both { "and" } else { "or" },
            b.unwrap()
        )
        .unwrap(),
        Neg => writeln!(body, "  {result} = fneg double {a}").unwrap(),
        Add | Sub | Mul | Div => {
            let instruction = match op {
                Add => "fadd",
                Sub => "fsub",
                Mul => "fmul",
                _ => "fdiv",
            };
            writeln!(
                body,
                "  {result} = {instruction} double {a}, {}",
                b.unwrap()
            )
            .unwrap();
        }
        Choose => writeln!(
            body,
            "  {result} = select i1 {a}, {} %n{}, {} %n{}",
            repr.llvm(),
            args[1],
            repr.llvm(),
            args[2]
        )
        .unwrap(),
        Eq | Ne | Lt | Le | Gt | Ge => {
            let operand = plan.steps[args[0]].repr.unwrap();
            if operand == Repr::Binary64 {
                let predicate = match op {
                    Eq => "oeq",
                    Ne => "une",
                    Lt => "olt",
                    Le => "ole",
                    Gt => "ogt",
                    _ => "oge",
                };
                writeln!(
                    body,
                    "  {result} = fcmp {predicate} double {a}, {}",
                    b.unwrap()
                )
                .unwrap();
            } else {
                let predicate = match op {
                    Eq => "eq",
                    Ne => "ne",
                    Lt => "ult",
                    Le => "ule",
                    Gt => "ugt",
                    _ => "uge",
                };
                writeln!(
                    body,
                    "  {result} = icmp {predicate} {} {a}, {}",
                    operand.llvm(),
                    b.unwrap()
                )
                .unwrap();
            }
        }
        _ => unreachable!("verified native operation"),
    }
    let _ = ir;
}

fn unbox_runtime_scalar(body: &mut String, plan: &Plan, id: usize) {
    if plan.steps[id].kind != Kind::Runtime {
        return;
    }
    match plan.steps[id].repr {
        Some(Repr::Bool) => {
            writeln!(
                body,
                "  %byte{id} = call zeroext i8 @koi_v1_condition(i64 %r{id})"
            )
            .unwrap();
            writeln!(body, "  %n{id} = trunc i8 %byte{id} to i1").unwrap();
        }
        Some(Repr::UnicodeScalar) => {
            writeln!(body, "  %n{id} = call i32 @koi_v1_char_scalar(i64 %r{id})").unwrap()
        }
        Some(Repr::Binary64) => {
            writeln!(
                body,
                "  %bits{id} = call i64 @koi_v1_float_bits(i64 %r{id})"
            )
            .unwrap();
            writeln!(body, "  %n{id} = bitcast i64 %bits{id} to double").unwrap();
        }
        Some(Repr::NativeInt { signed, bits }) => {
            let conversion = if signed { "i64" } else { "u64" };
            writeln!(
                body,
                "  %raw{id} = call i64 @koi_v1_int_{conversion}(i64 %r{id})"
            )
            .unwrap();
            if bits < 64 {
                writeln!(body, "  %n{id} = trunc i64 %raw{id} to i{bits}").unwrap();
            } else {
                writeln!(body, "  %n{id} = add i64 0, %raw{id}").unwrap();
            }
        }
        _ => {}
    }
}

fn lower_with_seed(
    ir: &Program,
    seed: Option<u64>,
    trace_id: Option<u64>,
    optimize: bool,
) -> Result<String, String> {
    let plan = Plan::build(ir)?;
    let rewrites = optimize.then(|| Rewrites::build(ir, &plan)).transpose()?;
    let trace_id = trace_id
        .unwrap_or_else(|| kakoi_core::sampling::trace_fingerprint(ir.to_string().as_bytes()));
    let functions = function_abis(ir, &plan);
    let variants =
        ir.0.iter()
            .filter_map(|step| match &step.inst {
                Inst::Const(Value::Enum(owner, variant)) => Some((*owner, variant.to_string())),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
    let enum_tags = variants
        .into_iter()
        .enumerate()
        .map(|(tag, key)| {
            Ok((
                key,
                u32::try_from(tag).map_err(|_| "too many enum variants for native tags")?,
            ))
        })
        .collect::<Result<BTreeMap<_, _>, String>>()?;
    let module = ir.has_functions();
    let target = Target::host()?;
    let mut header = format!(
        "target datalayout = \"{}\"\n\
        target triple = \"{}\"\n\
        declare void @koi_v1_init()\n\
        declare void @koi_v1_trace_program(i64)\n\
        declare void @koi_v1_predicate_scope(i64)\n\
        declare i64 @koi_v1_literal(ptr, i64, i8 zeroext)\n\
        declare void @koi_v1_print(i64, i8 zeroext)\n\
        declare void @koi_v1_line()\n\
        declare void @koi_v1_finish()\n\
        declare i64 @koi_v1_bool(i8 zeroext)\n\
        declare i64 @koi_v1_i64(i64)\n\
        declare i64 @koi_v1_u64(i64)\n\
        declare i64 @koi_v1_int_i64(i64)\n\
        declare i64 @koi_v1_int_u64(i64)\n\
        declare zeroext i8 @koi_v1_condition(i64)\n\
        declare i64 @koi_v1_char(i32)\n\
        declare i32 @koi_v1_char_scalar(i64)\n\
        declare i64 @koi_v1_float(i64)\n\
        declare i64 @koi_v1_float_bits(i64)\n\
        declare i64 @koi_v1_enum(i64, ptr, i64)\n",
        target.layout, target.triple
    );
    header.push_str("declare void @koi_v1_zero_divisor()\n");
    let mut body = if module {
        header.push_str("declare void @koi_v1_call_enter()\ndeclare i64 @koi_v1_call_leave(i64, i8 zeroext)\ndeclare void @koi_v1_depth_enter()\ndeclare void @koi_v1_depth_leave()\ndeclare void @koi_v1_trap()\n");
        String::new()
    } else {
        String::from("\ndefine i32 @main() {\nentry:\n  call void @koi_v1_init()\n")
    };
    if !module {
        writeln!(
            body,
            "  call void @koi_v1_predicate_scope(i64 {})",
            ir.0.len()
        )
        .unwrap();
    }
    if seed.is_some() {
        header.push_str("declare void @koi_v1_seed(i64)\n");
    }
    if let Some(seed) = seed.filter(|_| !module) {
        writeln!(body, "  call void @koi_v1_seed(i64 {seed})").unwrap();
    }
    if !module {
        writeln!(body, "  call void @koi_v1_trace_program(i64 {trace_id})").unwrap();
    }
    if ir.has_blocks() {
        header.push_str("declare void @koi_v1_stage(i64)\ndeclare void @koi_v1_enter()\n");
        if !module {
            body.push_str("  br label %bb0\n");
        }
    }
    let mut param = 0;
    let phis = incoming_phis(ir, &plan);
    let mut declared = BTreeSet::new();
    // KIR operands are SSA registers. A source aggregate may be consumed only
    // after its final verified use, including edge and return operands.
    let mut last_use = vec![None; ir.0.len()];
    for (user, step) in plan.steps.iter().enumerate() {
        for operand in &step.uses {
            last_use[operand.reg] = Some(user);
        }
    }
    let globals = ir.draw_globals();
    let mut populations = BTreeMap::new();
    let mut function_index = 0;
    let mut main_index = None;
    let mut current_function = None;
    for (id, step) in ir.0.iter().enumerate() {
        writeln!(body, "  ; bytes {}..{}", step.span.0, step.span.1).unwrap();
        if let Some(action) = rewrites.as_ref().map(|rewrites| &rewrites.0[id]) {
            match action {
                Rewrite::Constant(value) => {
                    native_constant(
                        &mut body,
                        &mut header,
                        id,
                        value,
                        plan.steps[id].repr.unwrap(),
                        &enum_tags,
                    );
                    continue;
                }
                Rewrite::Reuse(previous) => {
                    let ty = plan.steps[id].repr.unwrap().llvm();
                    writeln!(
                        body,
                        "  %n{id} = select i1 true, {ty} %n{previous}, {ty} %n{previous}"
                    )
                    .unwrap();
                    continue;
                }
                Rewrite::Hoist { .. } => continue,
                Rewrite::Dead => continue,
                Rewrite::Keep => {}
            }
        }
        if plan.steps[id].kind == Kind::NativeConst {
            let Inst::Const(value) = &step.inst else {
                unreachable!()
            };
            native_constant(
                &mut body,
                &mut header,
                id,
                value,
                plan.steps[id].repr.unwrap(),
                &enum_tags,
            );
            continue;
        }
        if plan.steps[id].kind == Kind::NativeApply {
            let Inst::Apply(op, args) = &step.inst else {
                unreachable!()
            };
            native_apply(&mut body, ir, &plan, id, *op, args);
            continue;
        }
        match &step.inst {
            Inst::Function { name, .. } => {
                if function_index > 0 {
                    body.push_str("}\n");
                }
                if name == "main" {
                    main_index = Some(function_index);
                }
                current_function = Some(function_index);
                let abi = &functions[function_index];
                writeln!(
                    body,
                    "define internal {} @kakoi_fn{function_index}({}) {{\nentry:\n  br label %bb{}",
                    abi.llvm_result(),
                    abi.typed_arguments(&plan),
                    id + 1
                )
                .unwrap();
                function_index += 1;
            }
            Inst::Block => {
                param = 0;
                writeln!(body, "bb{id}:").unwrap();
                let is_entry = id > 0 && matches!(ir.0[id - 1].inst, Inst::Function { .. });
                for parameter in block_params(ir, id) {
                    if is_entry {
                        continue;
                    }
                    if plan.steps[parameter].kind == Kind::NativeParam {
                        let incoming = phis[&parameter]
                            .iter()
                            .map(|(value, predecessor)| format!("[ {value}, %{predecessor} ]"))
                            .collect::<Vec<_>>()
                            .join(", ");
                        writeln!(
                            body,
                            "  %n{parameter} = phi {} {incoming}",
                            plan.steps[parameter].repr.unwrap().llvm()
                        )
                        .unwrap();
                    }
                }
            }
            Inst::Param => {
                if plan.steps[id].kind != Kind::NativeParam {
                    // Only boxed parameters occupy positions in the recycled
                    // arena. Native parameters are LLVM phi values above.
                    writeln!(body, "  %r{id} = add i64 0, {param}").unwrap();
                    param += 1;
                }
            }
            Inst::Jump(edge) => {
                writeln!(body, "  br label %jump{id}\njump{id}:").unwrap();
                if let Some(rewrites) = &rewrites {
                    for (hoisted, action) in rewrites.0.iter().enumerate() {
                        let Rewrite::Hoist { before, args } = action else {
                            continue;
                        };
                        if *before == id {
                            let Inst::Apply(op, _) = &ir.0[hoisted].inst else {
                                unreachable!()
                            };
                            native_apply(&mut body, ir, &plan, hoisted, *op, args);
                        }
                    }
                }
                transfer(
                    &mut body,
                    ir,
                    &plan,
                    edge,
                    &format!("jump{id}"),
                    current_function.is_none_or(|index| !functions[index].native_only),
                );
            }
            Inst::Branch(cond, yes, no) => {
                if plan.steps[*cond].repr == Some(Repr::Bool) {
                    writeln!(body, "  %test{id} = or i1 false, %n{cond}").unwrap();
                } else {
                    writeln!(
                        body,
                        "  %flag{id} = call zeroext i8 @koi_v1_condition(i64 %r{cond})"
                    )
                    .unwrap();
                    writeln!(body, "  %test{id} = icmp ne i8 %flag{id}, 0").unwrap();
                }
                writeln!(body, "  br i1 %test{id}, label %yes{id}, label %no{id}").unwrap();
                // Distinct edge blocks also handle two different transfers
                // from the same branch into the very same join.
                writeln!(body, "yes{id}:").unwrap();
                let recycle = current_function.is_none_or(|index| !functions[index].native_only);
                transfer(&mut body, ir, &plan, yes, &format!("yes{id}"), recycle);
                writeln!(body, "no{id}:").unwrap();
                transfer(&mut body, ir, &plan, no, &format!("no{id}"), recycle);
            }
            Inst::Exit if module => {
                if functions[current_function.unwrap()].native_only {
                    body.push_str("  call void @koi_v1_depth_leave()\n");
                } else {
                    body.push_str("  call i64 @koi_v1_call_leave(i64 0, i8 zeroext 0)\n");
                }
                body.push_str("  ret void\n");
            }
            Inst::Exit => body.push_str(FINISH),
            Inst::Call { function, args } => {
                let callee = &functions[*function];
                let mut typed = Vec::new();
                for (index, (reg, parameter)) in args.iter().zip(&callee.parameters).enumerate() {
                    if plan.steps[*parameter].kind == Kind::NativeParam {
                        let target = plan.steps[*parameter].repr.unwrap();
                        let value = native_value(
                            &mut body,
                            &plan,
                            *reg,
                            target,
                            &format!("%call{id}_{index}"),
                        );
                        typed.push(format!("{} {value}", target.llvm()));
                    } else {
                        let value = handle(&mut body, ir, &plan, *reg, &format!("c{id}_{index}"));
                        writeln!(body, "  call void @koi_v1_stage(i64 {value})").unwrap();
                    }
                }
                if callee.native_only {
                    body.push_str("  call void @koi_v1_depth_enter()\n");
                } else {
                    body.push_str("  call void @koi_v1_call_enter()\n");
                }
                let operands = typed.join(", ");
                if step.ty.is_none() {
                    writeln!(body, "  call void @kakoi_fn{function}({operands})").unwrap();
                } else if plan.steps[id].kind == Kind::NativeCall {
                    writeln!(
                        body,
                        "  %n{id} = call {} @kakoi_fn{function}({operands})",
                        callee.llvm_result()
                    )
                    .unwrap();
                } else {
                    writeln!(body, "  %r{id} = call i64 @kakoi_fn{function}({operands})").unwrap();
                }
            }
            Inst::Return(value) => {
                let abi = &functions[current_function.unwrap()];
                let native_return = abi.native_result.map(|repr| {
                    native_value(&mut body, &plan, value.unwrap(), repr, &format!("%ret{id}"))
                });
                if abi.native_only {
                    body.push_str("  call void @koi_v1_depth_leave()\n");
                } else if abi.native_result.is_some() {
                    body.push_str("  call i64 @koi_v1_call_leave(i64 0, i8 zeroext 0)\n");
                }
                if let Some(repr) = abi.native_result {
                    writeln!(body, "  ret {} {}", repr.llvm(), native_return.unwrap()).unwrap();
                } else if abi.result.is_some() {
                    let reg = handle(&mut body, ir, &plan, value.unwrap(), &format!("ret{id}"));
                    writeln!(body, "  %rv{id} = call i64 @koi_v1_call_leave(i64 {reg}, i8 zeroext 1)\n  ret i64 %rv{id}").unwrap();
                } else {
                    if !abi.native_only {
                        body.push_str("  call i64 @koi_v1_call_leave(i64 0, i8 zeroext 0)\n");
                    }
                    body.push_str("  ret void\n");
                }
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
                for (index, reg) in elements.iter().enumerate() {
                    let value = handle(&mut body, ir, &plan, *reg, &format!("a{id}_{index}"));
                    writeln!(body, "  call void @koi_v1_stage(i64 {value})").unwrap();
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
                let reusable = fields.iter().find_map(|&field| {
                    let Inst::Field { record, .. } = &ir.0[field].inst else {
                        return None;
                    };
                    (ir.0[*record].ty == Some(Type::Record(*owner))
                        && last_use[*record].is_some_and(|last| last < id))
                    .then_some(*record)
                });
                if declared.insert("record") {
                    header.push_str("declare i64 @koi_v1_record(i64, i64)\n");
                    if !ir.has_blocks() && declared.insert("stage") {
                        header.push_str("declare void @koi_v1_stage(i64)\n");
                    }
                }
                if reusable.is_some() && declared.insert("record_update_take") {
                    header.push_str("declare i64 @koi_v1_record_update_take(i64, i64, i64)\n");
                }
                for (index, reg) in fields.iter().enumerate() {
                    let value = handle(&mut body, ir, &plan, *reg, &format!("f{id}_{index}"));
                    writeln!(body, "  call void @koi_v1_stage(i64 {value})").unwrap();
                }
                if let Some(old) = reusable {
                    writeln!(body, "  %r{id} = call i64 @koi_v1_record_update_take(i64 {owner}, i64 %r{old}, i64 {})", fields.len()).unwrap();
                } else {
                    writeln!(
                        body,
                        "  %r{id} = call i64 @koi_v1_record(i64 {owner}, i64 {})",
                        fields.len()
                    )
                    .unwrap();
                }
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
                let name = if *op == Op::ArraySet && last_use[args[0]] == Some(id) {
                    "array_set_take"
                } else {
                    symbol(*op)
                };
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
                    .enumerate()
                    .map(|(index, reg)| {
                        let value = handle(&mut body, ir, &plan, *reg, &format!("op{id}_{index}"));
                        format!("i64 {value}")
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                writeln!(body, "  %r{id} = call i64 @koi_v1_{name}({operands})").unwrap();
            }
            Inst::Print(args) => {
                for (i, arg) in args.iter().enumerate() {
                    let value = handle(&mut body, ir, &plan, *arg, &format!("p{id}_{i}"));
                    writeln!(
                        body,
                        "  call void @koi_v1_print(i64 {value}, i8 zeroext {})",
                        u8::from(i > 0)
                    )
                    .unwrap();
                }
                body.push_str("  call void @koi_v1_line()\n")
            }
        }
        unbox_runtime_scalar(&mut body, &plan, id);
    }
    if module {
        body.push_str("}\n\ndefine i32 @main() {\nentry:\n  call void @koi_v1_init()\n");
        writeln!(
            body,
            "  call void @koi_v1_predicate_scope(i64 {})",
            ir.0.len()
        )
        .unwrap();
        if let Some(seed) = seed {
            writeln!(body, "  call void @koi_v1_seed(i64 {seed})").unwrap();
        }
        writeln!(body, "  call void @koi_v1_trace_program(i64 {trace_id})").unwrap();
        let main = main_index.unwrap();
        if functions[main].native_only {
            body.push_str("  call void @koi_v1_depth_enter()\n");
        } else {
            body.push_str("  call void @koi_v1_call_enter()\n");
        }
        writeln!(body, "  call void @kakoi_fn{main}()").unwrap();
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
    Lowered,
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
    emit_artifact(ir, kind, dir, optimization, None, None)
}

pub fn emit_with_trace(
    ir: &Program,
    kind: Emit,
    dir: &Path,
    optimization: Optimization,
    trace_id: u64,
) -> Result<PathBuf, String> {
    emit_artifact(ir, kind, dir, optimization, None, Some(trace_id))
}

/// Only the temporary executable used by `run` can carry a replay seed.
/// The call is in the entry block, before any loop or draw.
pub fn emit_for_run(
    ir: &Program,
    dir: &Path,
    optimization: Optimization,
    seed: Option<u64>,
) -> Result<PathBuf, String> {
    emit_artifact(ir, Emit::Exe, dir, optimization, seed, None)
}

pub fn emit_for_run_traced(
    ir: &Program,
    dir: &Path,
    optimization: Optimization,
    seed: Option<u64>,
    trace_id: u64,
) -> Result<PathBuf, String> {
    emit_artifact(ir, Emit::Exe, dir, optimization, seed, Some(trace_id))
}

fn emit_artifact(
    ir: &Program,
    kind: Emit,
    dir: &Path,
    optimization: Optimization,
    seed: Option<u64>,
    trace_id: Option<u64>,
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
    if kind == Emit::Lowered {
        let dump = if optimization == Optimization::O0 {
            lowered_ir(ir)?
        } else {
            optimized_ir(ir)?
        };
        fs::write(&result, dump).map_err(|e| e.to_string())?;
        return Ok(result);
    }
    // lower verifies the entire KIR before creating even the first file.
    let raw = dir.join("input.ll");
    fs::write(
        &raw,
        lower_with_seed(ir, seed, trace_id, optimization != Optimization::O0)?,
    )
    .map_err(|e| e.to_string())?;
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

#[cfg(test)]
mod aggregate_rewrite_tests {
    use super::*;
    use kakoi_core::{
        Span,
        ir::{ArrayType, Step},
        sampling::Population,
    };

    fn step(inst: Inst, ty: Option<Type>) -> Step {
        Step {
            span: Span(0, 1),
            inst,
            ty,
        }
    }

    #[test]
    fn final_array_use_consumes_only_when_no_alias_is_read_later() {
        let array = || {
            vec![
                step(Inst::Const(Value::Int(0.into())), Some(Type::Int)),
                step(Inst::Const(Value::Int(7.into())), Some(Type::Int)),
                step(
                    Inst::Array {
                        ty: ArrayType::of(Type::Int),
                        elements: vec![1],
                    },
                    Some(Type::Array(ArrayType::of(Type::Int))),
                ),
                step(
                    Inst::Apply(Op::ArraySet, vec![2, 0, 1]),
                    Some(Type::Array(ArrayType::of(Type::Int))),
                ),
            ]
        };
        let mut final_use = array();
        final_use.push(step(Inst::Print(vec![3]), None));
        let text = lower_with_seed(&Program(final_use), None, None, false).unwrap();
        assert!(text.contains("call i64 @koi_v1_array_set_take("));
        let mut alias = array();
        alias.push(step(Inst::Print(vec![2, 3]), None));
        let text = lower_with_seed(&Program(alias), None, None, false).unwrap();
        assert!(text.contains("call i64 @koi_v1_array_set("));
        assert!(!text.contains("call i64 @koi_v1_array_set_take("));
    }

    #[test]
    fn dead_record_payload_is_reused_after_its_field_reads() {
        let source = b"type Pair is struct{x:int;y:bool;};fn main(){let mut p:Pair={x:1,y:true};p.x=3;print(p);}";
        let ir = kakoi_core::check_all(source).unwrap();
        let text = lower_with_seed(&ir, None, None, false).unwrap();
        assert!(text.contains("call i64 @koi_v1_record_update_take("));
    }

    #[test]
    fn optimized_scalar_code_reuses_pure_work_and_keeps_draw() {
        let ir = Program(vec![
            step(Inst::Draw(Population::Bool), Some(Type::Bool)),
            step(Inst::Apply(Op::Not, vec![0]), Some(Type::Bool)),
            step(Inst::Apply(Op::Not, vec![0]), Some(Type::Bool)),
            step(Inst::Print(vec![2]), None),
        ]);
        let text = lower_with_seed(&ir, None, None, true).unwrap();
        assert_eq!(text.matches("call i64 @koi_v1_draw(").count(), 1);
        assert!(text.contains("%n2 = select i1 true, i1 %n1, i1 %n1"));
    }
}
