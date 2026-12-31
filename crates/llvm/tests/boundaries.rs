use kakoi_core::{
    Span,
    integer_set::IntegerSet,
    ir::{Inst, Op, Program, Step, Type, Value},
    sampling::Population,
};
use kakoi_llvm::{Emit, Optimization, emit, emit_with, lower, lowered_ir};
use std::{env, fs, io::ErrorKind, path::PathBuf};

struct TestDir(PathBuf);

#[test]
#[ignore = "requires LLVM 19 and a matching KAKOI_RUNTIME"]
fn native_composite_weighted_and_random_draws_match_interpreter() {
    use kakoi_core::{BigInt, sampling::Choices};
    let source = br#"type Letter is char['a'|'b'];
        type Word is string[len:1..2,chars:Letter];
        type Rarity is enum{Normal @weight(70),Rare @weight(25),Legendary @weight(5)};
        type Die is int[1..3]=>random;
        fn main(){let n:int=?int[1..4];let d:Die=n;print(?Word,?Rarity,d,2?Rarity);}"#;
    let ir = kakoi_core::check(source).unwrap();
    let cases: [(&[i32], &[u8]); 2] = [
        (&[0, 5, 95, 0, 99], b"bb Legendary 1 [Normal, Legendary]\n"),
        (
            &[3, 2, 5, 95, 0, 99],
            b"bb Legendary 3 [Normal, Legendary]\n",
        ),
    ];
    for level in [
        Optimization::O0,
        Optimization::O1,
        Optimization::O2,
        Optimization::O3,
    ] {
        let scratch = TestDir::new("native-composite-draws");
        let exe = emit_with(&ir, Emit::Exe, &scratch.0, level).unwrap();
        for (ranks, expected) in cases {
            let mut interpreted = Vec::new();
            ir.interpret_with(
                &mut interpreted,
                &mut Choices::from_ranks(ranks.iter().copied().map(BigInt::from)),
            )
            .unwrap();
            assert_eq!(interpreted, expected, "{level:?}");
            let choices = ranks
                .iter()
                .map(i32::to_string)
                .collect::<Vec<_>>()
                .join(",");
            let actual = std::process::Command::new(&exe)
                .env("KAKOI_TEST_RANKS", choices)
                .output()
                .unwrap();
            assert!(actual.status.success(), "{level:?}: {actual:?}");
            assert_eq!(actual.stdout, expected, "{level:?}");
            assert!(actual.stderr.is_empty());
        }
    }
}

#[test]
#[ignore = "requires LLVM 19 and a matching KAKOI_RUNTIME"]
fn filtered_set_random_corrections_replay_at_every_level() {
    use kakoi_core::{BigInt, sampling::Choices};
    let source = b"type P is int[1..2] where value==1;type U is P|int[3];type R is U=>random;type D is int[1..3]=>random;type E is enum{A @weight(2),B,C};type Alias is E;type Pick is E where value!=base(Alias.A);type Q is E where value!=E.C;type Union is Pick|Q;type Rec is struct{e:Pick;};type RecAlias is Rec;type RecUnion is Rec|RecAlias;fn count()->int{let n:int[2]=Pick::size;return U::size+n+Union::size;}fn safe(b:bool)->int{let mut v:int=0;if(b){v=P::size;}let n:int[0|1]=v;return n;}fn main(){let r:RecUnion=?RecUnion;let guard:U[1..3]=?U;let a:D=2;let n:int[2]=base(a);print(count(),safe(true),n,guard,?U,R(9),?Union,r.e);}";
    let ir = kakoi_core::check(source).unwrap();
    for level in [
        Optimization::O0,
        Optimization::O1,
        Optimization::O2,
        Optimization::O3,
    ] {
        let scratch = TestDir::new("filtered-random-draw");
        let exe = emit_with(&ir, Emit::Exe, &scratch.0, level).unwrap();
        let output = std::process::Command::new(exe)
            .env("KAKOI_TEST_RANKS", "0,1,1,0,0")
            .output()
            .unwrap();
        assert!(output.status.success(), "{level:?}: {output:?}");
        assert_eq!(output.stdout, b"7 1 2 3 3 1 A B\n");
        for seed in [0, 42, u64::MAX] {
            let seeded = TestDir::new("filtered-random-seeded");
            let exe = kakoi_llvm::emit_for_run(&ir, &seeded.0, level, Some(seed)).unwrap();
            let mut expected = Vec::new();
            ir.interpret_with(&mut expected, &mut Choices::from_seed(seed))
                .unwrap();
            let output = std::process::Command::new(exe).output().unwrap();
            assert!(output.status.success(), "{level:?} seed {seed}: {output:?}");
            assert_eq!(output.stdout, expected, "{level:?} seed {seed}");
        }
    }
    let mut out = Vec::new();
    let error = ir
        .interpret_with(&mut out, &mut Choices::from_ranks([BigInt::from(0)]))
        .unwrap_err();
    assert_eq!(error.to_string(), "ChoiceExhausted");
    assert!(out.is_empty());
}

impl TestDir {
    fn new(label: &str) -> Self {
        // PIDs can be reused after an interrupted run. Only clean up a
        // directory this call successfully created.
        let base = env::temp_dir();
        for index in 0_u64.. {
            let path = base.join(format!("kakoi-{label}-{}-{index}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("cannot create {}: {e}", path.display()),
            }
        }
        unreachable!()
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn repeated_temp_names_preserve_existing_contents() {
    let first = TestDir::new("overlap");
    let marker = first.0.join("keep");
    fs::write(&marker, b"prior run").unwrap();
    let other = TestDir::new("overlap");
    assert_ne!(first.0, other.0);
    let path = other.0.clone();
    drop(other);
    assert!(!path.exists());
    assert_eq!(fs::read(marker).unwrap(), b"prior run");
}

#[test]
fn scalar_lowering_is_explicit_and_keeps_kir_canonical() {
    let source = b"type Color is enum{Z,A};fn main(){
        let f:float=1.5+2.0;
        print(f, f<4.0, !false, 'A'<'B', Color.Z>Color.A, Color.Z==Color.Z);
        if(f>1.0){print(true);}else{print(false);}
    }";
    let ir = kakoi_core::check(source).unwrap();
    let before = ir.to_string();
    let plan = lowered_ir(&ir).unwrap();
    let llvm = lower(&ir).unwrap();
    assert!(plan.contains("NativeApply") && plan.contains("Binary64"));
    assert!(plan.contains("Box") && plan.contains("Transition"));
    assert!(llvm.contains("fadd double"));
    assert!(llvm.contains("fcmp olt double"));
    assert!(llvm.contains("icmp ult i32"));
    assert!(llvm.contains("br i1 %test"));
    assert!(!llvm.contains("call i64 @koi_v1_add("));
    assert!(!llvm.contains("call zeroext i8 @koi_v1_condition("));
    assert_eq!(ir.to_string(), before);
    let scratch = TestDir::new("lowered-ir");
    let output = emit(&ir, Emit::Lowered, &scratch.0).unwrap();
    assert_eq!(fs::read_to_string(output).unwrap(), plan);
}

#[test]
fn signed_and_unsigned_literal_proofs_select_only_valid_widths() {
    let ir = kakoi_core::check(b"fn main(){print(1,18446744073709551615,18446744073709551616);}")
        .unwrap();
    let plan = lowered_ir(&ir).unwrap();
    let llvm = lower(&ir).unwrap();
    assert!(plan.contains("NativeInt { signed: true, bits: 8 }"));
    assert!(plan.contains("NativeInt { signed: false, bits: 64 }"));
    assert!(plan.contains("BigInt"));
    assert!(llvm.contains("call i64 @koi_v1_u64("));
    assert!(llvm.contains("call i64 @koi_v1_literal("));
}

#[test]
#[ignore = "requires LLVM 19 and a matching KAKOI_RUNTIME"]
fn flat_boolean_results_link_without_block_only_declarations() {
    let ir = kakoi_core::check(b"fn main(){print(1==1,1!=2,!false);}").unwrap();
    assert!(!ir.has_blocks());
    let llvm = lower(&ir).unwrap();
    assert_eq!(
        llvm.matches("declare zeroext i8 @koi_v1_condition(i64)")
            .count(),
        1
    );
    for level in [
        Optimization::O0,
        Optimization::O1,
        Optimization::O2,
        Optimization::O3,
    ] {
        let scratch = TestDir::new("flat-bool");
        let exe = emit_with(&ir, Emit::Exe, &scratch.0, level).unwrap();
        let result = std::process::Command::new(exe).output().unwrap();
        assert!(result.status.success(), "{level:?}: {result:?}");
        assert_eq!(result.stdout, b"true true true\n");
    }
}

#[test]
#[ignore = "requires LLVM 19 and a matching KAKOI_RUNTIME"]
fn linked_native_scalars_match_interpreter_at_every_level() {
    for source in [
        &b"fn main(){let f:float=1.5+2.0;print(f,f<4.0,!false,'A'<'B');if(f>1.0){print(true);}else{print(false);}}"[..],
        &b"fn main(){let n:float=0.0/0.0;print(n,n==n,n!=n,1.0/0.0,-0.0/2.0,1.0/(-0.0));}"[..],
        &b"type Color is enum{Z,A};fn main(){print(Color.Z>Color.A,Color.Z==Color.Z,Color.A==Color.Z);}"[..],
        &b"fn main(){print(1,255,256,65536,18446744073709551615,18446744073709551616);}"[..],
    ] {
        let ir = kakoi_core::check(source).unwrap();
        let mut expected = Vec::new();
        ir.interpret(&mut expected).unwrap();
        for level in [Optimization::O0, Optimization::O1, Optimization::O2, Optimization::O3] {
            let scratch = TestDir::new("native-scalars");
            let exe = emit_with(&ir, Emit::Exe, &scratch.0, level).unwrap();
            let result = std::process::Command::new(exe).output().unwrap();
            assert!(result.status.success(), "{level:?}: {result:?}");
            assert_eq!(result.stdout, expected, "{level:?}");
            assert!(result.stderr.is_empty());
        }
    }
}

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
fn equal_populations_share_data_but_each_draw_is_a_call() {
    let ir = kakoi_core::check(
        b"fn main(){let x:int=?int[3|2..4];let y:int=?int[2..4];let z:int=?int[7];print(x,x,?bool);}",
    )
    .unwrap();
    let llvm = lower(&ir).unwrap();
    assert_eq!(
        llvm.matches("declare i64 @koi_v1_draw(ptr, i64)").count(),
        1
    );
    assert_eq!(llvm.matches("call i64 @koi_v1_draw(").count(), 4);
    assert_eq!(
        llvm.lines()
            .filter(|s| s.starts_with("@population"))
            .count(),
        3
    );
}

#[test]
fn malformed_ir_cannot_write_a_prefix_or_create_any_artifact() {
    let scratch = TestDir::new("invalid-ir");
    let dir = &scratch.0;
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
            inst: Inst::Draw(Population::Bool),
            ..int(0)
        },
        Step {
            inst: Inst::Draw(Population::Int(IntegerSet::default().into())),
            ..int(0)
        },
        Step {
            inst: Inst::Draw(Population::Int(IntegerSet::all().into())),
            ..int(0)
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
        apply(Op::ScalarCount, &[0]),
        apply(Op::ByteCount, &[0]),
        apply(Op::ScalarRank, &[1]),
        apply(Op::Between, &[0, 1]),
        apply(Op::Either, &[0, 1]),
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
    for op in [Op::Wrap, Op::Clamp, Op::Bounce] {
        // Invalid arity, reversed endpoints, or computed bounds.
        for args in [
            &[0, 0][..],
            &[1, 0, 0, 1],
            &[0, 0, 1],
            &[0, 3, 0],
            &[0, 1, 3],
        ] {
            let mut v = prefix();
            v.extend([apply(Op::Add, &[1, 1]), apply(op, args)]);
            cases.push(Program(v));
        }
    }
    for op in [Op::Add, Op::Eq, Op::Lt, Op::Wrap, Op::Clamp, Op::Bounce] {
        let mut v = prefix();
        v.push(Step {
            span: Span(0, 1),
            ty: Some(Type::Bool),
            inst: Inst::Const(Value::Bool(true)),
        });
        let args = if matches!(op, Op::Wrap | Op::Clamp | Op::Bounce) {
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
    for op in [Op::StartsWith, Op::EndsWith, Op::Both] {
        let mut v = prefix();
        v.push(Step {
            ty: Some(Type::Bool),
            ..apply(op, &[0, 1])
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
            assert!(emit(&ir, kind, dir).is_err());
            for level in [Optimization::O1, Optimization::O2, Optimization::O3] {
                assert!(emit_with(&ir, kind, dir, level).is_err());
            }
            assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
        }
    }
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
        let mut out = std::io::BufWriter::new(Vec::new());
        assert_eq!(
            ir.interpret(&mut out).unwrap_err().to_string(),
            "ZeroDivisor"
        );
        assert_eq!(out.get_ref(), b"1\n");
    }
}

#[test]
fn failed_flush_precedes_arithmetic_but_never_structural_errors() {
    use std::io::{self, ErrorKind, Write};
    struct FlushError;
    impl Write for FlushError {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(ErrorKind::BrokenPipe.into())
        }
    }
    let mut ir = Program(vec![int(1), int(0), print(&[0]), apply(Op::Div, &[0, 1])]);
    assert_eq!(
        ir.interpret(FlushError).unwrap_err().kind(),
        ErrorKind::BrokenPipe
    );
    ir.0.push(print(&[2]));
    assert_eq!(
        ir.interpret(FlushError).unwrap_err().kind(),
        ErrorKind::InvalidData
    );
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

#[test]
fn integer_operations_use_proven_native_widths_and_keep_exact_fallback() {
    let ir = kakoi_core::check(
        b"fn main(){print(1+2,7-11,11*13,-8/3,-8%3,-1<18446744073709551615,18446744073709551615*2);}",
    )
    .unwrap();
    let llvm = lower(&ir).unwrap();
    for instruction in [
        "%exact2 = add i8",
        "%exact5 = sub i8",
        "%exact8 = mul i8",
        "sdiv i8",
        "srem i8",
        "icmp slt i128",
    ] {
        assert!(llvm.contains(instruction), "missing {instruction}");
    }
    assert!(llvm.contains("call void @koi_v1_zero_divisor()"));
    assert!(llvm.contains("call i64 @koi_v1_mul("));
    assert!(!llvm.contains(" add nsw ") && !llvm.contains(" mul nuw "));
}

#[test]
#[ignore = "requires LLVM 19 and a matching KAKOI_RUNTIME"]
fn repeated_predicates_match_interpreter_with_many_and_long_patterns() {
    let long = "a{1}".repeat(1025);
    let mut source = (0..9)
        .map(|n| format!("fn p{n}(s:string)->bool{{return s in string[pattern:/a{{500}}x{n}/];}}"))
        .collect::<Vec<_>>()
        .concat();
    source.push_str(&format!(
        "fn long(s:string)->bool{{return s in string[pattern:/{long}/];}}"
    ));
    source.push_str("fn main(){for(i in int[1..3]){print(");
    source.push_str(
        &(0..9)
            .map(|n| format!("p{n}(\"b\")"))
            .collect::<Vec<_>>()
            .join(","),
    );
    source.push_str(",long(\"b\"));}}");
    let ir = kakoi_core::check_all(source.as_bytes()).unwrap();
    let mut expected = Vec::new();
    ir.interpret(&mut expected).unwrap();
    for level in [
        Optimization::O0,
        Optimization::O1,
        Optimization::O2,
        Optimization::O3,
    ] {
        let scratch = TestDir::new("many-predicates");
        let exe = emit_with(&ir, Emit::Exe, &scratch.0, level).unwrap();
        let actual = std::process::Command::new(exe).output().unwrap();
        assert!(actual.status.success(), "{level:?}: {actual:?}");
        assert_eq!(actual.stdout, expected, "{level:?}");
        assert!(actual.stderr.is_empty());
    }
}

#[test]
#[ignore = "requires LLVM 19 and a matching KAKOI_RUNTIME"]
fn native_corrections_match_interpreter_at_every_level() {
    let source = b"type W is int[-5..7]=>wrap;type C is int[-5..7]=>clamp;
        type B is int[-5..7]=>bounce;type S is int[2..2]=>bounce;
        fn main(){let n:int=?int[-128..127];print(W(n),C(n),B(n),S(n));}";
    let ir = kakoi_core::check(source).unwrap();
    let llvm = lower(&ir).unwrap();
    assert!(!llvm.contains("call i64 @koi_v1_wrap("));
    assert!(!llvm.contains("call i64 @koi_v1_clamp("));
    assert!(!llvm.contains("call i64 @koi_v1_bounce("));
    for level in [
        Optimization::O0,
        Optimization::O1,
        Optimization::O2,
        Optimization::O3,
    ] {
        let scratch = TestDir::new("native-corrections");
        let exe = emit_with(&ir, Emit::Exe, &scratch.0, level).unwrap();
        for rank in [0, 122, 123, 128, 135, 136, 255] {
            let mut expected = Vec::new();
            ir.interpret_with(
                &mut expected,
                &mut kakoi_core::sampling::Choices::from_ranks([rank.into()]),
            )
            .unwrap();
            let actual = std::process::Command::new(&exe)
                .env("KAKOI_TEST_RANKS", rank.to_string())
                .output()
                .unwrap();
            assert!(actual.status.success(), "{level:?} {rank}: {actual:?}");
            assert_eq!(actual.stdout, expected, "{level:?} {rank}");
            assert!(actual.stderr.is_empty());
        }
    }
}

#[test]
#[ignore = "requires LLVM 19 and a matching KAKOI_RUNTIME"]
fn linked_native_integer_boundaries_match_interpreter_at_every_level() {
    for source in [
        &b"fn main(){print(1+2,7-11,11*13,-8/3,-8%3,-1<18446744073709551615,18446744073709551615*2);}"[..],
        &b"fn main(){print(-9223372036854775808 / -1,18446744073709551615+1,9223372036854775807*9223372036854775807);}"[..],
        &b"fn main(){print(-128%-1,-9223372036854775808%-1);}"[..],
        &b"fn main(){let x:int=?int[3];print(x/2,x%2,x+1,x<4);}"[..],
    ] {
        let ir = kakoi_core::check(source).unwrap();
        let mut expected = Vec::new();
        ir.interpret(&mut expected).unwrap();
        for level in [Optimization::O0, Optimization::O1, Optimization::O2, Optimization::O3] {
            let scratch = TestDir::new("native-integers");
            let exe = emit_with(&ir, Emit::Exe, &scratch.0, level).unwrap();
            let result = std::process::Command::new(exe).output().unwrap();
            assert!(result.status.success(), "{level:?}: {result:?}");
            assert_eq!(result.stdout, expected, "{level:?}");
            assert!(result.stderr.is_empty(), "{level:?}: {result:?}");
        }
    }
}

#[test]
#[ignore = "requires LLVM 19 and a matching KAKOI_RUNTIME"]
fn linked_typed_calls_and_recursive_depth_match_interpreter() {
    for source in [
        &b"fn choose(a:float,b:float,c:bool)->float{let mut x:float=a;if(c){x=b;}return x;}fn main(){print(choose(1.0,2.0,true),choose(-0.0,2.0,false));}"[..],
        &b"fn count(b:bool)->bool{if(b){return count(false);}return false;}fn main(){print(count(true));}"[..],
        &b"fn echo(s:string,b:bool)->bool{print(s);return b;}fn main(){print(echo(\"\xe7\x8c\xab\",true));}"[..],
        &b"fn id(a:int)->int{return a;}fn main(){print(id(1),id(1000),id(-1000));}"[..],
        &b"fn select(b:bool)->int{if(b){return 1;}return 1000;}fn main(){print(select(true),select(false));}"[..],
        &b"fn count(n:int)->int{if(n==0){return 0;}return count(n-1);}fn main(){print(count(3));}"[..],
    ] {
        let ir = kakoi_core::check_all(source).unwrap();
        let mut expected = Vec::new();
        ir.interpret(&mut expected).unwrap();
        for level in [Optimization::O0, Optimization::O1, Optimization::O2, Optimization::O3] {
            let scratch = TestDir::new("typed-calls");
            let exe = emit_with(&ir, Emit::Exe, &scratch.0, level).unwrap();
            let result = std::process::Command::new(exe).output().unwrap();
            assert!(result.status.success(), "{level:?}: {result:?}");
            assert_eq!(result.stdout, expected, "{level:?}");
            assert!(result.stderr.is_empty(), "{level:?}: {result:?}");
        }
    }
    let ir = kakoi_core::check_all(
        b"fn count(b:bool)->bool{return count(!b);}fn main(){print(count(true));}",
    )
    .unwrap();
    let error = ir.interpret(Vec::new()).unwrap_err();
    assert_eq!(error.to_string(), "RecursionLimit");
    for level in [
        Optimization::O0,
        Optimization::O1,
        Optimization::O2,
        Optimization::O3,
    ] {
        let scratch = TestDir::new("typed-depth");
        let exe = emit_with(&ir, Emit::Exe, &scratch.0, level).unwrap();
        let result = std::process::Command::new(exe).output().unwrap();
        assert_eq!(result.status.code(), Some(1), "{level:?}: {result:?}");
        assert!(result.stdout.is_empty());
        assert_eq!(result.stderr, b"Kakoi runtime error: RecursionLimit\n");
    }
}

fn native_boolean_loop() -> Program {
    use kakoi_core::ir::Edge;
    let step = |inst, ty| Step {
        span: Span(0, 1),
        ty,
        inst,
    };
    let edge = |target, args: &[usize]| Edge {
        target,
        args: args.to_vec(),
    };
    Program(vec![
        step(
            Inst::Function {
                name: "drain".into(),
                parameters: vec![Type::Bool],
                result: Some(Type::Bool),
            },
            None,
        ),
        step(Inst::Block, None),
        step(Inst::Param, Some(Type::Bool)),
        step(Inst::Jump(edge(4, &[2])), None),
        step(Inst::Block, None),
        step(Inst::Param, Some(Type::Bool)),
        step(Inst::Const(Value::Bool(false)), Some(Type::Bool)),
        step(Inst::Branch(5, edge(4, &[6]), edge(8, &[5])), None),
        step(Inst::Block, None),
        step(Inst::Param, Some(Type::Bool)),
        step(Inst::Return(Some(9)), None),
        step(
            Inst::Function {
                name: "main".into(),
                parameters: vec![],
                result: None,
            },
            None,
        ),
        step(Inst::Block, None),
        step(Inst::Const(Value::Bool(true)), Some(Type::Bool)),
        step(
            Inst::Call {
                function: 0,
                args: vec![13],
            },
            Some(Type::Bool),
        ),
        step(Inst::Print(vec![14]), None),
        step(Inst::Exit, None),
    ])
}

#[test]
fn native_boolean_back_edge_has_phi_and_no_arena_transfers() {
    let ir = native_boolean_loop();
    ir.verify().unwrap();
    let llvm = lower(&ir).unwrap();
    let function = llvm
        .split("define internal i1 @kakoi_fn0")
        .nth(1)
        .unwrap()
        .split("define internal void @kakoi_fn1")
        .next()
        .unwrap();
    assert!(function.contains("phi i1"));
    assert!(!function.contains("call void @koi_v1_stage("));
    assert!(!function.contains("call void @koi_v1_enter()"));
    assert!(!function.contains("call void @koi_v1_call_enter()"));
}

#[test]
#[ignore = "requires LLVM 19 and a matching KAKOI_RUNTIME"]
fn linked_native_boolean_back_edge_matches_interpreter() {
    let ir = native_boolean_loop();
    let mut expected = Vec::new();
    ir.interpret(&mut expected).unwrap();
    assert_eq!(expected, b"false\n");
    for level in [
        Optimization::O0,
        Optimization::O1,
        Optimization::O2,
        Optimization::O3,
    ] {
        let scratch = TestDir::new("native-boolean-loop");
        let exe = emit_with(&ir, Emit::Exe, &scratch.0, level).unwrap();
        let actual = std::process::Command::new(exe).output().unwrap();
        assert!(actual.status.success(), "{level:?}: {actual:?}");
        assert_eq!(actual.stdout, expected, "{level:?}");
        assert!(actual.stderr.is_empty());
    }
}

#[test]
#[ignore = "requires LLVM 19 and a matching KAKOI_RUNTIME"]
fn native_division_guard_preserves_zero_divisor_and_success() {
    use kakoi_core::sampling::Choices;
    let ir = kakoi_core::check(b"fn main(){let x:int=?int[0..1];print(1/x);}").unwrap();
    let llvm = lower(&ir).unwrap();
    assert!(llvm.contains("sdiv i8"));
    assert!(llvm.contains("call void @koi_v1_zero_divisor()"));
    for (rank, status, stdout, stderr) in [
        (0, 1, &b""[..], &b"Kakoi runtime error: ZeroDivisor\n"[..]),
        (1, 0, &b"1\n"[..], &b""[..]),
    ] {
        let mut expected = Vec::new();
        let result = ir.interpret_with(&mut expected, &mut Choices::from_ranks([rank.into()]));
        assert_eq!(result.is_ok(), status == 0);
        assert_eq!(expected, stdout);
        for level in [
            Optimization::O0,
            Optimization::O1,
            Optimization::O2,
            Optimization::O3,
        ] {
            let scratch = TestDir::new("native-divisor");
            let exe = emit_with(&ir, Emit::Exe, &scratch.0, level).unwrap();
            let actual = std::process::Command::new(exe)
                .env("KAKOI_TEST_RANKS", rank.to_string())
                .output()
                .unwrap();
            assert_eq!(actual.status.code(), Some(status), "{level:?}: {actual:?}");
            assert_eq!(actual.stdout, stdout, "{level:?}");
            assert_eq!(actual.stderr, stderr, "{level:?}");
        }
    }
}

/// Normal source checking rejects these programs before native lowering.
/// Exercise real linked code after scripts/check.sh installs the runtime.
#[test]
#[ignore = "requires LLVM 19 and a matching KAKOI_RUNTIME"]
fn linked_arithmetic_failures_preserve_prior_output_at_every_level() {
    for op in [Op::Div, Op::Rem] {
        let ir = Program(vec![
            int(1),
            int(0),
            print(&[0]),
            apply(op, &[0, 1]),
            print(&[1]),
        ]);
        let mut expected = Vec::new();
        let error = ir.interpret(&mut expected).unwrap_err();
        assert_eq!(expected, b"1\n");
        assert_eq!(error.to_string(), "ZeroDivisor");
        for level in [
            Optimization::O0,
            Optimization::O1,
            Optimization::O2,
            Optimization::O3,
        ] {
            let scratch = TestDir::new("native-ir");
            let exe = emit_with(&ir, Emit::Exe, &scratch.0, level).unwrap();
            let actual = std::process::Command::new(exe).output().unwrap();
            assert_eq!(
                actual.status.code(),
                Some(1),
                "{op:?} {level:?}: {actual:?}"
            );
            assert_eq!(actual.stdout, expected, "{op:?} {level:?}");
            assert_eq!(
                actual.stderr, b"Kakoi runtime error: ZeroDivisor\n",
                "{op:?} {level:?}"
            );
        }
    }
}

/// Exercise nested aggregate replacement through the linked runtime as well
/// as the interpreter. scripts/check.sh supplies the matching runtime.
#[test]
#[ignore = "requires LLVM 19 and a matching KAKOI_RUNTIME"]
fn linked_nested_updates_match_the_interpreter_at_every_level() {
    let src = b"type Cell is struct{value:int;};
        fn update(cells:array<Cell>,i:int[0..1])->array<Cell>{
            let mut result:array<Cell>=cells;result[i].value+=5;return result;
        }
        fn main(){let cells:array<Cell>=update([{value:1},{value:2}],1);print(cells[0].value,cells[1].value);}";
    let ir = kakoi_core::check_all(src).unwrap();
    let mut expected = Vec::new();
    ir.interpret(&mut expected).unwrap();
    assert_eq!(expected, b"1 7\n");
    for level in [
        Optimization::O0,
        Optimization::O1,
        Optimization::O2,
        Optimization::O3,
    ] {
        let scratch = TestDir::new("native-nested-update");
        let exe = emit_with(&ir, Emit::Exe, &scratch.0, level).unwrap();
        let actual = std::process::Command::new(exe).output().unwrap();
        assert!(actual.status.success(), "{level:?}: {actual:?}");
        assert_eq!(actual.stdout, expected, "{level:?}");
        assert!(actual.stderr.is_empty(), "{level:?}: {actual:?}");
    }
}

mod blocks {
    use super::*;
    use kakoi_core::ir::Edge;

    fn unit(inst: Inst) -> Step {
        Step {
            span: Span(0, 1),
            ty: None,
            inst,
        }
    }
    fn param() -> Step {
        Step {
            inst: Inst::Param,
            ..int(0)
        }
    }
    fn edge(target: usize, args: &[usize]) -> Edge {
        Edge {
            target,
            args: args.to_vec(),
        }
    }
    fn flag(b: bool) -> Step {
        Step {
            span: Span(0, 1),
            ty: Some(Type::Bool),
            inst: Inst::Const(Value::Bool(b)),
        }
    }

    fn sum() -> Program {
        use Inst::*;
        Program(vec![
            // bb0: i = sum = 0
            unit(Block),
            int(0),
            unit(Jump(edge(3, &[1, 1]))),
            // bb3(i, sum): continue while i < 129
            unit(Block),
            param(),
            param(),
            int(129),
            Step {
                ty: Some(Type::Bool),
                ..apply(Op::Lt, &[4, 6])
            },
            unit(Branch(7, edge(9, &[4, 5]), edge(16, &[5]))),
            // bb9: (next, sum + next)
            unit(Block),
            param(),
            param(),
            int(1),
            apply(Op::Add, &[10, 12]),
            apply(Op::Add, &[11, 13]),
            unit(Jump(edge(3, &[13, 14]))),
            // bb16
            unit(Block),
            param(),
            print(&[17]),
            unit(Exit),
        ])
    }

    fn swap(b: bool) -> Program {
        use Inst::*;
        Program(vec![
            unit(Block),
            flag(b),
            int(10),
            int(20),
            unit(Branch(1, edge(5, &[3, 2]), edge(5, &[2, 3]))),
            unit(Block),
            param(),
            param(),
            print(&[6, 7]),
            unit(Exit),
        ])
    }

    fn mixed_edge(selected: bool) -> Program {
        use Inst::*;
        let string = |inst| Step {
            span: Span(0, 1),
            ty: Some(Type::String),
            inst,
        };
        let boolean = |inst| Step {
            span: Span(0, 1),
            ty: Some(Type::Bool),
            inst,
        };
        Program(vec![
            unit(Block),
            flag(selected),
            flag(true),
            flag(false),
            string(Const(Value::String("A".into()))),
            string(Const(Value::String("B".into()))),
            unit(Branch(1, edge(7, &[2, 4]), edge(7, &[3, 5]))),
            unit(Block),
            boolean(Param),
            string(Param),
            print(&[8, 9]),
            unit(Exit),
        ])
    }

    #[test]
    fn mixed_edge_has_native_phi_and_boxed_stage() {
        let llvm = lower(&mixed_edge(true)).unwrap();
        assert!(llvm.contains("%n8 = phi i1"));
        assert!(!llvm.contains("%r8 = add i64"));
        assert!(llvm.contains("%r9 = add i64"));
        assert_eq!(llvm.matches("call void @koi_v1_stage(i64").count(), 2);
    }

    fn skipped_failure() -> Program {
        use Inst::*;
        Program(vec![
            unit(Block),
            flag(false),
            unit(Branch(1, edge(3, &[]), edge(8, &[]))),
            unit(Block),
            int(1),
            int(0),
            apply(Op::Div, &[4, 5]),
            unit(Exit),
            unit(Block),
            int(42),
            print(&[9]),
            unit(Exit),
        ])
    }

    #[test]
    fn verifier_runs_before_effects_even_on_untaken_edges() {
        let dir = TestDir::new("bad-edge");
        use Inst::*;
        let bad = Program(vec![
            unit(Block),
            print(&[]),
            flag(false),
            unit(Branch(2, edge(usize::MAX, &[]), edge(4, &[]))),
            unit(Block),
            unit(Exit),
        ]);
        let mut bad_loop = sum();
        bad_loop.0[15] = unit(Jump(edge(3, &[4, 14])));
        let invalid_operand = Program(vec![
            unit(Block),
            print(&[]),
            flag(false),
            unit(Branch(2, edge(4, &[]), edge(7, &[]))),
            unit(Block),
            print(&[2]),
            unit(Exit),
            unit(Block),
            unit(Exit),
        ]);
        for ir in [bad, bad_loop, invalid_operand] {
            let mut out = vec![];
            assert!(ir.interpret(&mut out).is_err());
            assert!(out.is_empty());
            assert!(lower(&ir).is_err());
            for kind in [Emit::Kir, Emit::Llvm, Emit::Asm, Emit::Obj, Emit::Exe] {
                assert!(emit(&ir, kind, &dir.0).is_err());
                assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
            }
        }
    }

    fn diamond(selected: bool) -> Program {
        use Inst::*;
        let text = |s: &str| Step {
            span: Span(0, 1),
            ty: Some(Type::String),
            inst: Const(Value::String(s.into())),
        };
        Program(vec![
            unit(Block),
            flag(selected),
            unit(Branch(1, edge(3, &[]), edge(6, &[]))),
            unit(Block),
            text("海\0"),
            unit(Jump(edge(9, &[4]))),
            unit(Block),
            text("else"),
            unit(Jump(edge(9, &[7]))),
            unit(Block),
            Step {
                ty: Some(Type::String),
                ..unit(Param)
            },
            print(&[10]),
            unit(Exit),
        ])
    }

    fn self_loop() -> Program {
        use Inst::*;
        let boolean = |inst| Step {
            ty: Some(Type::Bool),
            ..unit(inst)
        };
        Program(vec![
            unit(Block),
            int(1),
            int(2),
            int(5001),
            flag(true),
            unit(Jump(edge(6, &[1, 2, 3, 4]))),
            // Swap the first two parameters and toggle the last one.
            unit(Block),
            param(),
            param(),
            param(),
            boolean(Param),
            int(1),
            apply(Op::Sub, &[9, 11]),
            int(0),
            boolean(Apply(Op::Gt, vec![12, 13])),
            boolean(Apply(Op::Not, vec![10])),
            unit(Branch(
                14,
                edge(6, &[8, 7, 12, 15]),
                edge(17, &[8, 7, 15, 15]),
            )),
            unit(Block),
            param(),
            param(),
            boolean(Param),
            boolean(Param),
            print(&[18, 19, 20, 21]),
            unit(Exit),
        ])
    }

    fn cases() -> [(Program, &'static str); 10] {
        [
            (sum(), "8385\n"),
            (traced_conditions(), "1\n3\n91\n6\n7\n8\n9\ntrue true\n"),
            (self_loop(), "2 1 false false\n"),
            (diamond(true), "海\0\n"),
            (diamond(false), "else\n"),
            (swap(true), "20 10\n"),
            (swap(false), "10 20\n"),
            (mixed_edge(true), "true A\n"),
            (mixed_edge(false), "false B\n"),
            (skipped_failure(), "42\n"),
        ]
    }

    #[test]
    fn interpreter_and_exit_cleanup() {
        for (ir, want) in cases() {
            let mut out = Vec::new();
            ir.interpret(&mut out).unwrap();
            assert_eq!(out, want.as_bytes());
            let llvm = lower(&ir).unwrap();
            assert_eq!(llvm.matches("call void @koi_v1_init()").count(), 1);
            let exits = ir.0.iter().filter(|s| matches!(s.inst, Inst::Exit)).count();
            assert_eq!(
                llvm.matches("call void @koi_v1_finish()\n  ret i32 0")
                    .count(),
                exits
            );
        }
    }
    #[test]
    #[ignore = "requires LLVM 19 and a matching KAKOI_RUNTIME"]
    fn native_branches_joins_and_back_edges_at_every_level() {
        for (ir, want) in cases() {
            let mut expected = Vec::new();
            ir.interpret(&mut expected).unwrap();
            assert_eq!(expected, want.as_bytes());
            for level in [
                Optimization::O0,
                Optimization::O1,
                Optimization::O2,
                Optimization::O3,
            ] {
                let dir = TestDir::new("native-blocks");
                let exe = emit_with(&ir, Emit::Exe, &dir.0, level).unwrap();
                let result = std::process::Command::new(exe).output().unwrap();
                assert!(result.status.success(), "{level:?}: {result:?}");
                assert_eq!(result.stdout, expected);
                assert!(result.stderr.is_empty());
            }
        }
    }
}

// Each comparison has a distinct left operand. Trace its evaluation using
// ordinary KIR prints so duplication, reordering and skipped work are visible
// in both engines without adding user-visible effects to the language.
fn traced_conditions() -> Program {
    let src = br#"fn main(){
        if(1==0 && 2==2){print(90);}
        else if(3==3 || 4==4){print(91);}
        else if(5==5){print(92);}
        let x:bool=6==6 && 7==7;
        print(x,8==0 || 9==9);
    }"#;
    let ir = kakoi_core::check(src).unwrap();
    let mut extra = 0;
    let ids: Vec<_> =
        ir.0.iter()
            .enumerate()
            .map(|(i, s)| {
                if matches!(s.inst, Inst::Apply(Op::Eq, _)) {
                    extra += 1;
                }
                i + extra
            })
            .collect();
    let mut steps = vec![];
    let remap = |e: &mut kakoi_core::ir::Edge| {
        e.target = ids[e.target];
        for i in &mut e.args {
            *i = ids[*i];
        }
    };
    for mut step in ir.0 {
        match &mut step.inst {
            Inst::Apply(_, args) | Inst::Print(args) => {
                for i in args {
                    *i = ids[*i];
                }
            }
            Inst::Branch(cond, yes, no) => {
                *cond = ids[*cond];
                remap(yes);
                remap(no);
            }
            Inst::Jump(e) => remap(e),
            _ => {}
        }
        if let Inst::Apply(Op::Eq, args) = &step.inst {
            steps.push(Step {
                span: step.span,
                ..print(&[args[0]])
            });
        }
        steps.push(step);
    }
    Program(steps)
}
