use kakoi_core::{check, check_all, ir::Inst};

fn run(source: &str, output: &str) {
    let program = check(source.as_bytes()).unwrap_or_else(|e| panic!("{source}: {e:?}"));
    program.verify_source(source).unwrap();
    assert!(program.has_blocks());
    let mut out = vec![];
    program.interpret(&mut out).unwrap();
    assert_eq!(out, output.as_bytes(), "{source}");
}

#[test]
fn nested_selection_and_outer_writes() {
    for (i, want) in [
        (0, "a\n10 1\n"),
        (1, "b\n11 2\n"),
        (2, "c\n22 3\n"),
        (3, "d\n33 4\n"),
    ] {
        run(
            &format!(
                r#"fn main(){{
            let mut i:int={i}; let mut result:int=i; let mut keep:int=1;
            if(i==0){{print("a");result=10;}}
            else if(i==1){{let i:int=i+10;print("b");result=i;}}
            else{{if(i==2){{print("c");result+=20;}}else{{print("d");result+=30;}}}}
            if(i!=0){{keep+=i;}}
            print(result,keep);
        }}"#
            ),
            want,
        );
    }
    run(
        "fn main(){let mut x:int=1;let mut y:int=x;if(true){x=2;let x:int=x+1;if(x==3){y=x;}}print(x,y);}",
        "2 3\n",
    );
    run(
        "type N is int[0..3]=>wrap;fn main(){let mut x:N=2;if(true){x+=3;}print(x);}",
        "1\n",
    );
    run(
        "fn main(){if(false){print(1);}else if(false){print(2);}}",
        "",
    );
}

#[test]
fn precedence_truth_tables_and_temporary_values_across_edges() {
    for a in [false, true] {
        for b in [false, true] {
            for c in [false, true] {
                run(
                    &format!(
                        "fn main(){{let a:bool={a};let b:bool={b};let c:bool={c};let x:bool=a||b&&c;
                     print(a&&b,a||b,x,(a||b)&&c,a&&b||c,!(a||b),x==c);}}"
                    ),
                    &format!(
                        "{} {} {} {} {} {} {}\n",
                        a && b,
                        a || b,
                        a || b && c,
                        (a || b) && c,
                        a && b || c,
                        !(a || b),
                        (a || b && c) == c
                    ),
                );
            }
        }
    }
    run(
        "fn main(){let s:string=\"海\";print(s,1+2,true||false,(false||true)==(true&&true),s);}",
        "海 3 true true 海\n",
    );
    run(
        "type E is bool;fn main(){let e:E=true;let x:E=false||e;if(x&&e){print(x);}}",
        "true\n",
    );
}

#[test]
fn skipped_paths_keep_structural_and_constant_checks() {
    for (body, code, phase) in [
        ("if(1){}", "WrongType", 5),
        ("if(true){}else if(1){}", "WrongType", 5),
        ("if(false){let x:bool=1;}", "WrongType", 5),
        ("if(false){let x:int=1+true;}", "InvalidOperation", 5),
        ("if(false){print(1/0);}", "ZeroDivisor", 6),
        ("if(true){}else if(1/0==0){}", "ZeroDivisor", 6),
        ("print(false&&1);", "InvalidOperation", 5),
        ("print(true||missing);", "UnknownName", 4),
        ("print(true||1/0==0);", "ZeroDivisor", 6),
        ("print(false&&1%0==1);", "ZeroDivisor", 6),
        ("let mut d:int=0;print(true && 1/d==0);", "ZeroDivisor", 7),
        (
            "let mut d:int=1;if(true){d=0;}print(1/d);",
            "ZeroDivisor",
            7,
        ),
        (
            "let mut x:int[0..2]=2;if(false){x=0;}x+=1;",
            "ConstraintViolation",
            7,
        ),
        ("print(A(true)||B(false));", "WrongType", 5),
        ("let a:A=false;let x:B=true||a;", "WrongType", 5),
    ] {
        let src = format!("type A is bool;type B is bool;fn main(){{{body}}}");
        let e = check(src.as_bytes()).unwrap_err();
        assert_eq!((e.code, e.phase), (code, phase), "{src}: {e:?}");
    }
    let errors =
        check_all(b"fn main(){if(false){print(missing,1/0);}else{print(1+false);}}").unwrap_err();
    assert_eq!(
        errors.iter().map(|e| e.code).collect::<Vec<_>>(),
        ["UnknownName", "InvalidOperation", "ZeroDivisor"]
    );
}

#[test]
fn skipped_flow_dependent_failures_are_never_executed() {
    let source =
        "fn main(){let mut d:int=0; if(true||1/d==1){print(false&&1/d==1);}else if(1/d==1){print(9);}
        if(false){print(2/d);} if(d==0){d=2;} print(6/d);}";
    run(source, "false\n3\n");
    let ir = check(source.as_bytes()).unwrap();
    assert_eq!(
        ir.0.iter()
            .filter(|s| matches!(s.inst, Inst::Branch(..)))
            .count(),
        6
    );
}

#[test]
fn long_flat_chains_remain_iterative() {
    run(
        &format!("fn main(){{print({}false);}}", "true&&".repeat(4096)),
        "false\n",
    );
    run(
        &format!(
            "fn main(){{if(false){{}}{}else{{print(1);}}}}",
            "else if(false){}".repeat(1024)
        ),
        "1\n",
    );
}

#[test]
fn selected_arms_use_real_scope_lowering_and_unsupported_bodies_stay_gated() {
    run(
        "type X is int; fn main(){let mut x:int=3;let mut y:int=1;
        if(true){let x:int=x+1;let X:X=7;y+=x;print(x,X);}print(x,y);}",
        "4 7\n3 5\n",
    );
    let source =
        "fn main(){let mut x:int=3;if(true){let x:int=x;let inner:int=x;x=4;}x+=1;print(inner);}";
    let errors = check_all(source.as_bytes()).unwrap_err();
    assert_eq!(errors.len(), 2);
    assert_eq!(errors[0].code, "UnknownName");
    assert_eq!(errors[0].span.0, source.rfind("inner").unwrap());
    assert_eq!(errors[1].code, "NotMutable");
    assert_eq!(errors[1].related[0].span.0, source.find("x:int=x").unwrap());
    for body in ["for(i in bool){print(i);}"] {
        let src = format!("fn main(){{if(true){{if(false){{print(1);}}else{{print(2);}}{body}}}}}");
        assert_eq!(check(src.as_bytes()).unwrap_err().code, "UnsupportedCore");
    }
    run(
        "fn main(){if(true){if(false){print(1);}else{print(2);}return;}}",
        "2\n",
    );
}

#[test]
fn malformed_chains_and_unreachable_errors_never_produce_a_program() {
    for body in [
        "if(true){}else if(){}",
        "if(true){}else else{}",
        "if(true)print(1);",
        "if(true){}else{}else{}",
        "if(1<2<3){}",
        "let x:bool=true||;",
        "if(true&&||false){}",
    ] {
        let src = format!("fn main(){{{body}}}");
        assert_eq!(
            check(src.as_bytes()).unwrap_err().code,
            "SyntaxError",
            "{src}"
        );
    }
    let src = "fn main(){if(true){}else if(42){print(1);}else{print(absent);}}";
    let errors = check_all(src.as_bytes()).unwrap_err();
    assert_eq!(errors.len(), 2);
    assert_eq!(&src[errors[0].span.0..errors[0].span.1], "absent");
    assert_eq!(&src[errors[1].span.0..errors[1].span.1], "42");
}

#[test]
fn lowering_budgets_report_incomplete_checks() {
    use std::fmt::Write;
    let mut locals = String::new();
    for i in 0..1025 {
        write!(locals, "let v{i}:int={i};").unwrap();
    }
    let src = format!(
        "fn main(){{{locals}if(false){{}}{}}}",
        "else if(false){}".repeat(1024)
    );
    assert_eq!(check(src.as_bytes()).unwrap_err().code, "ResourceLimit");
    let src = format!("fn main(){{print({}true);}}", "true&&false,".repeat(1100));
    assert_eq!(check(src.as_bytes()).unwrap_err().code, "ResourceLimit");
}

#[test]
fn independent_errors_survive_unsupported_control_flow_features() {
    for (body, code, token) in [
        ("if(1){print([2]);}", "WrongType", "1"),
        (
            "if(true){}else if(42){let x:bool=?bool;}",
            "WrongType",
            "42",
        ),
        (
            "if(false){print(true||1);}else{print(?int[1]);}",
            "InvalidOperation",
            "||",
        ),
        (
            "if(true){for(i in bool){print(i);}}else{print(1+false);}",
            "InvalidOperation",
            "+",
        ),
        (
            "if(false){print(missing);}else{main();}",
            "UnknownName",
            "missing",
        ),
        ("print(true||1 in Missing);", "UnknownType", "Missing"),
        ("print(false&&1/0==0);return;", "ZeroDivisor", "/"),
        (
            "if(true){return;}if(false && (1/0==0)){}",
            "ZeroDivisor",
            "/",
        ),
        ("if(false){print([1/0]);}", "ZeroDivisor", "/"),
        (
            "let mut x:int=0;if(true){return;}print(1/x,1/0);",
            "ZeroDivisor",
            "/",
        ),
    ] {
        let source = format!("fn main(){{{body}}}");
        let errors = check_all(source.as_bytes()).unwrap_err();
        assert_eq!(errors.len(), 1, "{source}: {errors:?}");
        assert_eq!(
            (errors[0].code, errors[0].span.0),
            (code, source.rfind(token).unwrap()),
            "{source}: {errors:?}"
        );
    }
    for body in [
        "if(false){print(2?bool);}else{print(3);}",
        "print(true||2?bool);",
    ] {
        let src = format!("fn main(){{{body}}}");
        assert_eq!(
            check(src.as_bytes()).unwrap_err().code,
            "UnsupportedCore",
            "{src}"
        );
    }
    assert!(check(b"fn main(){if(true){return;}else{print(1);}}").is_ok());
}

#[test]
fn failed_guards_do_not_select_fallback_paths_or_reuse_stale_writes() {
    for body in [
        "let mut d:int=1;if(missing){d=2;}else{d=0;}print(1/d);",
        "let mut d:int=0;if(missing){d=2;}print(1/d);",
        "let mut d:int=0;if(false){}else if(missing){d=2;}else if(1/d==0){}else{print(1/d);}print(1/d);",
        "let mut d:int=0;if(missing){if(true){d=2;}}else{print(1/d);}print(1/d);",
    ] {
        let src = format!("fn main(){{{body}}}");
        let errors = check_all(src.as_bytes()).unwrap_err();
        assert_eq!(
            errors.iter().map(|e| e.code).collect::<Vec<_>>(),
            ["UnknownName"],
            "{src}: {errors:?}"
        );
    }
    // An earlier selection, an unrelated binding and a later replacement
    // remain independent of a bad guard. Closed errors still rank normally.
    for body in [
        "let mut d:int=1;if(true){d=0;}else if(missing){d=1;}print(1/d);",
        "let mut d:int=0;if(missing){let d:int=1;}print(1/d);",
        "let mut d:int=0;if(missing){d=2;}d=0;print(1/d);",
        "let mut d:int=0;if(missing){d=2;}else{print(1/0);}",
    ] {
        let src = format!("fn main(){{{body}}}");
        let errors = check_all(src.as_bytes()).unwrap_err();
        assert_eq!(
            errors.iter().map(|e| e.code).collect::<Vec<_>>(),
            ["UnknownName", "ZeroDivisor"],
            "{src}: {errors:?}"
        );
    }
}

#[test]
fn uncertain_joins_keep_declared_types_but_never_supply_payloads() {
    for body in [
        "let mut x:int=0;if(?bool){x=1;}print(1/x);",
        "let mut x:int=0;if(?bool){if(true){x=1;}}print(1/x);",
        "let mut x:int=0;if(?bool){x=1;}let y:int=x+1;print(1/(y-1));",
    ] {
        let src = format!("fn main(){{{body}}}");
        let ir = check(src.as_bytes()).unwrap();
        for rank in [0, 1] {
            let mut out = vec![];
            let result = ir.interpret_with(
                &mut out,
                &mut kakoi_core::sampling::Choices::from_ranks([rank.into()]),
            );
            if rank == 0 {
                assert_eq!(result.unwrap_err().to_string(), "ZeroDivisor");
            } else {
                result.unwrap();
                assert_eq!(out, b"1\n");
            }
        }
    }
    for (body, code) in [
        ("let mut x:int=0;if(?bool){x=1;}if(x){}", "WrongType"),
        (
            "let mut x:int=0;if(?bool){x=1;}print(false&&x);",
            "InvalidOperation",
        ),
        (
            "let mut x:int=0;if(?bool){x=1;}let y:int=x+1;print(y||true);",
            "InvalidOperation",
        ),
        (
            "let mut x:int=0;if(true){if(?bool){x=1;}}if(x){}",
            "WrongType",
        ),
        ("let mut x:int=0;for(i in int[1]){x=1;}if(x){}", "WrongType"),
        (
            "let mut x:int=0;if(?bool){if(false){x=1;}}print(1/x);",
            "ZeroDivisor",
        ),
        (
            "let mut x:int=0;if(?bool){}else if(true){}else{x=1;}print(1/x);",
            "ZeroDivisor",
        ),
        (
            "let mut x:int=0;if(?bool){}else{x=x;}print(1/x);",
            "ZeroDivisor",
        ),
        (
            "let mut x:int=0;for(i in int[1]){if(false){x=1;}}print(1/x);",
            "ZeroDivisor",
        ),
        (
            "let mut x:int=0;if(?bool){x=1;}if(x==0){print(1/x);}",
            "ZeroDivisor",
        ),
        (
            "let mut x:int=0;if(false){x=1;}else if(?bool){}print(1/x);",
            "ZeroDivisor",
        ),
    ] {
        let src = format!("fn main(){{{body}}}");
        let e = check(src.as_bytes()).unwrap_err();
        assert_eq!(e.code, code, "{src}: {e:?}");
    }
}
