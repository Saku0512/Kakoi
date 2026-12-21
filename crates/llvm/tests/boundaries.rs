use kakoi_core::{
    Span,
    ir::{Inst, Op, Program, Step, Type, Value},
};
use kakoi_llvm::{Emit, emit, lower};
use std::{env, fs};

fn int(n: i32) -> Step {
    Step {
        span: Span(0, 1),
        ty: Some(Type::Int),
        inst: Inst::Const(Value::Int(n.into())),
    }
}

fn apply(op: Op, regs: &[usize]) -> Step {
    Step {
        span: Span(0, 1),
        ty: Some(Type::Int),
        inst: Inst::Apply(op, regs.to_vec()),
    }
}

fn print(regs: &[usize]) -> Step {
    Step {
        span: Span(0, 1),
        ty: None,
        inst: Inst::Print(regs.to_vec()),
    }
}

#[test]
fn malformed_ir_cannot_write_a_prefix_or_create_any_artifact() {
    let dir = env::temp_dir().join(format!("kakoi-invalid-ir-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    // Every case begins with an observable print. Its result is register 2.
    let prefix = || vec![int(1), int(0), print(&[0])];
    let bad = [
        Step {
            span: Span(9, 3),
            ..int(2)
        },
        Step {
            span: Span(1, 1),
            ..int(2)
        },
        Step {
            span: Span(1, usize::MAX),
            ..int(2)
        },
        Step { ty: None, ..int(2) },
        Step {
            ty: Some(Type::Bool),
            ..int(2)
        },
        Step {
            ty: Some(Type::Int),
            ..print(&[])
        },
        Step {
            ty: None,
            ..apply(Op::Neg, &[0])
        },
        apply(Op::Eq, &[1, 1]),
        apply(Op::Not, &[1]),
        apply(Op::Neg, &[]),
        apply(Op::Mul, &[0]),
        apply(Op::Sub, &[1, 1, 1]),
        apply(Op::Add, &[0, 2]),
        apply(Op::Div, &[3, 0]),
        apply(Op::Wrap, &[0, 0]),
        apply(Op::Wrap, &[1, 0, 0, 1]),
        apply(Op::Wrap, &[0, 0, 1]),
        print(&[2]),
        print(&[3]),
        print(&[4]),
        print(&[usize::MAX]),
    ];
    let mut cases: Vec<_> = bad
        .into_iter()
        .map(|step| {
            let mut v = prefix();
            v.push(step);
            Program(v)
        })
        .collect();
    for args in [[0, 3, 0], [0, 1, 3]] {
        let mut v = prefix();
        v.extend([apply(Op::Add, &[1, 1]), apply(Op::Wrap, &args)]);
        cases.push(Program(v));
    }
    for op in [Op::Add, Op::Eq, Op::Lt, Op::Wrap] {
        let mut v = prefix();
        v.push(Step {
            span: Span(0, 1),
            ty: Some(Type::Bool),
            inst: Inst::Const(Value::Bool(true)),
        });
        let args = if op == Op::Wrap {
            vec![3, 1, 0]
        } else {
            vec![3, 0]
        };
        let ty = if matches!(op, Op::Eq | Op::Lt) {
            Type::Bool
        } else {
            Type::Int
        };
        v.push(Step {
            ty: Some(ty),
            ..apply(op, &args)
        });
        cases.push(Program(v));
    }
    for ir in cases {
        assert!(ir.verify().is_err(), "{ir}");
        let mut output = Vec::new();
        assert!(ir.interpret(&mut output).is_err());
        assert!(output.is_empty());
        assert!(lower(&ir).is_err());
        for kind in [Emit::Kir, Emit::Llvm, Emit::Asm, Emit::Obj, Emit::Exe] {
            assert!(emit(&ir, kind, &dir).is_err());
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        }
    }
    fs::remove_dir(dir).unwrap();
}

#[test]
fn structural_validity_does_not_imply_successful_arithmetic() {
    for op in [Op::Div, Op::Rem] {
        let ir = Program(vec![
            int(1),
            int(0),
            print(&[0]),
            apply(op, &[0, 1]),
            print(&[3]),
        ]);
        ir.verify().unwrap();
        lower(&ir).unwrap();
        let mut out = vec![];
        assert_eq!(
            ir.interpret(&mut out).unwrap_err().to_string(),
            "ZeroDivisor"
        );
        assert_eq!(out, b"1\n");
    }
}

#[test]
fn empty_program_reused_registers_and_singletons_are_valid() {
    for (ir, expected) in [
        (Program::default(), ""),
        (
            Program(vec![
                int(-2),
                int(8),
                print(&[]),
                apply(Op::Wrap, &[1, 0, 0]),
                print(&[3, 3, 1]),
            ]),
            "\n-2 -2 8\n",
        ),
    ] {
        ir.verify().unwrap();
        lower(&ir).unwrap();
        let mut out = vec![];
        ir.interpret(&mut out).unwrap();
        assert_eq!(out, expected.as_bytes());
    }
}

#[test]
fn source_boundaries_are_checked_before_detaching_ir() {
    let ir = |span| Program(vec![Step { span, ..int(0) }]);
    ir(Span(0, 3)).verify_source("海").unwrap();
    for span in [Span(0, 2), Span(1, 3), Span(0, 4)] {
        assert!(ir(span).verify_source("海").is_err());
    }
}
