use kakoi_core::{check, check_all};

fn errors(source: &str, expected: &[(u8, &str, &str)]) {
    let all = check_all(source.as_bytes()).unwrap_err();
    assert_eq!(check(source.as_bytes()).unwrap_err(), all[0]);
    let got = all
        .iter()
        .map(|d| (d.phase, d.code, &source[d.span.0..d.span.1]))
        .collect::<Vec<_>>();
    assert_eq!(got, expected, "{source}");
}

#[test]
fn independent_writes_and_failed_prerequisites() {
    let source = r#"fn main(){
        let mut hour:int[0..23]=24;
        let later:int=hour+1; print(later);
        let text:string[len:1]="海🐚";
        print(text, hour);
    }"#;
    errors(
        source,
        &[
            (6, "ConstraintViolation", "hour"),
            (6, "ConstraintViolation", "text"),
        ],
    );
    let ds = check_all(source.as_bytes()).unwrap_err();
    let evidence = ds[0].evidence.as_ref().unwrap();
    assert_eq!(evidence.destination, "hour");
    assert_eq!(evidence.expected, "int[0..23]");
    assert_eq!(evidence.actual, "24");
    assert_eq!(ds[1].evidence.as_ref().unwrap().actual, "2");
}

#[test]
fn phases_precede_spans_and_siblings_survive() {
    errors(
        "fn main(){let mut x:int=0; let y:int=x; print(1/y, 1/0, 1%0, 1+true, missing + other);}",
        &[
            (4, "UnknownName", "missing"),
            (4, "UnknownName", "other"),
            (5, "InvalidOperation", "+"),
            (6, "ZeroDivisor", "/"),
            (6, "ZeroDivisor", "%"),
            (7, "ZeroDivisor", "/"),
        ],
    );
    errors(
        "fn main(){let x:int=0; x=1/0; let y:int[0]=1; print(never);}",
        &[
            (4, "UnknownName", "never"),
            (5, "NotMutable", "x"),
            (6, "ZeroDivisor", "/"),
            (6, "ConstraintViolation", "y"),
        ],
    );
    errors(
        "fn main(){let mut x:int[1]=1; x+=1; let y:int[1]=2; print(x);}",
        &[
            (6, "ConstraintViolation", "y"),
            (7, "ConstraintViolation", "x"),
        ],
    );
}

#[test]
fn declaration_errors_do_not_cascade() {
    errors(
        "type X is A; type A is B; type B is A; type C is Missing; type D is D; type E is bool=>wrap; fn main(){let x:X=1;let c:C=C(0);print(x,c,z);}",
        &[
            (4, "DependencyCycle", "A"),
            (4, "UnknownType", "Missing"),
            (4, "DependencyCycle", "D"),
            (4, "UnknownName", "z"),
            (5, "InvalidPolicy", "wrap"),
        ],
    );
    errors(
        "type Bad is Missing; type Bad is int;",
        &[
            (4, "UnknownType", "Missing"),
            (4, "DuplicateBinding", "Bad"),
            (4, "InvalidEntry", ""),
        ],
    );
    errors(
        "fn main(){let a:Ghost=1/0; let b:int=a; let c:int=something(1%0,absent); print(c);}",
        &[
            (4, "UnknownType", "Ghost"),
            (4, "UnknownName", "something"),
            (4, "UnknownName", "absent"),
            (6, "ZeroDivisor", "/"),
            (6, "ZeroDivisor", "%"),
        ],
    );
}

#[test]
fn declaration_clauses_and_entry_are_independent() {
    errors(
        "type T is bool[1];type S is string[len:-1..1];type V is void;fn main(x:int){}",
        &[
            (4, "InvalidDeclaration", "[1]"),
            (4, "InvalidDeclaration", "[len:-1..1]"),
            (4, "InvalidDeclaration", "void"),
            (4, "InvalidEntry", "main"),
        ],
    );
    errors(
        "type T is Missing;fn main(x:int){}fn main(){}",
        &[
            (4, "UnknownType", "Missing"),
            (4, "InvalidEntry", "main"),
            (4, "DuplicateBinding", "main"),
        ],
    );
}

#[test]
fn invalid_assignments_do_not_reuse_stale_facts() {
    errors(
        "fn main(){let mut d:int=0;d=bad;print(1/d);d=0;print(2/d);}",
        &[(4, "UnknownName", "bad"), (7, "ZeroDivisor", "/")],
    );
    errors(
        "fn main(){let x:int=1;let x:int=2/0;print(unknown);}",
        &[
            (4, "DuplicateBinding", "x"),
            (4, "UnknownName", "unknown"),
            (6, "ZeroDivisor", "/"),
        ],
    );
}

#[test]
fn resource_exhaustion_never_returns_a_partial_program() {
    let mut source = String::from("fn main(){let mut v:int=2;");
    for _ in 0..20 {
        source.push_str("v=v*v;");
    }
    source.push_str("print(v,missing);}");
    errors(&source, &[(0, "ResourceLimit", "*")]);
}

#[test]
fn resolved_names_are_not_unknown_values() {
    errors(
        "fn main(){print(Port,missing,main,print);}type Port is int;",
        &[
            (4, "UnknownName", "missing"),
            (5, "InvalidOperation", "Port"),
            (5, "InvalidOperation", "main"),
            (5, "InvalidOperation", "print"),
        ],
    );
    errors(
        "fn main(){print(Port);}type Port is Missing;",
        &[(4, "UnknownType", "Missing")],
    );
    errors(
        "type T is int;fn main(){T=3; print(missing);}",
        &[(4, "UnknownName", "missing"), (5, "InvalidOperation", "T")],
    );
    check(b"type T is int;fn main(){let T:T=T(1);let main:bool=true;print(T,main);}").unwrap();
}

#[test]
fn conflicting_declarations_check_independent_parts_without_exporting_facts() {
    errors(
        "type T is int;type T is Absent;fn main(){let x:T=true;print(x);}",
        &[(4, "DuplicateBinding", "T"), (4, "UnknownType", "Absent")],
    );
    errors(
        "type print is Missing;type X is print;fn main(){}",
        &[
            (4, "DuplicateBinding", "print"),
            (4, "UnknownType", "Missing"),
        ],
    );
    errors(
        "type T is bool=>wrap;type T is string[len:-1..1];fn main(){print(T(3));}",
        &[
            (4, "DuplicateBinding", "T"),
            (4, "InvalidDeclaration", "[len:-1..1]"),
            (5, "InvalidPolicy", "wrap"),
        ],
    );
    errors(
        "fn main(){let n:int=0;let n:bool=true;print(1/n,n(),other);}",
        &[(4, "DuplicateBinding", "n"), (4, "UnknownName", "other")],
    );
}

#[test]
fn entry_errors_preserve_independent_obligations_in_separate_scopes() {
    errors(
        "fn main(){let n:int=0;}fn main(){let n:int=1;print(1/0,absent);}",
        &[
            (4, "DuplicateBinding", "main"),
            (4, "UnknownName", "absent"),
            (6, "ZeroDivisor", "/"),
        ],
    );
    errors(
        "fn main(x:int){print(x,1/0,missing);}",
        &[
            (4, "InvalidEntry", "main"),
            (4, "UnknownName", "missing"),
            (6, "ZeroDivisor", "/"),
        ],
    );
    errors(
        "fn main(){}fn main(){print(1/0);let x:int=;}",
        &[(2, "SyntaxError", ";")],
    );
}

#[test]
fn failed_reassignment_invalidates_facts_but_keeps_the_binding_kind() {
    errors(
        "fn main(){let mut x:int=0;x=bad;print(1/x);x();x=0;print(2/x);}",
        &[
            (4, "UnknownName", "bad"),
            (5, "InvalidOperation", "x"),
            (7, "ZeroDivisor", "/"),
        ],
    );
    errors(
        "fn main(){let x:int=0;x=1;print(1/x);}",
        &[(5, "NotMutable", "x")],
    );
}

#[test]
fn invalid_entry_is_not_hidden_by_unsupported_body_expressions() {
    for body in ["print(1.0);", "print('a');", "main();", "print(1 in int);"] {
        let source = format!("fn main(x:int){{{body}}}");
        errors(&source, &[(4, "InvalidEntry", "main")]);
    }
}
