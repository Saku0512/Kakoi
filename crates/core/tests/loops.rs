use kakoi_core::{check, check_all, ir::Inst};

fn run(source: &str, expected: &str) {
    let p = check(source.as_bytes()).unwrap_or_else(|e| panic!("{source}: {e:?}"));
    let mut out = vec![];
    p.interpret(&mut out).unwrap();
    assert_eq!(out, expected.as_bytes(), "{source}");
}

#[test]
fn sum_and_final_fact() {
    run(include_str!("../../../examples/sum.koi"), "8385\n");
    run(
        "fn main(){var x=0; for(i in int[1..3]){x+=i;} let exact:int[6]=x;print(exact);}",
        "6\n",
    );
    run(
        "fn main(){var x:int[0..1]=0;for(i in int[99]){x+=1;}print(x);}",
        "1\n",
    );
}

#[test]
fn empty_preserves_state_but_checks_closed_obligations() {
    run(
        "fn main(){var x=3;for(i in int[2..1]){x=7;print(1/(i-i));}let y:int[3]=x;print(y);}",
        "3\n",
    );
    for (body, code) in [
        ("let v:int[1]=0;", "ConstraintViolation"),
        ("print(1/0);", "ZeroDivisor"),
        ("i=1;", "NotMutable"),
        ("print(i+false);", "InvalidOperation"),
        ("let i=0;", "DuplicateBinding"),
    ] {
        let src = format!("fn main(){{for(i in int[1] \\ int[1]){{{body}}}}}");
        assert_eq!(check(src.as_bytes()).unwrap_err().code, code, "{src}");
    }
}

#[test]
fn domain_eligibility_and_identity() {
    for domain in ["int", r"int \ int[2]", "int[1..]", "int[..5]"] {
        let src = format!("fn main(){{for(i in {domain}){{print(i);}}}}");
        let e = check(src.as_bytes()).unwrap_err();
        assert_eq!((e.code, e.phase), ("InvalidDomain", 6), "{src}");
    }
    let src = b"type A=int[1];type B=int[1];fn main(){for(i in A){let v:B=i;}}";
    assert_eq!(check(src).unwrap_err().code, "WrongType");
    run(
        "type A=int[2|1|5];fn main(){for(i in A){let v:A=i;print(base(v));}}",
        "1\n2\n5\n",
    );
}

#[test]
fn first_middle_last_and_nested_obligations() {
    for n in [1, 3, 5] {
        let src = format!("fn main(){{var x=0;for(i in int[1..5]){{x+=1;print(1/(x-{n}));}}}}");
        let e = check(src.as_bytes()).unwrap_err();
        assert_eq!(
            (e.code, e.phase, e.span.0),
            ("ZeroDivisor", 7, src.find('/').unwrap())
        );
    }
    let src = "fn main(){var x:int[0..4]=0;for(i in int[1..2]){for(j in int[1..3]){x+=1;}}}";
    let e = check(src.as_bytes()).unwrap_err();
    assert_eq!((e.code, e.phase), ("ConstraintViolation", 7));
    assert_eq!(e.evidence.unwrap().actual, "5");
    let errors =
        check_all(b"fn main(){for(i in int[1..3]){let a:int[1]=i;}print(lost);}").unwrap_err();
    assert_eq!(
        errors.iter().map(|e| e.code).collect::<Vec<_>>(),
        ["UnknownName", "ConstraintViolation"]
    );
}

#[test]
fn nested_control_carries_values_and_restores_shadowed_names() {
    run(
        r#"fn main(){
        let tag="ok"; var x=4; var y=0;
        for(i in int[1..3]){
            for(j in int[-2|1..2]){
                if(i==2 && j==1){x+=10;}else{y+=i;}
                if(j==1){let x=x+1;print(tag,x);}
            }
            if(i==3){for(i in int[3..4]){x+=i;}}
        }
        let exact:int[21]=x;print(tag,x,y);
    }"#,
        "ok 5\nok 15\nok 15\nok 21 16\n",
    );
}

#[test]
fn large_domains_have_compact_ir_or_explicit_incomplete_results() {
    let end = "100000000000000000000000000000000000000000";
    let src = format!("fn main(){{for(i in int[0..{end}]){{print(i);}}}}");
    let p = check(src.as_bytes()).unwrap();
    assert!(p.0.len() < 32);
    assert!(
        p.0.iter()
            .enumerate()
            .any(|(pc, s)| matches!(&s.inst, Inst::Jump(e) if e.target<pc))
    );
    let src = format!("fn main(){{var v=0;for(i in int[0..{end}]){{v+=1;}}}}");
    assert_eq!(check(src.as_bytes()).unwrap_err().code, "ResourceLimit");
}

#[test]
fn nested_depth_respects_parser_limit() {
    let source = format!(
        "fn main(){{{}print(i);{}}}",
        "for(i in int[1]){".repeat(63),
        "}".repeat(63)
    );
    run(&source, "1\n");
}

#[test]
fn a_gap_cannot_turn_a_partial_trace_into_a_fact() {
    let src = b"fn main(){print(?bool);var x=0;for(i in int[1..3]){x+=i;}let y:int[6]=x;}";
    assert_eq!(check(src).unwrap_err().code, "UnsupportedCore");
    let src = b"fn main(){var x=0;for(i in bool){x=1;}print(1/x);}";
    assert_eq!(check(src).unwrap_err().code, "UnsupportedCore");
}

#[test]
fn failed_prerequisites_never_reuse_retired_registers() {
    for expr in ["unknown", "?int[0..1]", "true"] {
        let src =
            format!("fn main(){{var x:int={expr};for(i in int[1..3]){{print(x);x=i;}}print(x);}}");
        assert!(check(src.as_bytes()).is_err());
    }
}

#[test]
fn explicit_reference_traces_for_gaps_and_corrections() {
    for seed in -12..=12 {
        let mut x = seed;
        let mut expected = String::new();
        for i in [-3, -2, 0, 1, 2, 5] {
            if x < 0 || i == 2 {
                x += i;
            } else {
                x -= i;
            }
            x = x.clamp(-15, 15);
            expected.push_str(&format!("{i} {x}\n"));
        }
        let src = format!(
            "type X=int[-15..15]=>clamp;fn main(){{var x:X={seed};
            for(i in int[0..2|-3..-2|5|1]){{if(x<0||i==2){{x+=i;}}else{{x=x-i;}}print(i,x);}}
            let exact:int[{x}]=base(x);}}"
        );
        run(&src, &expected);
    }
}
