use kakoi_core::{check_all, validate};

fn accepted(body: &str) {
    let s = format!("type Port is int[1..65535];fn main(){{{body}}}");
    validate(s.as_bytes()).unwrap_or_else(|e| panic!("{s}: {e:?}"));
    check_all(s.as_bytes())
        .unwrap_or_else(|e| panic!("{s}: {e:?}"))
        .verify_source(&s)
        .unwrap();
}

fn rejects(body: &str, code: &str) {
    let s = format!("type Port is int[1..65535];fn main(){{{body}}}");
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
            "let mut x:int=0;let mut y:int=0;if(?bool){{x={a};y={b};}}else{{x={c};y={d};}}let z:int[0]=x-y;"
        );
        if let Some(code) = code {
            rejects(&body, code);
        } else {
            accepted(&body);
        }
    }
    accepted(
        "let key:int=?int[1..3];let mut flag:bool=false;if(key==2){flag=true;}if(flag){let x:int[2]=key;}",
    );
    accepted("let mut x:int=2;if(?bool){let x:int=0;print(x);}let z:int[2]=x;");
    rejects(
        "let mut x:int[1..2]=1;if(?bool){x=2;}x=3;",
        "ConstraintViolation",
    );
    rejects(
        "let mut x:int=0;if(?bool){x=1;}else{x=2;}let z:int[0]=x;",
        "ConstraintViolation",
    );
}

#[test]
fn membership_comparisons_and_short_circuit() {
    accepted(
        "let x:int=?int[0..70000];if(x in Port){let p:Port=x;}else{let n:int[0|65536..70000]=x;}",
    );
    accepted("let x:int=?int[0..70000];if(0<x&&65535>=x){let p:Port=x;}");
    accepted("let x:int=?int[0..70000];if(x<1||x>65535){}else{let p:Port=x;}");
    accepted("let x:int=?int[0..9];print(x==0||Port(x)>0,x!=0&&Port(x)>0);");
    accepted("let x:int=?int[0..9];if(!(x in int[0|3|6])){let y:int[1..2|4..5|7..9]=x;}");
    rejects("let x:int=?int[0..65535];let p:Port=x;", "MissingEvidence");
    rejects(
        "let mut x:int=?int[0..5];if(x in Port){x=0;let p:Port=x;}",
        "ConstraintViolation",
    );
    rejects(
        "let mut x:int=?int[0..5];if(x in Port){x=?int[0..5];let p:Port=x;}",
        "MissingEvidence",
    );
    rejects(
        "if(?int[0..5] in Port){let p:Port=?int[0..5];}",
        "MissingEvidence",
    );
}

#[test]
fn evidence_uses_declared_identity_and_interval_arithmetic() {
    accepted("let x:Port=?Port;let p:Port=x;let q:int[1..65535]=base(x);");
    rejects("let x:Port=?Port;let p:int=x;", "WrongType");
    rejects("let x:int=?int[0..9];let y:int[0]=x-x;", "MissingEvidence");
    accepted("let x:int=?int[0..9];let d:int=x-x;if(d in int[0]){let z:int[0]=d;}");
    accepted("let x:int=?int[0|2];let y:int[0|2]=x;");
    rejects("let x:int=?int[0|2];let y:int[0|2]=x+0;", "MissingEvidence");
    rejects(
        "let x:int=?int[1..9];if(x==2){print(1/(x-2));}",
        "ZeroDivisor",
    );
    accepted("let x:int=?int[0..5];print(7/x);");
    rejects("let x:int=?int[1..0];", "InvalidDomain");
    rejects("let x:int=?int;", "InvalidDomain");
}

#[test]
fn ranks_and_exits_remain_correlated() {
    accepted(
        "let mut x:int=0;let mut y:int=0;for(i in int[1..3]){if(?bool){x+=i;y+=i;}}let z:int[0]=x-y;",
    );
    rejects(
        "let mut x:int=0;for(i in int[1..3]){if(?bool){x+=1;}let y:int[0..2]=x;}",
        "MissingEvidence",
    );
    accepted("let x:int=?int[1..3];for(i in int[2..1]){let y:int[0]=x;}");
    rejects(
        "let x:int=?int[1..3];for(i in int[2..1]){let y:int[0]=1;}",
        "ConstraintViolation",
    );
}

#[test]
fn impossible_exits_and_failed_prerequisites() {
    accepted("let mut d:int=0;if(?bool){d=1;}print(1/d);let ok:int[1]=d;");
    accepted("let mut d:int=0;if(?bool){d=1;}let b:bool=1/d>0;let ok:int[1]=d;");
    rejects("let x:Missing=?Missing;", "UnknownType");
    let errors = validate(b"fn main(){let x:int=?int[0..2];if(x==0){let y:int[9]=1/x;print(bad,y);}else{let z:int[0]=x;}}").unwrap_err();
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
    accepted("let mut x:int=0;for(i in int[1..129]){if(?bool){x+=1;}}let y:int[0..129]=x;");
    let mut src = String::from("let mut x:int=0;");
    for i in 0..14 {
        src += &format!("if(?bool){{x+={};}}", 1 << i);
    }
    rejects(&src, "ResourceLimit");
    for prefix in ["if(true){", "for(i in int[1]){"] {
        accepted(&format!(
            "let x:bool=?bool;{}print(x==true);{}",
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
                "let x:int=?int[-2..2];if({test}){{let p:int[{yes}]=x;}}else{{let q:int[{no}]=x;}}"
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
                    "type T is int[-1..2]=>{policy};fn main(){{let t:T=?int[{lo}..{hi}];let n:int[{set}]=base(t);}}"
                );
                validate(src.as_bytes()).unwrap_or_else(|e| panic!("{src}: {e:?}"));
            }
        }
    }
}

#[test]
fn only_successful_operands_reach_later_obligations() {
    accepted("let mut d:int=0;if(?bool){d=1;}print(1/d,Port(d));");
    let errors = validate(
        b"type A is int[1];type B is int[1];fn main(){let mut n:int=0;if(?A==?B){print(1/n);}print(unknown);}",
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
    let src =
        "fn main(){print('海');let mut n:int=1;for(i in int[1..2]){if(i>1){n=n+2;}}print(n);}";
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

fn diagnostics(body: &str) -> Vec<kakoi_core::Diagnostic> {
    let src = format!("fn main(){{{body}}}");
    let errs = validate(src.as_bytes()).unwrap_err();
    assert_eq!(errs, check_all(src.as_bytes()).unwrap_err());
    errs
}

#[test]
fn successful_boolean_alternatives_keep_guard_associations() {
    accepted(
        "let x:int=?int[0..9];let ok:bool=x in Port;if(ok){let p:Port=x;}else{let n:int[0]=x;}",
    );
    accepted("let x:int=?int[0..9];let ok:bool=x>0&&x<=9;if(ok){let p:Port=x;}");
    accepted("let x:int=?int[0..9];if(true==(x in Port)){let p:Port=x;}");
    rejects(
        "let mut x:int=?int[0..9];let ok:bool=x in Port;x=?int[0..9];if(ok){let p:Port=x;}",
        "MissingEvidence",
    );
    let prefix = "let x:int=?int[0..1];let mut d:int=0;if(?bool){d=1;}print(x==0||1/d==1);";
    accepted(&format!("{prefix}if(d==0){{let y:int[0]=x;}}"));
    rejects(&format!("{prefix}if(d==0){{print(1/x);}}"), "ZeroDivisor");
}

#[test]
fn a_singleton_is_not_necessarily_a_constant() {
    for operand in ["?int[1]", "n", "n+0", "fresh"] {
        for condition in [format!("x=={operand}"), format!("{operand}==x")] {
            rejects(
                &format!(
                    "let x:int=?int[0..2];let mut n:int=1;let fresh:int=?int[1];if({condition}){{let z:int[1]=x;}}"
                ),
                "MissingEvidence",
            );
        }
    }
    accepted("let x:int=?int[0..2];let n:int=2-1;if(x==n){let z:int[1]=x;}");
}

#[test]
fn surviving_ranks_compete_by_location_before_rank() {
    let errors = diagnostics("for(i in int[0..1]){let a:int[0]=i;if(?bool){print(1/i);}}");
    assert_eq!(
        errors.iter().map(|e| e.code).collect::<Vec<_>>(),
        ["ConstraintViolation", "ZeroDivisor"]
    );
    assert_eq!(errors[0].related[0].message, "zero-based loop ranks [1]");
    assert_eq!(errors[1].related[0].message, "zero-based loop ranks [0]");
    let errors = diagnostics(
        "let b:bool=?bool;for(i in int[0..1]){if(!b&&i==1){let early:int[0]=i;}if(b&&i==0){let late:int[1]=i;}}",
    );
    assert_eq!(
        errors
            .iter()
            .map(|e| e.evidence.as_ref().unwrap().destination.as_str())
            .collect::<Vec<_>>(),
        ["early", "late"]
    );
    let errors = diagnostics("let x:int=?int[0..5];if(x==0){print(1/x);}let y:int[1..5]=x;");
    assert_eq!(errors.len(), 1);
}

#[test]
fn invalid_prerequisites_preserve_independent_checks() {
    for arm in [
        "if(missing){}",
        "if(missing){let d:int=1;}",
        "if(missing){d=1;}d=0;",
    ] {
        let errors = diagnostics(&format!("let mut d:int=0;{arm}print(1/d,?bool);"));
        assert_eq!(
            errors.iter().map(|e| e.code).collect::<Vec<_>>(),
            ["UnknownName", "ZeroDivisor"]
        );
    }
    for arm in ["if(missing){d=1;}", "if(true||missing){print(1/d);}"] {
        let errors = diagnostics(&format!("let mut d:int=0;{arm}print(?bool);"));
        assert_eq!(
            errors.iter().map(|e| e.code).collect::<Vec<_>>(),
            ["UnknownName"]
        );
    }
    let errors = diagnostics("let mut d:int=0;for(i in int[0]){print(1/i);}print(1/d,?bool);");
    assert_eq!(
        errors.iter().map(|e| e.code).collect::<Vec<_>>(),
        ["ZeroDivisor", "ZeroDivisor"]
    );
    let errors = diagnostics("let x:bool=?int[1..0];");
    assert_eq!(
        errors.iter().map(|e| e.code).collect::<Vec<_>>(),
        ["WrongType", "InvalidDomain"]
    );
    let errors = diagnostics("let x:int=?int;x=1;");
    assert_eq!(
        errors.iter().map(|e| e.code).collect::<Vec<_>>(),
        ["NotMutable", "InvalidDomain"]
    );
    rejects(
        "let b:bool=?bool;let mut x:int=0;for(i in bool){x=x;print(i);}print(1/x);",
        "ZeroDivisor",
    );
}

#[test]
fn resource_errors_preserve_the_operation_and_known_primary() {
    let src = "let mut x:int=0;for(i in int[1..13]){x=x*2;if(?bool){x+=1;}}";
    let e = diagnostics(&format!("let n:int[0]=?int[0..1];{src}"));
    assert_eq!(e[0].code, "MissingEvidence");
    let e = diagnostics(src);
    assert!(e[0].message.contains("4096"), "{e:?}");
    for extra in ["print(missing);", "print(1/0);", "print(1+false);"] {
        let e = diagnostics(&format!("{src}{extra}"));
        assert!(matches!(e[0].phase, 4..=6), "{e:?}");
    }
    let x = kakoi_core::BigInt::from(1u8) << 16384usize;
    rejects(
        &format!("let b:bool=?bool;let mut n:int={x};for(i in int[1..4100]){{n=n;}}"),
        "ResourceLimit",
    );
}

#[test]
fn repeated_failures_keep_distinct_rank_details() {
    let errors = diagnostics("for(i in int[0..2]){if(?bool){print(1/(i-i));}}");
    assert_eq!(errors.len(), 1);
    assert_eq!(
        errors[0]
            .related
            .iter()
            .map(|note| note.message.as_str())
            .collect::<Vec<_>>(),
        [
            "zero-based loop ranks [0]",
            "zero-based loop ranks [1]",
            "zero-based loop ranks [2]"
        ]
    );
}

#[test]
fn unused_draw_does_not_hide_independent_errors() {
    for body in [
        "let mut d:int=0;for(i in bool){if(false){d=1;}}print(1/d);",
        "let mut d:int=0;if(missing){for(i in int[1..0]){d=1;}}print(1/d);",
        "let mut d:int=0;if(missing){}else if(false){d=1;}print(1/d);",
        "let mut d:int=0;if(missing){if(true){}else{d=1;}}print(1/d);",
        "let mut d:int=0;for(i in int[0]){print(1/i);let y:int[1]=d;}print(1/d);",
    ] {
        let codes = |src: &str| {
            diagnostics(src)
                .into_iter()
                .map(|e| (e.code, e.phase, e.span))
                .collect::<Vec<_>>()
        };
        let reference = codes(body);
        assert!(
            reference.iter().any(|e| e.0 == "ZeroDivisor"),
            "{body}: {reference:?}"
        );
        assert_eq!(codes(&format!("{body}print(?bool);")), reference, "{body}");
    }
}

#[test]
fn repeated_missing_evidence_keeps_differing_candidates() {
    let errors = diagnostics("for(i in int[0..2]){let z:int[2]=?int[0..2]+i;}");
    assert_eq!(errors.len(), 1);
    let e = &errors[0];
    assert_eq!(e.code, "MissingEvidence");
    assert_eq!(e.evidence.as_ref().unwrap().actual, "int[0..2]");
    for i in 1..=2 {
        assert!(
            e.related
                .iter()
                .any(|n| n.message.contains(&format!("ranks [{i}]"))
                    && n.message.contains(&format!("int[{i}..{}]", i + 2))),
            "{e:?}"
        );
    }
}

#[test]
fn completed_arm_error_survives_later_incomplete_loop() {
    let limit = "let mut x:int=0;for(i in int[1..13]){x=x*2;if(?bool){x+=1;}}";
    let earlier = "let z:int[0]=?int[0..1];";
    for body in [
        format!("if(true){{{earlier}{limit}}}"),
        format!("if(?bool){{{earlier}}}else{{{limit}}}"),
    ] {
        assert_eq!(diagnostics(&body)[0].code, "MissingEvidence", "{body}");
    }
}

#[test]
fn rejected_writes_never_publish_the_successful_subset() {
    for src in [
        "let mut x:int=0;if(?bool){x=1;}let k:int[0]=x;print(1/k);",
        "let mut k:int[0..1]=1;let mut x:int=0;if(?bool){x=2;}for(i in int[0..1]){if(i==1){print(1/k);}k=x;}",
    ] {
        let e = diagnostics(src);
        assert_eq!(
            e.iter().map(|d| d.code).collect::<Vec<_>>(),
            ["MissingEvidence"]
        );
    }
    let e = diagnostics(
        "let mut x:int=0;if(?bool){x=1;}let mut d:int=0;let k:int[0]=x;print(1/k,1/d);",
    );
    assert_eq!(
        e.iter().map(|d| d.code).collect::<Vec<_>>(),
        ["MissingEvidence", "ZeroDivisor"]
    );
}

#[test]
fn resource_limits_respect_the_earliest_pending_obligation() {
    let prefix = "let mut x:int=0;for(i in int[1..12]){x=x*2;if(?bool){x+=1;}}if(?bool){let y:int[0]=?int[0..1];}";
    for tail in ["else if(?bool&&?bool){}", "else{if(?bool&&?bool){}}"] {
        assert_eq!(
            diagnostics(&format!("{prefix}{tail}"))[0].code,
            "MissingEvidence"
        );
    }
    let limit = "for(i in int[0..65536]){print(i+1);}";
    for domain in ["0", "0..1"] {
        let body = format!("for(j in int[{domain}]){{let y:int[0]=?int[0..1];{limit}}}");
        assert_eq!(diagnostics(&body)[0].code, "MissingEvidence");
    }
    let dead = "if(false){let e:int[0]=j;}for(k in int[1..0]){print(1/k);}print(true||1/j==0);";
    let body = format!("for(j in int[0..1]){{{dead}let y:int[0]=?int[0..1];{limit}}}");
    assert_eq!(diagnostics(&body)[0].code, "MissingEvidence");
    // Rank 1 could still fail at 'early', ahead of rank 0's 'late'.
    let earlier = "if(j==1){let early:int[0]=j;}";
    let later = "if(j==0){let late:int[0]=?int[0..1];}";
    let body = format!("for(j in int[0..1]){{{earlier}{later}{limit}}}");
    assert_eq!(diagnostics(&body)[0].code, "ResourceLimit");
    // On the final rank 'early' has already been checked.
    let body = format!("for(j in int[0..1]){{{earlier}{later}if(j==1){{{limit}}}}}");
    assert_eq!(diagnostics(&body)[0].code, "ConstraintViolation");
}

#[test]
fn constant_nonzero_divisors_cannot_change_an_earlier_verdict() {
    for op in ["/", "%"] {
        let body = format!(
            "for(j in int[0..1]){{print(j{op}1);let y:int[0]=?int[0..1];for(i in int[0..65536]){{print(i+1);}}}}"
        );
        assert_eq!(diagnostics(&body)[0].code, "MissingEvidence", "{body}");
    }
}

#[test]
fn exhausted_operand_does_not_reopen_completed_operations() {
    let prefix = "let mut x:int=0;for(i in int[1..12]){x=x*2;if(?bool){x+=1;}}";
    let tail = "(x/(x+1)==1/?int[0])==(?bool&&?bool)";
    for body in [
        format!("{prefix}let b:bool={tail};"),
        format!("{prefix}if({tail}){{}}"),
        format!("{prefix}print({tail});"),
    ] {
        assert_eq!(diagnostics(&body)[0].code, "ZeroDivisor", "{body}");
    }
}

#[test]
fn failed_inputs_disqualify_pending_consumers_but_not_surviving_ranks() {
    let setup = "let mut m:int=?int[2];for(i in int[1..15]){m=m*m;}";
    let costly = "m%?int[1..5000]";
    let early = "if(i==1){let c:int[2]=i;}";
    let bad = format!("let b:int[1]=1/i+{costly};");
    for body in [
        format!("let b:int[1]=1/?int[0]+{costly};"),
        format!("print(1/(1/?int[0]+{costly}));"),
        format!("for(i in int[0..1]){{{early}{bad}}}"),
        format!("for(i in int[0..1]){{{early}let b:int[1]=1/i;print({costly});}}"),
    ] {
        assert_eq!(
            diagnostics(&format!("{setup}{body}"))[0].code,
            "ZeroDivisor",
            "{body}"
        );
    }
    for arms in [
        format!("if(?bool){{{bad}}}"),
        format!("if(?bool){{}}else{{{bad}}}"),
        format!("print(?bool&&(1/i+{costly}==0));"),
    ] {
        let src = format!("{setup}for(i in int[0..1]){{{early}{arms}}}");
        assert_eq!(diagnostics(&src)[0].code, "ResourceLimit", "{src}");
    }
}

#[test]
fn failed_ranks_preserve_payloads_untouched_by_reachable_writes() {
    for prefix in [
        "if(false){d=1;}",
        "if(true){}else{d=1;}",
        "d=d;",
        "for(k in int[1..0]){d=1;}",
        "if(false){d=1;}else{let mut d:int=1;d=2;}",
    ] {
        for suffix in ["", "print(?bool);"] {
            let src = format!(
                "let mut d:int=0;for(i in int[0]){{{prefix}print(1/i);}}print(1/d);{suffix}"
            );
            let errors = diagnostics(&src);
            assert_eq!(
                errors.iter().map(|e| e.code).collect::<Vec<_>>(),
                ["ZeroDivisor", "ZeroDivisor"],
                "{src}"
            );
            assert_eq!(errors[0].related[0].message, "zero-based loop ranks [0]");
            assert!(errors[1].related.is_empty());
        }
    }
    for suffix in ["", "print(?bool);"] {
        let src = format!("let mut d:int=1;for(i in int[0]){{d=0;print(1/i);}}print(1/d);{suffix}");
        assert_eq!(diagnostics(&src).len(), 1, "{src}");
    }
}

#[test]
fn recovery_tracks_writes_reached_across_the_current_loop_invocation() {
    for suffix in ["", "print(?bool);"] {
        for (domain, guard) in [("0", "i==1"), ("-2|0", "i>0"), ("0", "i!=0&&d==0")] {
            let src = format!(
                "let mut d:int=0;for(i in int[{domain}]){{if({guard}){{d=1;}}print(1/i);}}print(1/d);{suffix}"
            );
            let errors = diagnostics(&src);
            assert_eq!(
                errors.iter().map(|e| e.code).collect::<Vec<_>>(),
                ["ZeroDivisor", "ZeroDivisor"],
                "{src}"
            );
        }
        // A real assignment on the preceding rank invalidates the exit.
        let src = format!(
            "let mut d:int=1;for(i in int[-1..0]){{if(i<0){{d=0;}}print(1/i);}}print(1/d);{suffix}"
        );
        assert_eq!(diagnostics(&src).len(), 1, "{src}");
        // The same inner statement ran on a previous invocation only.
        let src = format!(
            "for(j in int[0..1]){{let mut d:int=0;for(i in int[0]){{if(j==0){{d=1;}}print(1/(1-j));}}print(1/d);}}{suffix}"
        );
        let errors = diagnostics(&src);
        assert_eq!(
            errors.iter().map(|e| e.code).collect::<Vec<_>>(),
            ["ZeroDivisor", "ZeroDivisor"],
            "{src}"
        );
    }
}
