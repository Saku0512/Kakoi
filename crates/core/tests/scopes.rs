use kakoi_core::{Span, check, check_all};

#[test]
fn names_are_resolved_in_conditions_and_loop_bodies() {
    for (body, code, symbol) in [
        ("if(true){let x:int=x;}", "UnknownName", "x;"),
        ("if(true){let a:int=1;}else{print(a);}", "UnknownName", "a)"),
        ("for(i in int[0..2]){} print(i);", "UnknownName", "i)"),
        (
            "if(true){let x:int=1;let mut x:int=2;}",
            "DuplicateBinding",
            "x:int=2",
        ),
        (
            "for(i in int[1]){let i:int=2;}",
            "DuplicateBinding",
            "i:int=2",
        ),
        ("for(i in int[1]){i+=1;}", "NotMutable", "i+="),
        (
            "let mut a:int=0;if(true){let a:int=a; a=1;}",
            "NotMutable",
            "a=1",
        ),
        (
            "let a:int=1;if(true){let mut a:int=a;a+=1;}a=3;",
            "NotMutable",
            "a=3",
        ),
        ("let x:int=0;if(true){let a:x=1;}", "UnknownType", "x="),
        (
            "if(true){let print:int=0;print(1);}",
            "InvalidOperation",
            "print(",
        ),
        (
            "if(true){let T:int=0;print(T(1));}",
            "InvalidOperation",
            "T(",
        ),
        ("if(true){}else if(lost){}", "UnknownName", "lost"),
        ("for(i in Absent){}", "UnknownType", "Absent"),
    ] {
        let src = format!("type T is int;fn main(){{{body}}}");
        let err = check(src.as_bytes()).unwrap_err();
        assert_eq!(err.code, code, "{src}: {err:?}");
        assert_eq!(err.span.0, src.rfind(symbol).unwrap(), "{src}");
    }
}

#[test]
fn nested_binders_are_distinct_and_types_have_their_own_namespace() {
    for body in [
        "let x:int=1;if(true){let x:int=x;if(true){let x:int=x;}}else{let x:int=x;}print(x);",
        "let mut x:int=1;if(true){x+=1;let x:int=x;}x=2;",
        "if(true){let print:int=1;}print(0);",
        "if(false){print(1);}else if(true){}else{}",
    ] {
        let src = format!("type T is int[1];fn main(){{{body}}}");
        check(src.as_bytes()).unwrap();
    }
    let loop_src =
        b"type T is int[1];fn main(){let T:T=1;for(T in T){let x:T=T;if(true){let T:T=T;}}}";
    check(loop_src).unwrap();
    let src = "fn main(){let x:int=1;if(true){let x:int=x; x=2;} x=3;}";
    let errors = check_all(src.as_bytes()).unwrap_err();
    assert_eq!(errors.len(), 2);
    for (e, i) in errors
        .iter()
        .zip([src.find("x:int=x").unwrap(), src.find("x:int=1").unwrap()])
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

#[test]
fn deferred_syntax_preserves_lexical_uses_and_their_exact_spans() {
    for (statement, name, code) in [
        ("if(false && lost){}", "lost", "UnknownName"),
        ("let lost:int=lost || false;", "lost", "UnknownName"),
        ("print(lost in int[0..2]);", "lost", "UnknownName"),
        ("print([{field: lost}]);", "lost", "UnknownName"),
        ("print(lost[0].field);", "lost", "UnknownName"),
        ("print([0][lost]);", "lost", "UnknownName"),
        ("return; print(lost);", "lost", "UnknownName"),
        ("if(true){return lost;}", "lost", "UnknownName"),
        (
            "for(i in int[0..3 step 2]){print(lost);}",
            "lost",
            "UnknownName",
        ),
        ("print(?Local);", "Local", "UnknownType"),
        ("print(Local::size);", "Local", "UnknownType"),
        ("print(1 in int | Local);", "Local", "UnknownType"),
        ("for(i in array<Local>){print(i);}", "Local", "UnknownType"),
    ] {
        let src = format!("fn main(){{let Local:int=0; if(true){{let lost:int=1;}} {statement}}}");
        let errors = check_all(src.as_bytes()).unwrap_err();
        assert_eq!(errors.len(), 1, "{src}: {errors:?}");
        assert_eq!(errors[0].code, code, "{src}: {errors:?}");
        let start = src.rfind(name).unwrap();
        assert_eq!(errors[0].span, Span(start, start + name.len()), "{src}");
    }
}

#[test]
fn conflicting_bindings_do_not_select_a_mutability_or_callee() {
    for pair in [
        "let a:int=0;let mut a:int=1;",
        "let mut a:int=0;let a:int=1;",
    ] {
        let src = format!("fn main(){{let a:int=2;if(true){{{pair}a=3;a(missing);}}a=4;}}");
        let errors = check_all(src.as_bytes()).unwrap_err();
        assert_eq!(
            errors.iter().map(|e| e.code).collect::<Vec<_>>(),
            ["DuplicateBinding", "UnknownName", "NotMutable"],
            "{src}: {errors:?}"
        );
        assert_eq!(errors[2].span.0, src.find("a=4").unwrap());
    }
}

#[test]
fn resolution_visits_every_sibling_without_evaluating_or_enabling_deferred_syntax() {
    let src = "fn main(){if(false){print([a,b],c[d],e || f, g in H);}}";
    let errors = check_all(src.as_bytes()).unwrap_err();
    assert_eq!(
        errors
            .iter()
            .map(|e| &src[e.span.0..e.span.1])
            .collect::<Vec<_>>(),
        ["a", "b", "c", "d", "e", "f", "g", "H"]
    );
    for body in [
        "if(false){let T:int=1;print(T::size,?T,T in T,\"str\"[T],{key:T}.key);return;}",
        "for(i in int[0..5 step 2]){print(i);}",
    ] {
        let src = format!("type T is int[0..1];fn main(){{{body}}}");
        assert_eq!(
            check(src.as_bytes()).unwrap_err().code,
            "UnsupportedCore",
            "{src}"
        );
    }
    assert!(check(b"fn main(){if(true){return;}if(false && (1/2==0)){}}").is_ok());
}

#[test]
fn primitive_names_are_known_but_their_arguments_still_need_lookup() {
    assert!(check(b"fn main(){if(true){print(i32(1),u8::size);}}").is_ok());
    for body in ["if(true){print(i32(lost));}", "if(true){i32(lost);}"] {
        let src = format!("fn main(){{{body}}}");
        let errors = check_all(src.as_bytes()).unwrap_err();
        assert_eq!(errors.len(), 1, "{src}: {errors:?}");
        assert_eq!(errors[0].code, "UnknownName", "{src}: {errors:?}");
        assert_eq!(errors[0].span.0, src.find("lost").unwrap());
    }
}

#[test]
fn long_logical_chains_and_deep_deferred_trees_respect_resource_limits() {
    let src = format!("fn main(){{if({}lost){{}}}}", "true && ".repeat(4096));
    assert_eq!(check(src.as_bytes()).unwrap_err().code, "UnknownName");
    let src = format!("fn main(){{if({}true && false){{}}}}", "!".repeat(64));
    assert_eq!(check(src.as_bytes()).unwrap_err().code, "ResourceLimit");
    let src = format!("fn main(){{if({}1 in int){{}}}}", "1+".repeat(127));
    assert_eq!(check(src.as_bytes()).unwrap_err().code, "ResourceLimit");
}

#[test]
fn invalid_entry_recovery_keeps_parameter_identity_and_immutability() {
    let src = "fn main(x:int){if(true){let mut x:int=x;x=3;}x=4;}";
    let errors = check_all(src.as_bytes()).unwrap_err();
    assert_eq!(
        errors.iter().map(|e| e.code).collect::<Vec<_>>(),
        ["InvalidEntry", "NotMutable"]
    );
    assert_eq!(errors[1].span.0, src.find("x=4").unwrap());
    assert_eq!(errors[1].related[0].span.0, src.find("x:int").unwrap());
}
