use kakoi_core::{
    BigInt, Span, check_all,
    ir::{Edge, Inst, Type},
    sampling::Choices,
};

fn run(source: &str, expected: &str) {
    let program =
        check_all(source.as_bytes()).unwrap_or_else(|errors| panic!("{source}: {errors:?}"));
    program.verify_source(source).unwrap();
    let mut output = Vec::new();
    program.interpret(&mut output).unwrap();
    assert_eq!(String::from_utf8(output).unwrap(), expected, "{source}");
}

#[test]
fn forward_calls_and_frames() {
    run(
        "fn main(){print(second(3),second(4));} fn second(x:int)->int{return first(x)+1;} fn first(x:int)->int{return x*2;}",
        "7 9\n",
    );
}

#[test]
fn entry_return_and_self_recursion() {
    run("fn main(){print(1);return;print(2);}", "1\n");
    let program = check_all(b"fn main(){main();}").unwrap();
    assert!(
        program
            .interpret(Vec::new())
            .unwrap_err()
            .to_string()
            .contains("RecursionLimit")
    );
}

#[test]
fn mutual_recursion_and_early_return() {
    run(
        "fn even(n:int)->bool{if(n==0){return true;}return odd(n-1);} fn odd(n:int)->bool{if(n==0){return false;}return even(n-1);} fn main(){print(even(8),odd(8));}",
        "true false\n",
    );
}

#[test]
fn boundary_corrections_and_loop_return() {
    run(
        "type Digit is int[0..9]=>wrap;fn step(x:Digit)->Digit{for(i in int[1..1000000000000000]){return x+10;}}fn main(){print(step(12));}",
        "2\n",
    );
    run(
        "type Saturated is int[0..9]=>clamp;fn clamp(x:Saturated)->Saturated{return x+25;}fn main(){print(clamp(-30),clamp(5));}",
        "9 9\n",
    );
    run(
        "type Reflect is int[0..9]=>bounce;fn bounce(x:Reflect)->Reflect{return x+10;}fn main(){print(bounce(12));}",
        "2\n",
    );
}

#[test]
fn strict_call_and_return_boundaries() {
    for (source, fragment) in [
        ("fn f(x:int[1])->int{return x;}fn main(){print(f(2));}", "2"),
        ("fn f()->int[1]{return 2;}fn main(){print(f());}", "2"),
        (
            "fn f(x:int[1])->int{return x;}fn main(){print(f(?int[0..2]));}",
            "?int[0..2]",
        ),
        (
            "fn f(x:int[0..2])->int[1]{return x;}fn main(){print(f(1));}",
            "x",
        ),
    ] {
        let diagnostics = check_all(source.as_bytes()).unwrap_err();
        assert!(
            diagnostics.iter().any(
                |e| matches!(e.code, "ConstraintViolation" | "MissingEvidence")
                    && source[e.span.0..e.span.1].contains(fragment)
            ),
            "{source}: {diagnostics:?}"
        );
    }
}

#[test]
fn repeated_function_boundary_proofs_share_the_domain_budget() {
    let points = (0..300)
        .map(|n| (n * 2).to_string())
        .collect::<Vec<_>>()
        .join("|");
    let functions = (0..1200)
        .map(|n| format!("fn f{n}(x:Sparse)->Sparse{{return x;}}"))
        .collect::<Vec<_>>()
        .concat();
    let source = format!("type Sparse is int[{points}];fn main(){{}}{functions}");
    let errors = check_all(source.as_bytes()).unwrap_err();
    assert!(
        errors.iter().any(|e| e.code == "ResourceLimit"),
        "{errors:?}"
    );

    let prefix = "x".repeat(1024);
    let functions = (0..4400)
        .map(|n| format!("fn g{n}(x:Label)->Label{{return x;}}"))
        .collect::<Vec<_>>()
        .concat();
    let source = format!("type Label is string[prefix:\"{prefix}\"];fn main(){{}}{functions}");
    let errors = check_all(source.as_bytes()).unwrap_err();
    assert!(
        errors.iter().any(|e| e.code == "ResourceLimit"),
        "{errors:?}"
    );
}

#[test]
fn a_call_result_never_inherits_its_last_argument_fact() {
    for source in [
        "fn f(x:int[0..1])->int{return 99;}fn main(){let y:int[0..1]=f(0);print(y);}",
        "fn f(x:int,y:int[0..1])->int{return 99;}fn main(){let z:int[0..1]=f(4,0);}",
    ] {
        let errors = check_all(source.as_bytes()).unwrap_err();
        assert!(
            errors.iter().any(|d| d.code == "MissingEvidence"),
            "{source}: {errors:?}"
        );
    }
    run(
        "fn f(x:int[0..1])->int[99]{return 99;}fn main(){let y:int[99]=f(0);print(y);}",
        "99\n",
    );
}

#[test]
fn open_strict_boundaries_require_evidence_in_every_function() {
    for source in [
        "fn f(x:int)->int[0..1]{return x;}fn main(){print(f(99));}",
        "fn f(x:int)->int[0..1]{return x+1;}fn main(){print(f(99));}",
        "fn f(x:string)->string[len:2]{return x;}fn main(){print(f(\"xyz\"));}",
        "fn f(x:char)->char['a']{return x;}fn main(){print(f('z'));}",
        "fn f(x:int[0..1]){}fn g(x:int){f(x);}fn main(){g(99);}",
    ] {
        for errors in [
            check_all(source.as_bytes()).unwrap_err(),
            kakoi_core::validate_declarations(source.as_bytes()).unwrap_err(),
        ] {
            assert!(
                errors.iter().any(|d| d.code == "MissingEvidence"),
                "{source}: {errors:?}"
            );
        }
    }
    run(
        "fn f(x:int[0..1])->int[0..1]{return x;}fn main(){let y:int[0..1]=f(1);print(y);}",
        "1\n",
    );
    run(
        "fn f(x:string[len:2])->string[len:1..3]{return x;}fn main(){print(f(\"ab\"));}",
        "ab\n",
    );
    run(
        "type T is int[0..1]=>wrap;fn f(x:int)->T{return x;}fn main(){print(f(99));}",
        "1\n",
    );
}

#[test]
fn recursive_resource_limit() {
    let source = "fn loop(n:int)->int{return loop(n+1);}fn main(){print(loop(0));}";
    let program = check_all(source.as_bytes()).unwrap();
    let error = program.interpret(Vec::new()).unwrap_err();
    assert!(error.to_string().contains("RecursionLimit"));
}

#[test]
fn calls_share_choices_in_source_order_and_skip_dead_arms() {
    let source = "fn f(x:int)->int{return x+?int[3..4];}fn main(){if(false){print(?bool);}print(f(?int[1..2]),f(?int[1..2]));}";
    let program = check_all(source.as_bytes()).unwrap();
    let mut output = Vec::new();
    program
        .interpret_with(
            &mut output,
            &mut Choices::from_ranks([0, 0, 1, 1].map(BigInt::from)),
        )
        .unwrap();
    assert_eq!(output, b"4 6\n");

    let failing =
        "fn f(x:int)->int{return x/?int[0..1];}fn main(){print(\"before\");print(f(?int[1..2]));}";
    let program = check_all(failing.as_bytes()).unwrap();
    let mut output = Vec::new();
    let error = program
        .interpret_with(
            &mut output,
            &mut Choices::from_ranks([0, 0].map(BigInt::from)),
        )
        .unwrap_err();
    assert_eq!(error.to_string(), "ZeroDivisor");
    assert_eq!(output, b"before\n");
}

#[test]
fn verifier_rejects_malformed_function_ir() {
    let source = "fn f(x:int)->int{return x;}fn main(){print(f(1));}";
    for mutation in 0..9 {
        let mut program = check_all(source.as_bytes()).unwrap();
        let marker = program
            .0
            .iter()
            .position(|s| matches!(&s.inst, Inst::Function { name, .. } if name == "main"))
            .unwrap();
        let call = program
            .0
            .iter()
            .position(|s| matches!(s.inst, Inst::Call { .. }))
            .unwrap();
        match mutation {
            0 => {
                if let Inst::Call { function, .. } = &mut program.0[call].inst {
                    *function = 99;
                }
            }
            1 => {
                if let Inst::Call { args, .. } = &mut program.0[call].inst {
                    args.clear();
                }
            }
            2 => program.0[3].inst = Inst::Return(None),
            3 => program.0[2].ty = Some(Type::Bool),
            4 => {
                if let Inst::Function { name, .. } = &mut program.0[marker].inst {
                    *name = "f".into();
                }
            }
            5 => program.0[marker].span = Span(0, 0),
            6 => program.0[marker].ty = Some(Type::Int),
            7 => {
                program.0[call].inst = Inst::Jump(Edge {
                    target: 1,
                    args: vec![],
                })
            }
            8 => program.0[3].inst = Inst::Trap,
            _ => unreachable!(),
        }
        assert!(program.verify().is_err(), "mutation {mutation}");
    }
}
