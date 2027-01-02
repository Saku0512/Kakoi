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
        "fn main(){let mut x:int=0; for(i in int[1..3]){x+=i;} let exact:int[6]=x;print(exact);}",
        "6\n",
    );
    run(
        "fn main(){let mut x:int[0..1]=0;for(i in int[99]){x+=1;}print(x);}",
        "1\n",
    );
}

#[test]
fn empty_preserves_state_but_checks_closed_obligations() {
    run(
        "fn main(){let mut x:int=3;for(i in int[2..1]){x=7;print(1/(i-i));}let y:int[3]=x;print(y);}",
        "3\n",
    );
    for (body, code) in [
        ("let v:int[1]=0;", "ConstraintViolation"),
        ("print(1/0);", "ZeroDivisor"),
        ("i=1;", "NotMutable"),
        ("print(i+false);", "InvalidOperation"),
        ("let i:int=0;", "DuplicateBinding"),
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
    let src = b"type A is int[1];type B is int[1];fn main(){for(i in A){let v:B=i;}}";
    assert_eq!(check(src).unwrap_err().code, "WrongType");
    run(
        "type A is int[2|1|5];fn main(){for(i in A){let v:A=i;print(base(v));}}",
        "1\n2\n5\n",
    );
}

#[test]
fn first_middle_last_and_nested_obligations() {
    for n in [1, 3, 5] {
        let src =
            format!("fn main(){{let mut x:int=0;for(i in int[1..5]){{x+=1;print(1/(x-{n}));}}}}");
        let e = check(src.as_bytes()).unwrap_err();
        assert_eq!(
            (e.code, e.phase, e.span.0),
            ("ZeroDivisor", 7, src.find('/').unwrap())
        );
    }
    let src = "fn main(){let mut x:int[0..4]=0;for(i in int[1..2]){for(j in int[1..3]){x+=1;}}}";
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
        let tag:string="ok"; let mut x:int=4; let mut y:int=0;
        for(i in int[1..3]){
            for(j in int[-2|1..2]){
                if(i==2 && j==1){x+=10;}else{y+=i;}
                if(j==1){let x:int=x+1;print(tag,x);}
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
    let src = format!("fn main(){{let mut v:int=0;for(i in int[0..{end}]){{v+=1;}}}}");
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
    let src = b"fn main(){print(?bool);let mut x:int=0;for(i in int[1..3]){x+=i;}let y:int[6]=x;}";
    check(src).unwrap().verify().unwrap();
    let src = b"fn main(){let mut x:int=0;for(i in bool){x=1;}print(1/x);}";
    run(std::str::from_utf8(src).unwrap(), "1\n");
}

#[test]
fn failed_prerequisites_never_reuse_retired_registers() {
    for expr in ["unknown", "?int[1..0]", "true"] {
        let src = format!(
            "fn main(){{let mut x:int={expr};for(i in int[1..3]){{print(x);x=i;}}print(x);}}"
        );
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
            "type X is int[-15..15]=>clamp;fn main(){{let mut x:X={seed};
            for(i in int[0..2|-3..-2|5|1]){{if(x<0||i==2){{x+=i;}}else{{x=x-i;}}print(i,x);}}
            let exact:int[{x}]=base(x);}}"
        );
        run(&src, &expected);
    }
}

#[test]
fn known_binders_keep_structural_checks_even_without_enumeration() {
    for (ty, expr) in [
        ("int", "i+false"),
        ("int[1..]", "i+false"),
        ("int[1..3 step 2]", "i+false"),
        ("bool", "i+1"),
        ("char", "i+1"),
        ("string", "i-1"),
    ] {
        let src = format!("fn main(){{for(i in {ty}){{print({expr});}}}}");
        let e = check(src.as_bytes()).unwrap_err();
        assert_eq!((e.code, e.phase), ("InvalidOperation", 5), "{src}");
    }
    let src = b"type A is int;type B is int;fn main(){for(i in A){let v:B=i;}}";
    assert_eq!(check(src).unwrap_err().code, "WrongType");
}

#[test]
fn incomplete_slots_do_not_hide_later_rank_errors() {
    for (decl, stmt) in [
        ("let mut x:int=?int[1..2];", ""),
        ("let mut x:int=?int[1..2];", "x=i;"),
        ("let mut x:int=0;", "x=?int[1..2];"),
        ("let mut x:int=0;", "let other:int[1..3 step 2]=1;"),
    ] {
        let src = format!("fn main(){{{decl}for(i in int[1..3]){{{stmt}let y:int[1..2]=i;}}}}");
        let e = check(src.as_bytes()).unwrap_err();
        assert_eq!((e.code, e.phase), ("ConstraintViolation", 7), "{src}");
        assert_eq!(e.evidence.unwrap().actual, "3");
    }
}

#[test]
fn nested_loops_do_not_invent_writes_under_uncertain_guards() {
    for body in [
        "print(i);",
        "let x:int=3;print(x);",
        "let mut x:int=1;x+=i;",
        "for(x in int[2]){print(x);}",
        "if(false){x=5;}",
        "for(j in int[1..0]){x=5;}",
        "x=x;",
    ] {
        let src = format!(
            "fn main(){{let mut x:int=0;if(?bool){{for(i in int[1..2]){{{body}}}}}print(1/x);}}"
        );
        assert_eq!(
            check(src.as_bytes()).unwrap_err().code,
            "ZeroDivisor",
            "{src}"
        );
    }
    let src =
        b"fn main(){let mut x:int=0;if(?bool){for(i in int[1..2]){x=i;let x:int=1;}}print(1/x);}";
    check(src).unwrap().verify().unwrap();
}

#[test]
fn unrelated_slots_do_not_exhaust_the_loop_budget() {
    use std::fmt::Write;
    let mut vars = String::new();
    for i in 0..1100 {
        write!(vars, "let mut v{i}:int={i};").unwrap();
    }
    let src = format!("fn main(){{{vars}for(i in int[1..1000]){{v0+=i;}} print(v0,v1099);}}");
    run(&src, "500500 1099\n");
    let p = check(src.as_bytes()).unwrap();
    assert!(p.0.iter().filter(|s| matches!(s.inst, Inst::Param)).count() < 20);
}

#[test]
fn eligibility_follows_named_bases_and_keeps_feature_gaps_separate() {
    for (ty, code) in [
        ("All[1..]", "InvalidDomain"),
        ("Sparse[..5]", "InvalidDomain"),
        ("All['a'..]", "InvalidDeclaration"),
        ("string", "InvalidDomain"),
        ("string[len:2]", "ResourceLimit"),
    ] {
        let src = format!(
            r"type All is int;type Sparse is int \ int[3];type Bounded is int[1..3];fn main(){{for(i in {ty}){{print(i);}}}}"
        );
        assert_eq!(check(src.as_bytes()).unwrap_err().code, code, "{src}");
    }
    run(
        "type Bounded is int[1..3];fn main(){for(i in Bounded[1..]){print(i);}}",
        "1\n2\n3\n",
    );
    run(
        "type Bounded is int[1..3];fn main(){for(i in Bounded[1..3 step 2]){print(i);}}",
        "1\n3\n",
    );
}

#[test]
fn failed_extended_domain_still_checks_independent_names() {
    let src = b"fn main(){for(i in Missing[1..]){print(lost);}}";
    let errors = check_all(src).unwrap_err();
    assert_eq!(
        errors.iter().map(|e| e.code).collect::<Vec<_>>(),
        ["UnknownType", "UnknownName"]
    );
}

#[test]
fn replay_keeps_aliases_and_assignments_before_shadowing() {
    run(
        "fn main(){let mut x:int=0;let old:int=x;let mut y:int=x;
        for(i in int[1..3]){
            if(i<3){for(j in int[1..2]){x+=i;let x:int=j;y+=x;}}
            else{let x:int=i;print(x);}
        }
        let exact:int[6]=x;print(old,exact,y);}",
        "3\n0 6 6\n",
    );
}

#[test]
fn unavailable_enumeration_distinguishes_self_writes_from_aliases() {
    for ty in ["bool", "int[1..3 step 2]"] {
        let same = format!("fn main(){{let mut x:int=0;for(i in {ty}){{x=x;}}print(1/x);}}");
        assert_eq!(check(same.as_bytes()).unwrap_err().code, "ZeroDivisor");
        // Initially x and y share a register, but the second rank can copy 1.
        let alias = format!(
            "fn main(){{let mut z:int=0;let mut x:int=z;let mut y:int=x;for(i in {ty}){{x=y;y=1;}}print(1/x);}}"
        );
        run(&alias, "1\n");
    }
}

#[test]
fn uncertain_nested_write_cannot_restore_an_entry_fact() {
    let src =
        b"fn main(){let mut x:int=0;if(?bool){for(i in int[1..2]){if(?bool){x=1;}}}print(1/x);}";
    check(src).unwrap().verify().unwrap();
}

#[test]
fn definite_return_stops_replay_but_keeps_closed_checks() {
    for (tail, code) in [("", None), ("print(1/0);", Some("ZeroDivisor"))] {
        let src = format!(
            "fn main(){{for(i in int[1..100000]){{if(i==2){{return;}}print(1/(3-i));}}{tail}}}"
        );
        match code {
            Some(code) => assert_eq!(check(src.as_bytes()).unwrap_err().code, code),
            None => {
                let mut output = Vec::new();
                check(src.as_bytes())
                    .unwrap()
                    .interpret(&mut output)
                    .unwrap();
                assert_eq!(output, b"0\n");
            }
        }
    }
}

#[test]
fn cursor_replay_counts_toward_the_integer_budget() {
    let lo = kakoi_core::BigInt::from(1u8) << 16384usize;
    let hi = &lo + 4100u32;
    let src = format!("fn main(){{for(i in int[{lo}..{hi}]){{let alias:int=i;}}}}");
    assert_eq!(
        check(src.as_bytes()).err().map(|e| e.code),
        Some("ResourceLimit")
    );
}

#[test]
fn carried_replay_counts_toward_the_integer_budget() {
    let x = kakoi_core::BigInt::from(1u8) << 16384usize;
    let src = format!("fn main(){{let mut x:int={x};for(i in int[1..4100]){{x=x;}}}}");
    assert_eq!(
        check(src.as_bytes()).err().map(|e| e.code),
        Some("ResourceLimit")
    );
}

#[test]
fn missing_output_does_not_hide_an_unchanged_sibling() {
    let src = b"fn main(){let mut x:int=0;let mut z:int=?int[1..2];
        if(?bool){for(i in int[1..2]){x=x;z=?int[1..2];}}print(1/x);}";
    assert_eq!(check(src).unwrap_err().code, "ZeroDivisor");
}
