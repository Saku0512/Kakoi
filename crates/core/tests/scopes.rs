use kakoi_core::{Span, check, check_all};

#[test]
fn names_are_resolved_before_the_control_flow_feature_gate() {
    for (body, code, symbol) in [
        ("if(true){let x=x;}", "UnknownName", "x;"),
        ("if(true){let a=1;}else{print(a);}", "UnknownName", "a)"),
        ("for(i in int[0..2]){} print(i);", "UnknownName", "i)"),
        ("if(true){let x=1;var x=2;}", "DuplicateBinding", "x=2"),
        ("for(i in int[1]){let i=2;}", "DuplicateBinding", "i=2"),
        ("for(i in int[1]){i+=1;}", "NotMutable", "i+="),
        ("var a=0;if(true){let a=a; a=1;}", "NotMutable", "a=1"),
        ("let a=1;if(true){var a=a;a+=1;}a=3;", "NotMutable", "a=3"),
        ("let x=0;if(true){let a:x=1;}", "UnknownType", "x="),
        (
            "if(true){let print=0;print(1);}",
            "InvalidOperation",
            "print(",
        ),
        ("if(true){let T=0;print(T(1));}", "InvalidOperation", "T("),
        ("if(true){}else if(lost){}", "UnknownName", "lost"),
        ("for(i in Absent){}", "UnknownType", "Absent"),
    ] {
        let src = format!("type T=int;fn main(){{{body}}}");
        let err = check(src.as_bytes()).unwrap_err();
        assert_eq!(err.code, code, "{src}: {err:?}");
        assert_eq!(err.span.0, src.rfind(symbol).unwrap(), "{src}");
    }
}

#[test]
fn nested_binders_are_distinct_and_types_have_their_own_namespace() {
    for body in [
        "let x=1;if(true){let x=x;if(true){let x=x;}}else{let x=x;}print(x);",
        "var x=1;if(true){x+=1;let x=x;}x=2;",
        "let T=1;for(T in T){let x:T=T;if(true){let T=T;}}",
        "if(true){let print=1;}print(0);",
        "if(false){print(1/0);}else if(true){}else{}",
    ] {
        let src = format!("type T=int[1];fn main(){{{body}}}");
        assert_eq!(
            check(src.as_bytes()).unwrap_err().code,
            "UnsupportedCore",
            "{src}"
        );
    }
    let src = "fn main(){let x=1;if(true){let x=x; x=2;} x=3;}";
    let errors = check_all(src.as_bytes()).unwrap_err();
    assert_eq!(errors.len(), 2);
    for (e, i) in errors
        .iter()
        .zip([src.find("x=x").unwrap(), src.find("x=1").unwrap()])
    {
        assert_eq!(e.code, "NotMutable");
        assert_eq!(e.related[0].span, Span(i, i + 1));
    }
}

#[test]
fn nested_arm_depth_respects_the_existing_parser_limit() {
    for (depth, code) in [(63, "UnknownName"), (64, "ResourceLimit")] {
        let src = format!(
            "fn main(){{{}print(missing);{}}}",
            "if(true){".repeat(depth),
            "}".repeat(depth)
        );
        assert_eq!(check(src.as_bytes()).unwrap_err().code, code);
    }
}
