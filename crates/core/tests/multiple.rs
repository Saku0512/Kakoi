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
        var hour:int[0..23]=24;
        let later=hour+1; print(later);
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
        "fn main(){var x=0; let y=x; print(1/y, 1/0, 1%0, 1+true, missing + other);}",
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
        "fn main(){let x=0; x=1/0; let y:int[0]=1; print(never);}",
        &[
            (4, "UnknownName", "never"),
            (5, "NotMutable", "x"),
            (6, "ZeroDivisor", "/"),
            (6, "ConstraintViolation", "y"),
        ],
    );
    errors(
        "fn main(){var x:int[1]=1; x+=1; let y:int[1]=2; print(x);}",
        &[
            (6, "ConstraintViolation", "y"),
            (7, "ConstraintViolation", "x"),
        ],
    );
}

#[test]
fn declaration_errors_do_not_cascade() {
    errors(
        "type X=A; type A=B; type B=A; type C=Missing; type D=D; type E=bool=>wrap; fn main(){let x:X=1;let c=C(0);print(x,c,z);}",
        &[
            (4, "DependencyCycle", "A"),
            (4, "UnknownType", "Missing"),
            (4, "DependencyCycle", "D"),
            (4, "UnknownName", "z"),
            (5, "InvalidPolicy", "wrap"),
        ],
    );
    errors(
        "type Bad=Missing; type Bad=int;",
        &[
            (4, "UnknownType", "Missing"),
            (4, "DuplicateBinding", "Bad"),
            (4, "InvalidEntry", ""),
        ],
    );
    errors(
        "fn main(){let a:Ghost=1/0; let b=a; let c=something(1%0,absent); print(c);}",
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
        "type T=bool[1];type S=string[len:-1..1];type V=void;fn main(x:int){}",
        &[
            (4, "InvalidDeclaration", "[1]"),
            (4, "InvalidDeclaration", "[len:-1..1]"),
            (4, "InvalidDeclaration", "void"),
            (4, "InvalidEntry", "main"),
        ],
    );
    errors(
        "type T=Missing;fn main(x:int){}fn main(){}",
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
        "fn main(){var d=0;d=bad;print(1/d);d=0;print(2/d);}",
        &[(4, "UnknownName", "bad"), (7, "ZeroDivisor", "/")],
    );
    errors(
        "fn main(){let x=1;let x=2/0;print(unknown);}",
        &[
            (4, "DuplicateBinding", "x"),
            (4, "UnknownName", "unknown"),
            (6, "ZeroDivisor", "/"),
        ],
    );
}

#[test]
fn resource_exhaustion_never_returns_a_partial_program() {
    let mut source = String::from("fn main(){var v=2;");
    for _ in 0..20 {
        source.push_str("v=v*v;");
    }
    source.push_str("print(v,missing);}");
    errors(&source, &[(0, "ResourceLimit", "*")]);
}
