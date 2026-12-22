use kakoi_core::{check_all, validate};

fn accepted(body: &str) {
    let s = format!("type Port=int[1..65535];fn main(){{{body}}}");
    validate(s.as_bytes()).unwrap_or_else(|e| panic!("{s}: {e:?}"));
    // Execution has a separate capability boundary until sampling lands.
    let err = check_all(s.as_bytes()).unwrap_err();
    assert_eq!(err[0].code, "UnsupportedCore", "{s}");
}

fn rejects(body: &str, code: &str) {
    let s = format!("type Port=int[1..65535];fn main(){{{body}}}");
    let errors = validate(s.as_bytes()).unwrap_err();
    assert_eq!(errors[0].code, code, "{s}: {errors:?}");
    assert_eq!(check_all(s.as_bytes()).unwrap_err(), errors);
}

#[test]
fn correlated_join_decision_table() {
    for (a, b, c, d, code) in [
        (1, 1, 2, 2, None),
        (1, 2, 2, 1, Some("ConstraintViolation")),
        (1, 1, 2, 1, Some("MissingEvidence")),
    ] {
        let body = format!(
            "var x=0;var y=0;if(?bool){{x={a};y={b};}}else{{x={c};y={d};}}let z:int[0]=x-y;"
        );
        if let Some(code) = code {
            rejects(&body, code);
        } else {
            accepted(&body);
        }
    }
    accepted("let key=?int[1..3];var flag=false;if(key==2){flag=true;}if(flag){let x:int[2]=key;}");
    accepted("var x=2;if(?bool){let x=0;print(x);}let z:int[2]=x;");
    rejects(
        "var x:int[1..2]=1;if(?bool){x=2;}x=3;",
        "ConstraintViolation",
    );
    rejects(
        "var x=0;if(?bool){x=1;}else{x=2;}let z:int[0]=x;",
        "ConstraintViolation",
    );
}

#[test]
fn membership_comparisons_and_short_circuit() {
    accepted("let x=?int[0..70000];if(x in Port){let p:Port=x;}else{let n:int[0|65536..70000]=x;}");
    accepted("let x=?int[0..70000];if(0<x&&65535>=x){let p:Port=x;}");
    accepted("let x=?int[0..70000];if(x<1||x>65535){}else{let p:Port=x;}");
    accepted("let x=?int[0..9];print(x==0||Port(x)>0,x!=0&&Port(x)>0);");
    accepted("let x=?int[0..9];if(!(x in int[0|3|6])){let y:int[1..2|4..5|7..9]=x;}");
    rejects("let x=?int[0..65535];let p:Port=x;", "MissingEvidence");
    rejects(
        "var x=?int[0..5];if(x in Port){x=0;let p:Port=x;}",
        "ConstraintViolation",
    );
    rejects(
        "var x=?int[0..5];if(x in Port){x=?int[0..5];let p:Port=x;}",
        "MissingEvidence",
    );
    rejects(
        "if(?int[0..5] in Port){let p:Port=?int[0..5];}",
        "MissingEvidence",
    );
}

#[test]
fn evidence_uses_declared_identity_and_interval_arithmetic() {
    accepted("let x=?Port;let p:Port=x;let q:int[1..65535]=base(x);");
    rejects("let x=?Port;let p:int=x;", "WrongType");
    rejects("let x=?int[0..9];let y:int[0]=x-x;", "MissingEvidence");
    accepted("let x=?int[0..9];let d=x-x;if(d in int[0]){let z:int[0]=d;}");
    accepted("let x=?int[0|2];let y:int[0|2]=x;");
    rejects("let x=?int[0|2];let y:int[0|2]=x+0;", "MissingEvidence");
    rejects("let x=?int[1..9];if(x==2){print(1/(x-2));}", "ZeroDivisor");
    accepted("let x=?int[0..5];print(7/x);");
    rejects("let x=?int[1..0];", "InvalidDomain");
    rejects("let x=?int;", "InvalidDomain");
}

#[test]
fn ranks_and_exits_remain_correlated() {
    accepted("var x=0;var y=0;for(i in int[1..3]){if(?bool){x+=i;y+=i;}}let z:int[0]=x-y;");
    rejects(
        "var x=0;for(i in int[1..3]){if(?bool){x+=1;}let y:int[0..2]=x;}",
        "MissingEvidence",
    );
    accepted("let x=?int[1..3];for(i in int[2..1]){let y:int[0]=x;}");
    rejects(
        "let x=?int[1..3];for(i in int[2..1]){let y:int[0]=1;}",
        "ConstraintViolation",
    );
}

#[test]
fn impossible_exits_and_failed_prerequisites() {
    accepted("var d=0;if(?bool){d=1;}print(1/d);let ok:int[1]=d;");
    accepted("var d=0;if(?bool){d=1;}let b=1/d>0;let ok:int[1]=d;");
    rejects("let x=?Missing;", "UnknownType");
    let errors = validate(b"fn main(){let x=?int[0..2];if(x==0){let y:int[9]=1/x;print(bad,y);}else{let z:int[0]=x;}}").unwrap_err();
    assert_eq!(
        errors.iter().map(|d| (d.phase, d.code)).collect::<Vec<_>>(),
        [
            (4, "UnknownName"),
            (7, "ZeroDivisor"),
            (7, "ConstraintViolation")
        ]
    );
}

#[test]
fn bounded_paths_and_depth() {
    accepted("var x=0;for(i in int[1..129]){if(?bool){x+=1;}}let y:int[0..129]=x;");
    let mut src = String::from("var x=0;");
    for i in 0..14 {
        src += &format!("if(?bool){{x+={};}}", 1 << i);
    }
    rejects(&src, "ResourceLimit");
    for prefix in ["if(true){", "for(i in int[1]){"] {
        accepted(&format!(
            "let x=?bool;{}print(x==true);{}",
            prefix.repeat(62),
            "}".repeat(62)
        ));
    }
}

#[test]
fn every_comparison_in_both_directions() {
    for (op, reverse, yes, no) in [
        ("<", ">", "-2..-1", "0..2"),
        ("<=", ">=", "-2..0", "1..2"),
        (">", "<", "1..2", "-2..0"),
        (">=", "<=", "0..2", "-2..-1"),
        ("==", "==", "0", "-2..-1|1..2"),
        ("!=", "!=", "-2..-1|1..2", "0"),
    ] {
        for test in [format!("x{op}0"), format!("0{reverse}x")] {
            accepted(&format!(
                "let x=?int[-2..2];if({test}){{let p:int[{yes}]=x;}}else{{let q:int[{no}]=x;}}"
            ));
        }
    }
}

#[test]
fn compare_arithmetic_hulls_with_exhaustive_scalar_results() {
    let ranges = (-2..=2)
        .flat_map(|a| (a..=2).map(move |b| (a, b)))
        .collect::<Vec<_>>();
    for &(a, b) in &ranges {
        for &(c, d) in &ranges {
            for op in ["+", "-", "*", "/", "%"] {
                let mut results = vec![];
                for x in a..=b {
                    for y in c..=d {
                        results.push(match op {
                            "+" => x + y,
                            "-" => x - y,
                            "*" => x * y,
                            _ if y == 0 => continue,
                            "/" => x / y,
                            _ => x % y,
                        });
                    }
                }
                let expr = format!("?int[{a}..{b}]{op}?int[{c}..{d}]");
                let Some(lo) = results.iter().min() else {
                    rejects(&format!("print({expr});"), "ZeroDivisor");
                    continue;
                };
                let hi = results.iter().max().unwrap();
                accepted(&format!("let n:int[{lo}..{hi}]={expr};"));
                if lo < hi {
                    for edge in [lo, hi] {
                        rejects(&format!("let n:int[{edge}]={expr};"), "MissingEvidence");
                    }
                }
            }
        }
    }
}

#[test]
fn correction_images_cover_turns_and_gaps() {
    for policy in ["wrap", "clamp", "bounce"] {
        for lo in -8i32..=8 {
            for hi in lo..=8 {
                let image = (lo..=hi)
                    .map(|x| match policy {
                        "wrap" => (x + 1).rem_euclid(4) - 1,
                        "clamp" => x.clamp(-1, 2),
                        _ => [-1, 0, 1, 2, 1, 0][(x + 1).rem_euclid(6) as usize],
                    })
                    .collect::<std::collections::BTreeSet<_>>();
                let set = image
                    .iter()
                    .map(i32::to_string)
                    .collect::<Vec<_>>()
                    .join("|");
                let src = format!(
                    "type T=int[-1..2]=>{policy};fn main(){{let t:T=?int[{lo}..{hi}];let n:int[{set}]=base(t);}}"
                );
                validate(src.as_bytes()).unwrap_or_else(|e| panic!("{src}: {e:?}"));
            }
        }
    }
}

#[test]
fn only_successful_operands_reach_later_obligations() {
    accepted("var d=0;if(?bool){d=1;}print(1/d,Port(d));");
    let errors = validate(
        b"type A=int[1];type B=int[1];fn main(){var n=0;if(?A==?B){print(1/n);}print(unknown);}",
    )
    .unwrap_err();
    assert_eq!(
        errors.iter().map(|e| e.code).collect::<Vec<_>>(),
        ["UnknownName", "WrongType"]
    );
}

#[test]
fn executable_kir_keeps_operator_bytes_across_nested_joins() {
    use kakoi_core::ir::{Inst, Op};
    let src = "fn main(){print('海');var n=1;for(i in int[1..2]){if(i>1){n=n+2;}}print(n);}";
    let program = check_all(src.as_bytes()).unwrap();
    program.verify_source(src).unwrap();
    for (op, token) in [(Op::Gt, ">"), (Op::Add, "+")] {
        let offset = src.find(token).unwrap();
        assert!(
            program
                .0
                .iter()
                .any(|step| matches!(step.inst,Inst::Apply(k,_) if k==op)
                    && step.span == kakoi_core::Span(offset, offset + 1))
        );
    }
}
