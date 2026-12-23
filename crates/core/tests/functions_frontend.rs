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
    let valid = "fn first(x: Later) -> Later { return second(x); } fn second(y: Later) -> Later { return first(y); } type Later = int; fn main() {}";
    let result = errors(valid);
    assert_eq!(result.len(), 1, "{result:?}");
    assert_eq!(result[0].code, "UnsupportedCore"); // Lowering follows in #108–#113.

    let invalid = "fn unused() { print(missing); } fn main() {}";
    contains(invalid, "UnknownName", "missing");
    let dead = "fn unused() { return; print(missing); } fn main() {}";
    contains(dead, "UnknownName", "missing");
    for source in [
        "type X = int; fn X() {} fn main() {}",
        "fn X() {} type X = int; fn main() {}",
        "fn X() {} fn X() {} fn main() {}",
        "type X = int; type X = int; fn main() {}",
        "fn print() {} fn main() {}",
        "type print = int; fn main() {}",
        "family X = A | B; type X = int; fn main() {}",
        "type X = int; family X = A | B; fn main() {}",
        "family X = A | B; fn X() {} fn main() {}",
        "family print = A | B; fn main() {}",
    ] {
        assert_eq!(errors(source)[0].code, "DuplicateBinding", "{source}");
    }
    contains("fn main(x: int) {}", "InvalidEntry", "main");
    contains("fn main() -> int {}", "InvalidEntry", "main");
    assert_eq!(
        errors("fn main() {} fn main() {}")[0].code,
        "DuplicateBinding"
    );
    for source in [
        "type main = int; fn main() {}",
        "family main = A | B; fn main() {}",
    ] {
        let diagnostics = errors(source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert_eq!(diagnostics[0].code, "DuplicateBinding");
        assert_eq!(diagnostics[0].related.len(), 1);
    }
    let diagnostics = errors("fn main() {} type main = int;");
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].code, "DuplicateBinding");
    assert_eq!(errors("family X = A | B;")[0].code, "UnsupportedExtension");
    contains(
        "family X = A | B where true; fn main() {}",
        "UnsupportedExtension",
        "family",
    );
}

#[test]
fn parameter_loop_and_local_scopes_resolve_without_module_fallback() {
    let duplicate = "fn f(x: int) { let x = 1; } fn main() {}";
    let later = duplicate.rfind("x =").unwrap();
    assert!(
        errors(duplicate)
            .iter()
            .any(|d| d.code == "DuplicateBinding" && d.span == Span(later, later + 1))
    );
    let nested = "fn f(x: int) { if (true) { let x = 1; print(x); } for (i in int[1..2]) { print(i); } print(x); } fn main() {}";
    assert!(errors(nested).iter().all(|d| d.code == "UnsupportedCore"));
    let loop_duplicate = "fn f() { for (i in int[1..2]) { let i = 1; } } fn main() {}";
    let later = loop_duplicate.rfind("i =").unwrap();
    assert!(
        errors(loop_duplicate)
            .iter()
            .any(|d| d.code == "DuplicateBinding" && d.span == Span(later, later + 1))
    );
    let noncallable = "fn f() { let f = 1; f(); } fn main() {}";
    // The later occurrence is the call site, not the binding.
    let call = noncallable.rfind("f();").unwrap();
    assert!(
        errors(noncallable)
            .iter()
            .any(|d| d.code == "InvalidOperation" && d.span == Span(call, call + 1))
    );
    let shadowed_type = "type T = int; fn f(T: int) { T(1); } fn main() {}";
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
    let initializer = "fn f() { let x = x; } fn main() {}";
    assert!(errors(initializer).iter().any(|d| d.code == "UnknownName"));
    contains(
        "fn unused() { let x = print; } fn main() {}",
        "InvalidOperation",
        "print",
    );
}

#[test]
fn signature_types_use_forward_graph_and_report_cycles_and_invalid_positions() {
    let forward = "fn f(x: B) -> A { return A(base(x)); } type A = B; type B = int; fn main() {}";
    assert!(errors(forward).iter().all(|d| d.code == "UnsupportedCore"));
    let direct = "type A = A; fn f(x: A) {} fn main() {}";
    let cycle = errors(direct);
    assert!(
        cycle
            .iter()
            .any(|d| d.code == "DependencyCycle" && d.message.contains("A"))
    );
    let mutual = "type A = B; type B = A; fn f(x: A) -> B { return x; } fn main() {}";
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
    let fragment = "type T = int; fn one(x: T) -> T { return x; } fn two() { return; }";
    assert!(validate_declarations(fragment.as_bytes()).is_ok());
    let executable = errors(fragment);
    assert_eq!(executable[0].code, "UnsupportedCore");
    assert!(validate_declarations(b"type T = int;").is_ok());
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
        ("fn f() { return 1; }", "WrongType", "return"),
        ("fn f() -> int { return; }", "WrongType", "return"),
        ("fn f() -> int { return true; }", "WrongType", "return"),
        (
            "fn f(x: bool) -> int { if (x) { return 1; } }",
            "InvalidOperation",
            "fn f",
        ),
        (
            "type A = int; type B = int; fn f(x: B) -> A { return x; }",
            "WrongType",
            "return",
        ),
        (
            "fn f() -> int { for (i in int[1..0]) { return i; } }",
            "InvalidOperation",
            "fn f",
        ),
        (
            "fn f() -> int { for (i in int) { return i; } }",
            "InvalidOperation",
            "fn f",
        ),
    ] {
        let diagnostics = validate_declarations(source.as_bytes()).unwrap_err();
        let start = source.find(at).unwrap() + usize::from(at == "fn f") * 3;
        assert!(
            diagnostics
                .iter()
                .any(|d| d.code == code && d.span.0 == start),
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
        "type T = int; fn g() -> bool { return T(missing); }",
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
        let errors = validate_declarations(source.as_bytes()).unwrap_err();
        assert!(
            errors.iter().any(|d| d.code == "UnsupportedCore"),
            "{source}: {errors:?}"
        );
    }
    for source in [
        "fn f() { let x = 1 / (1 - 1); }",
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
            "type T=int[1..2]; fn f()->int { return T::min; }",
            "WrongType",
        ),
        (
            "type T=int[1..2]; fn f()->int { return T::max; }",
            "WrongType",
        ),
        (
            "type E=int[1..0]; fn f() { print(E::min); }",
            "InvalidDomain",
        ),
        ("fn f() { print(int::size); }", "InvalidDomain"),
        ("type C=char; fn f() { print(C::size); }", "UnsupportedCore"),
        ("fn f() { let x=?int; }", "InvalidDomain"),
        ("fn f() { let x=?int[1..0]; }", "InvalidDomain"),
        ("fn f() { for (i in int) { print(i); } }", "InvalidDomain"),
    ] {
        let diagnostics = validate_declarations(source.as_bytes()).unwrap_err();
        assert!(
            diagnostics.iter().any(|d| d.code == code),
            "{source}: {diagnostics:?}"
        );
    }
    for source in [
        "type T=int[1..2]; fn f()->T { return T::min; }",
        "type T=int[1..2]; fn f()->int { return T::size; }",
        "fn f() { let x=?bool; for (i in int[1..0]) { print(i); } }",
    ] {
        assert!(validate_declarations(source.as_bytes()).is_ok(), "{source}");
    }
}

#[test]
fn declaration_check_preserves_nominal_identity_through_boolean_and_compound_operations() {
    for source in [
        "type A=bool; fn f(a:A)->bool { return !a; }",
        "type A=bool; fn f(a:A)->bool { return a && true; }",
        "type A=bool; type B=bool; fn f(a:A,b:B)->bool { return a && b; }",
        "type A=int; type B=int; fn f(a:A,b:B) { var x:A=a; x+=b; }",
        "type A=int; fn f(a:A) { var x:int=1; x+=a; }",
    ] {
        let diagnostics = validate_declarations(source.as_bytes()).unwrap_err();
        assert!(
            diagnostics.iter().any(|d| d.code == "WrongType"),
            "{source}: {diagnostics:?}"
        );
    }
    for source in [
        "type A=bool; fn f(a:A)->A { return !a; }",
        "type A=bool; fn f(a:A)->A { return a && true; }",
        "type A=int; fn f(a:A) { var x:A=a; x+=1; }",
    ] {
        assert!(validate_declarations(source.as_bytes()).is_ok(), "{source}");
    }
}
