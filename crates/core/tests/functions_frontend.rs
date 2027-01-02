use kakoi_core::{Diagnostic, Span, check_all, validate_declarations};

fn errors(source: &str) -> Vec<Diagnostic> {
    check_all(source.as_bytes()).unwrap_err()
}

fn contains(source: &str, code: &str, needle: &str) {
    let start = source.find(needle).unwrap();
    assert!(
        errors(source)
            .iter()
            .any(|d| d.code == code && d.span == Span(start, start + needle.len())),
        "{source}"
    );
}

#[test]
fn syntax_errors_point_at_the_first_unusable_token() {
    for (source, token) in [
        ("fn f(x int) {} fn main() {}", "int"),
        ("fn f(x: int,) {} fn main() {}", ")"),
        ("fn f() -> { return; } fn main() {}", "{"),
        ("fn f() { return 1 } fn main() {}", "}"),
        ("fn f() { if (true) { return } } fn main() {}", "}"),
    ] {
        contains(source, "SyntaxError", token);
    }
    assert!(check_all(b"fn main() { print(1); }").is_ok());
}

#[test]
fn all_module_names_are_registered_before_resolving_bodies() {
    let valid = "fn first(x: Later) -> Later { return second(x); } fn second(y: Later) -> Later { return first(y); } type Later is int; fn main() {}";
    assert!(check_all(valid.as_bytes()).is_ok());

    let invalid = "fn unused() { print(missing); } fn main() {}";
    contains(invalid, "UnknownName", "missing");
    let dead = "fn unused() { return; print(missing); } fn main() {}";
    contains(dead, "UnknownName", "missing");
    for source in [
        "type X is int; fn X() {} fn main() {}",
        "fn X() {} type X is int; fn main() {}",
        "fn X() {} fn X() {} fn main() {}",
        "type X is int; type X is int; fn main() {}",
        "fn print() {} fn main() {}",
        "type print is int; fn main() {}",
        "family X is A | B; type X is int; fn main() {}",
        "type X is int; family X is A | B; fn main() {}",
        "family X is A | B; fn X() {} fn main() {}",
        "family print is A | B; fn main() {}",
    ] {
        let source = if source.contains("family") {
            format!("type A is int[0]{{overflow=>evolve(B);}};type B is int[1];{source}")
        } else {
            source.to_owned()
        };
        assert_eq!(errors(&source)[0].code, "DuplicateBinding", "{source}");
    }
    contains("fn main(x: int) {}", "InvalidEntry", "main");
    contains("fn main() -> int {}", "InvalidEntry", "main");
    assert_eq!(
        errors("fn main() {} fn main() {}")[0].code,
        "DuplicateBinding"
    );
    for source in [
        "type main is int; fn main() {}",
        "family main is A | B; fn main() {}",
    ] {
        let source = if source.contains("family") {
            format!("type A is int[0]{{overflow=>evolve(B);}};type B is int[1];{source}")
        } else {
            source.to_owned()
        };
        let diagnostics = errors(&source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert_eq!(diagnostics[0].code, "DuplicateBinding");
        assert_eq!(diagnostics[0].related.len(), 1);
    }
    let diagnostics = errors("fn main() {} type main is int;");
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].code, "DuplicateBinding");
    assert_eq!(errors("family X is A | B;")[0].code, "UnknownType");
    assert!(kakoi_core::check(b"type A is int[0]{overflow=>evolve(B);};type B is int[1];family X is A | B where true; fn main() {}").is_ok());
}

#[test]
fn parameter_loop_and_local_scopes_resolve_without_module_fallback() {
    let duplicate = "fn f(x: int) { let x: int = 1; } fn main() {}";
    let later = duplicate.rfind("x: int").unwrap();
    assert!(
        errors(duplicate)
            .iter()
            .any(|d| d.code == "DuplicateBinding" && d.span == Span(later, later + 1))
    );
    let nested = "fn f(x: int) { if (true) { let x: int = 1; print(x); } for (i in int[1..2]) { print(i); } print(x); } fn main() {}";
    assert!(check_all(nested.as_bytes()).is_ok());
    let loop_duplicate = "fn f() { for (i in int[1..2]) { let i: int = 1; } } fn main() {}";
    let later = loop_duplicate.rfind("i: int").unwrap();
    assert!(
        errors(loop_duplicate)
            .iter()
            .any(|d| d.code == "DuplicateBinding" && d.span == Span(later, later + 1))
    );
    let noncallable = "fn f() { let f: int = 1; f(); } fn main() {}";
    // The later occurrence is the call site, not the binding.
    let call = noncallable.rfind("f();").unwrap();
    assert!(
        errors(noncallable)
            .iter()
            .any(|d| d.code == "InvalidOperation" && d.span == Span(call, call + 1))
    );
    let shadowed_type = "type T is int; fn f(T: int) { T(1); } fn main() {}";
    let call = shadowed_type.rfind("T(1)").unwrap();
    assert!(
        errors(shadowed_type)
            .iter()
            .any(|d| d.code == "InvalidOperation" && d.span == Span(call, call + 1))
    );
    let param = "fn f(x: int) { x = 1; } fn main() {}";
    assert!(
        errors(param)
            .iter()
            .any(|d| d.code == "NotMutable" && d.related.iter().any(|n| n.span == Span(5, 6)))
    );
    let initializer = "fn f() { let x: int = x; } fn main() {}";
    assert!(errors(initializer).iter().any(|d| d.code == "UnknownName"));
    contains(
        "fn unused() { let x: int = print; } fn main() {}",
        "InvalidOperation",
        "print",
    );
}

#[test]
fn signature_types_use_forward_graph_and_report_cycles_and_invalid_positions() {
    let forward = "fn f(x: B) -> A { return A(base(x)); } type A is B; type B is int; fn main() {}";
    assert!(check_all(forward.as_bytes()).is_ok());
    let direct = "type A is A; fn f(x: A) {} fn main() {}";
    let cycle = errors(direct);
    assert!(
        cycle
            .iter()
            .any(|d| d.code == "DependencyCycle" && d.message.contains("A"))
    );
    let mutual = "type A is B; type B is A; fn f(x: A) -> B { return x; } fn main() {}";
    let cycle = errors(mutual);
    assert!(cycle.iter().any(|d| d.code == "DependencyCycle"
        && d.message.contains("A")
        && d.message.contains("B")
        && !d.related.is_empty()));
    contains("fn f(x: Missing) {} fn main() {}", "UnknownType", "Missing");
    contains(
        "fn f() -> Missing {} fn main() {}",
        "UnknownType",
        "Missing",
    );
    contains(
        "fn f(x: void) {} fn main() {}",
        "InvalidDeclaration",
        "void",
    );
    contains(
        "fn f() -> void[0] {} fn main() {}",
        "InvalidDeclaration",
        "void",
    );
}

#[test]
fn declaration_check_validates_every_body_without_an_entry() {
    let fragment = "type T is int; fn one(x: T) -> T { return x; } fn two() { return; }";
    assert!(validate_declarations(fragment.as_bytes()).is_ok());
    let executable = errors(fragment);
    assert_eq!(executable[0].code, "InvalidEntry");
    assert_eq!(executable[0].span, Span(fragment.len(), fragment.len()));
    assert!(validate_declarations(b"type T is int;").is_ok());
    let invalid = "fn unused() -> int { return true; } fn main() {}";
    for result in [
        validate_declarations(invalid.as_bytes()),
        check_all(invalid.as_bytes()).map(drop),
    ] {
        assert!(result.unwrap_err().iter().any(|d| d.code == "WrongType"));
    }
    let unreachable = "fn unused() -> int { return 1; print(missing); }";
    assert!(
        validate_declarations(unreachable.as_bytes())
            .unwrap_err()
            .iter()
            .any(|d| d.code == "UnknownName")
    );
    for source in [
        "fn main() {}",
        "fn main(x: int) {}",
        "fn main() -> int { return 1; }",
    ] {
        let result = validate_declarations(source.as_bytes());
        assert!(
            result.is_ok() == (source == "fn main() {}"),
            "{source}: {result:?}"
        );
    }
}

#[test]
fn function_returns_are_checked_without_executing_calls() {
    for (source, code, at) in [
        ("fn f() { return 1; }", "WrongType", "1"),
        ("fn f() -> int { return; }", "WrongType", "return"),
        ("fn f() -> int { return true; }", "WrongType", "true"),
        (
            "fn f(x: bool) -> int { if (x) { return 1; } }",
            "MissingReturn",
            "}",
        ),
        (
            "type A is int; type B is int; fn f(x: B) -> A { return x; }",
            "WrongType",
            "x",
        ),
        (
            "fn f() -> int { for (i in int[1..0]) { return i; } }",
            "MissingReturn",
            "}",
        ),
        (
            "fn f() -> int { for (i in int) { return i; } }",
            "InvalidDomain",
            "for",
        ),
    ] {
        let diagnostics = validate_declarations(source.as_bytes()).unwrap_err();
        let start = source.rfind(at).unwrap();
        assert!(
            diagnostics
                .iter()
                .any(|d| d.code == code && d.span == Span(start, start + at.len())),
            "{source}: {diagnostics:?}"
        );
    }
    for source in [
        "fn f() -> int { if (true) { return 1; } else { return 2; } }",
        "fn f() -> int { if (false) { print(2); } else if (true) { return 1; } }",
        "fn f() -> int { for (i in int[1..9]) { return i; } }",
        "fn f() { return; }",
        "fn a() -> int { return b(); } fn b() -> int { return a(); }",
    ] {
        assert!(validate_declarations(source.as_bytes()).is_ok(), "{source}");
    }
}

#[test]
fn failed_operands_do_not_create_dependent_call_errors() {
    for source in [
        "fn f(x: int) -> int { return x; } fn g() -> int { return f(missing); }",
        "type T is int; fn g() -> bool { return T(missing); }",
        "fn f(x: Missing) -> int { return x; } fn g() -> int { return f(1); }",
    ] {
        let diagnostics = validate_declarations(source.as_bytes()).unwrap_err();
        assert!(
            diagnostics
                .iter()
                .any(|d| matches!(d.code, "UnknownName" | "UnknownType"))
        );
        assert!(
            diagnostics
                .iter()
                .all(|d| d.code != "WrongArity" && d.code != "WrongType"),
            "{source}: {diagnostics:?}"
        );
    }
}

#[test]
fn declaration_check_rejects_unsupported_and_closed_errors_in_uncalled_bodies() {
    for source in ["fn f() { print(3?bool); }", "fn main() { print(3?bool); }"] {
        assert!(validate_declarations(source.as_bytes()).is_ok(), "{source}");
    }
    for source in [
        "fn f() { let x: int = 1 / (1 - 1); }",
        "fn f() { return; print(1 / 0); }",
    ] {
        let errors = validate_declarations(source.as_bytes()).unwrap_err();
        assert!(
            errors.iter().any(|d| d.code == "ZeroDivisor"),
            "{source}: {errors:?}"
        );
    }
}

#[test]
fn declaration_check_preserves_metadata_names_and_checks_domain_eligibility() {
    for (source, code) in [
        (
            "type T is int[1..2]; fn f()->int { return T::min; }",
            "WrongType",
        ),
        (
            "type T is int[1..2]; fn f()->int { return T::max; }",
            "WrongType",
        ),
        (
            "type E is int[1..0]; fn f() { print(E::min); }",
            "InvalidDomain",
        ),
        ("fn f() { print(int::size); }", "InvalidDomain"),
        (
            "type C is char; fn f() { print(C::size); }",
            "UnsupportedCore",
        ),
        ("fn f() { let x:int=?int; }", "InvalidDomain"),
        ("fn f() { let x:int=?int[1..0]; }", "InvalidDomain"),
        ("fn f() { for (i in int) { print(i); } }", "InvalidDomain"),
    ] {
        let diagnostics = validate_declarations(source.as_bytes()).unwrap_err();
        assert!(
            diagnostics.iter().any(|d| d.code == code),
            "{source}: {diagnostics:?}"
        );
    }
    for source in [
        "type T is int[1..2]; fn f()->T { return T::min; }",
        "type T is int[1..2]; fn f()->int { return T::size; }",
        "fn f() { let x:bool=?bool; for (i in int[1..0]) { print(i); } }",
    ] {
        assert!(validate_declarations(source.as_bytes()).is_ok(), "{source}");
    }
}

#[test]
fn declaration_check_preserves_nominal_identity_through_boolean_and_compound_operations() {
    for source in [
        "type A is bool; fn f(a:A)->bool { return !a; }",
        "type A is bool; fn f(a:A)->bool { return a && true; }",
        "type A is bool; type B is bool; fn f(a:A,b:B)->bool { return a && b; }",
        "type A is int; type B is int; fn f(a:A,b:B) { let mut x:A=a; x+=b; }",
        "type A is int; fn f(a:A) { let mut x:int=1; x+=a; }",
    ] {
        let diagnostics = validate_declarations(source.as_bytes()).unwrap_err();
        assert!(
            diagnostics.iter().any(|d| d.code == "WrongType"),
            "{source}: {diagnostics:?}"
        );
    }
    for source in [
        "type A is bool; fn f(a:A)->A { return !a; }",
        "type A is bool; fn f(a:A)->A { return a && true; }",
        "type A is int; fn f(a:A) { let mut x:A=a; x+=1; }",
    ] {
        assert!(validate_declarations(source.as_bytes()).is_ok(), "{source}");
    }
}

#[test]
fn return_analysis_uses_only_surviving_paths() {
    for source in [
        "fn f(b:bool)->int { if(b){return 1;} if(!b){return 2;} }",
        "fn f()->int { if(1==1){return 1;} }",
        "fn f(x:int[1..10])->int { if(x<4){return 1;} if(x>=4){return 2;} }",
        "fn f()->int { for(i in int[1..999999999999999]){if(i==1){return i;}} }",
        "fn f()->int { for(i in int[1..3]){if(i==3){return i;}} }",
    ] {
        assert!(validate_declarations(source.as_bytes()).is_ok(), "{source}");
    }
    for source in [
        "fn f(b:bool)->int { if(b){return 1;} if(b){return 2;} }",
        "fn f()->int { if(false){return 2;} }",
        "fn f()->int { for(i in int[1..2]){if(i==3){return i;}} }",
    ] {
        let at = source.rfind('}').unwrap();
        for errors in [
            errors(source),
            validate_declarations(source.as_bytes()).unwrap_err(),
        ] {
            assert_eq!(errors.len(), 1, "{source}: {errors:?}");
            let d = &errors[0];
            assert_eq!(
                (d.phase, d.code, d.span),
                (7, "MissingReturn", Span(at, at + 1))
            );
        }
    }
}

#[test]
fn check_calls_in_main_and_keep_each_candidate_span() {
    let source = "/*海*/ fn f(x:int,y:int){} fn main(){f(true,(false)); f();}";
    for diagnostics in [
        errors(source),
        validate_declarations(source.as_bytes()).unwrap_err(),
    ] {
        assert_eq!(diagnostics.len(), 3, "{diagnostics:?}");
        for (d, (text, code)) in diagnostics.iter().zip([
            ("true", "WrongType"),
            ("(false)", "WrongType"),
            ("f", "WrongArity"),
        ]) {
            let pos = source.rfind(text).unwrap();
            assert_eq!((d.code, d.span), (code, Span(pos, pos + text.len())));
        }
    }
    for source in [
        "fn f(){} fn main(){ print(f()); }",
        "fn f(x:int){} fn main(){ f(true); }",
        "fn f(x:int){} fn main(){ f(1,2); }",
    ] {
        let a = errors(source);
        let b = validate_declarations(source.as_bytes()).unwrap_err();
        assert_eq!(a, b, "{source}");
        assert_eq!(a[0].phase, 5);
    }
}

#[test]
fn conflicts_do_not_publish_signatures_or_local_types() {
    for source in [
        "fn f(x:int){} fn f(){} fn g(){f(); print(missing);}",
        "fn g(x:int,x:bool)->bool {print(missing); return x;}",
        "fn g()->bool {let x:int=1; let x:bool=true; print(missing); return x;}",
    ] {
        let ds = validate_declarations(source.as_bytes()).unwrap_err();
        let codes: Vec<_> = ds.iter().map(|d| d.code).collect();
        assert_eq!(codes, ["DuplicateBinding", "UnknownName"], "{source}");
    }
}

#[test]
fn closed_operations_and_domain_errors_match_in_both_modes() {
    for (source, code) in [
        ("fn f(){print(?int[1..]);}", "InvalidDomain"),
        ("fn f(){for(i in int[..1]){}}", "InvalidDomain"),
        ("fn f(){let x:int[1..2]=3;}", "ConstraintViolation"),
        ("fn f(){let mut x:int[1..2]=1; x=3;}", "ConstraintViolation"),
        ("type T is int[1]; fn f(){T(3);}", "ConstraintViolation"),
        ("type T is int[0]; fn f(){print(1/T::min);}", "ZeroDivisor"),
        (
            "type T is int[0..2]=>wrap; fn f(){print(1/T(3));}",
            "ZeroDivisor",
        ),
    ] {
        for ds in [
            errors(source),
            validate_declarations(source.as_bytes()).unwrap_err(),
        ] {
            assert_eq!(ds[0].code, code, "{source}: {ds:?}");
        }
    }
    let big = "340282366920938463463374607431768211456";
    let bad = format!("fn f(){{return; print(1%({big}-{big}));}}");
    let pos = bad.find('%').unwrap();
    let ds = validate_declarations(bad.as_bytes()).unwrap_err();
    assert_eq!(ds[0].code, "ZeroDivisor");
    assert_eq!(ds[0].span, Span(pos, pos + 1));
    let good = format!("fn f(){{print(1/({big}-1));}}");
    assert!(validate_declarations(good.as_bytes()).is_ok());
}

#[test]
fn main_only_checks_precede_lowering_gaps() {
    for (source, code) in [
        ("fn main(){main(1);}", "WrongArity"),
        ("fn main(){print(main());}", "InvalidOperation"),
        ("fn main(){if(true){return 1;}}", "WrongType"),
    ] {
        let ds = errors(source);
        assert_eq!(ds[0].code, code, "{source}");
        assert_eq!(ds, validate_declarations(source.as_bytes()).unwrap_err());
    }
    let valid = "fn main(){main();}";
    assert!(validate_declarations(valid.as_bytes()).is_ok());
    assert!(check_all(valid.as_bytes()).is_ok());
}

#[test]
fn immutable_facts_and_declared_writes_observe_lexical_scope() {
    for (source, code) in [
        (
            "fn unused() { let z: int = 0; let n: int = z; return; print(1 / n); }",
            "ZeroDivisor",
        ),
        (
            "fn unused() { let z: int = 0; if (true) { let z: int = 1; } print(1 / z); }",
            "ZeroDivisor",
        ),
        (
            "type T is int[0..1]=>wrap; fn f(){let z:T=T(1)+1; print(1/z);}",
            "ZeroDivisor",
        ),
        (
            "type T is int[1]; fn unused() { let x: T = T(1) + 1; }",
            "ConstraintViolation",
        ),
        (
            "type T is int[1]; fn unused() { print(T(1) + 1); }",
            "ConstraintViolation",
        ),
    ] {
        assert_eq!(errors(source)[0].code, code, "{source}");
        let ds = validate_declarations(source.as_bytes()).unwrap_err();
        assert_eq!(ds[0].code, code, "{source}");
    }
    for source in [
        "fn f(){let mut x:int=?int[0..1]; x=4;}",
        "fn f(n:int[0..1]){let mut x:int=n; x=4;}",
        "fn f(){let z:int=0; if(true){let z:int=1; print(1/z);}}",
        "fn f(){let z:int=0; for(z in int[1..2]){print(1/z);}}",
        "fn f(){let mut x:int=0; x=1; let n:int=x; print(1/n);}",
        "type T is int[1]; fn f(){print(base(T(1)+1));}",
    ] {
        assert!(validate_declarations(source.as_bytes()).is_ok(), "{source}");
        assert_eq!(errors(source)[0].code, "InvalidEntry", "{source}");
    }
}

#[test]
fn recovery_keeps_independent_names_without_dependent_returns() {
    for (source, code) in [
        ("fn main(){if(true){return lost;}}", "UnknownName"),
        ("fn f(){} fn main(){return lost;}", "UnknownName"),
        ("fn f(){return lost;}", "UnknownName"),
        ("fn f(){for(i in array<lost>){}}", "UnknownType"),
        ("fn main(){for(i in array<lost>){}}", "UnknownType"),
    ] {
        let start = source.find("lost").unwrap();
        for ds in [
            errors(source),
            validate_declarations(source.as_bytes()).unwrap_err(),
        ] {
            assert_eq!(ds.len(), 1, "{source}: {ds:?}");
            assert_eq!((ds[0].code, ds[0].span), (code, Span(start, start + 4)));
        }
    }
}

#[test]
fn closed_compound_writes_check_the_destination_in_uncalled_functions() {
    for source in [
        "fn f(){let mut x:int[1]=1;x+=1;}",
        "type T is int[1]; fn f(){let mut x:T=T(1);x+=1;}",
        "fn f(){let mut x:int[1]=1;if(true){print(1);}x+=1;}",
    ] {
        for result in [
            check_all(source.as_bytes()).map(drop),
            validate_declarations(source.as_bytes()),
        ] {
            let diagnostics = result.unwrap_err();
            assert!(
                diagnostics.iter().any(|d| d.code == "ConstraintViolation"),
                "{source}: {diagnostics:?}"
            );
        }
    }
    assert!(validate_declarations(b"fn f(){let mut x:int[1]=1;x+=0;}").is_ok());
    assert!(
        validate_declarations(b"type T is int[0..1]=>wrap;fn f(){let mut x:T=T(1);x+=1;}").is_ok()
    );
    assert!(validate_declarations(b"fn f(){let mut x:int[1]=1;if(?bool){x=1;}x+=0;}").is_ok());
}

#[test]
fn compound_writes_use_reachable_values_and_finalize_each_step() {
    for source in [
        "fn f(){let mut x:int[1]=1; x+=1;}",
        "fn f()->int{let mut x:int[1]=1; x+=1; return x;}",
        "fn f(){let mut x:int[0..1]=0; x=1; x+=1;}",
        "fn f(){let mut x:int[0..1]=0; for(i in int[1..2]){x+=1;}}",
        "fn f(b:bool){let mut x:int[0..1]=0; if(b){return;} else {x=1;} x+=1;}",
    ] {
        let at = source.find("x+=").unwrap();
        let ds = validate_declarations(source.as_bytes()).unwrap_err();
        assert_eq!(errors(source), ds, "{source}");
        assert_eq!(ds.len(), 1, "{source}: {ds:?}");
        assert_eq!(ds[0].code, "ConstraintViolation");
        assert_eq!((ds[0].phase, ds[0].span), (7, Span(at, at + 1)));
    }
    let entry = b"fn main(){let mut x:int[1]=1; x+=1;}";
    let ds = validate_declarations(entry).unwrap_err();
    assert_eq!(ds[0].code, "ConstraintViolation");
    for source in [
        "type T is int[0..1]=>wrap; fn f(){let mut x:T=1; x+=1; let z:int[0]=base(x);}",
        "fn f(){let mut x:int[1]=1; if(false){x+=1;} for(i in int[1..0]){x+=1;}}",
        "fn f(){let mut x:int[1]=1; return; x+=1;}",
        "fn f(b:bool){let mut x:int[0..1]=0; if(b){x=1; return;} x+=1;}",
    ] {
        assert!(validate_declarations(source.as_bytes()).is_ok(), "{source}");
        assert_eq!(errors(source)[0].code, "InvalidEntry", "{source}");
    }
}

#[test]
fn declaration_diagnostics_retain_every_failing_rank() {
    let source = "fn f(){for(i in int[0..2]){let z:int[2]=?int[0..2]+i;}}";
    let ds = validate_declarations(source.as_bytes()).unwrap_err();
    assert_eq!(ds, errors(source));
    assert_eq!(ds.len(), 1);
    assert_eq!(ds[0].code, "MissingEvidence");
    assert_eq!(ds[0].related.len(), 3);
    for i in 0..3 {
        let (ranks, evidence) = ds[0].related_details(i);
        assert_eq!(ranks, &[i as u32]);
        if i > 0 {
            assert_eq!(evidence.unwrap().actual, format!("int[{i}..{}]", i + 2));
        }
    }
}
