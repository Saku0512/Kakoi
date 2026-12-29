use kakoi_core::{Span, check};

fn run(src: &str, want: &str) {
    let program = check(src.as_bytes()).unwrap_or_else(|e| panic!("{src}: {e:?}"));
    program.verify_source(src).unwrap();
    let mut bytes = vec![];
    program.interpret(&mut bytes).unwrap();
    assert_eq!(bytes, want.as_bytes(), "{src}");
}

#[test]
fn validate_unused_policies_after_normalization() {
    for policy in ["wrap", "clamp", "bounce"] {
        for domain in [
            "int",
            r"int\int[0]",
            "int[1..0]",
            "int[0|2]",
            r"int[0..2]\int[1]",
            "bool",
            "string[len:1..2]",
        ] {
            let src = format!("type T is {domain}=>{policy};fn main(){{}}");
            let e = check(src.as_bytes()).unwrap_err();
            assert_eq!(
                (e.phase, e.code, &src[e.span.0..e.span.1]),
                (5, "InvalidPolicy", policy),
                "{src}"
            );
            assert!(e.message.starts_with(policy));
        }
        run(
            &format!(
                "type T is (A|int[1..2])=>{policy};type A is int[0|3];type S is T[2]=>{policy};
            fn main(){{print(T(1),S(9),S(-2));}}"
            ),
            "1 2 2\n",
        );
    }
}

#[test]
fn distinguish_strict_domains_and_unsupported_forms_from_invalid_policies() {
    run(
        r"type G is int[1|4]=>strict;type E is int[1..0]=>strict;
        fn main(){print(G(4),E::size);}",
        "4 0\n",
    );
    run(
        "type T is int[0..10]{overflow=>clamp;};fn main(){print(T(11));}",
        "10\n",
    );
    for decl in ["int[0..]=>bounce", "float[0.0..1.0]=>clamp"] {
        let src = format!("type T is {decl};fn main(){{}}");
        assert_eq!(check(src.as_bytes()).unwrap_err().code, "InvalidPolicy");
    }
}

#[test]
fn correct_at_each_write_and_leave_intermediate_arithmetic_raw() {
    run(
        r"type C is int[0..100]=>clamp;type B is int[0..10]=>bounce;
        type N is int[-9..-4]=>clamp;type W is int[0..10]=>wrap;
        fn main(){
            let mut x:C=90; x=x+20-20;print(x); x+=20; x-=20;print(x);
            let mut y:B=B(13);print(y); y+=16;print(y); y=-3; y=y*5;print(y);
            let clamp:N=-12; let bounce:N=N(0);print(clamp,bounce,N(-6),W(-1),W(11));
            print(base(C(90)+20),C(90)+20 in C,C(90)+20,C(90)+20>100);
            print(base(B(9)+4),B(9)+4 in B,B(9)+4,B(9)+4-4);
        }",
        "90\n80\n7\n3\n5\n-9 -4 -6 10 0\n110 false 100 true\n13 false 7 9\n",
    );
}

#[test]
fn policies_neither_convert_identity_nor_propagate_to_new_domains() {
    for policy in ["clamp", "bounce"] {
        for (stmt, code) in [
            ("let x:T=true;", "WrongType"),
            ("let x:T=U(1);", "WrongType"),
            ("let x:U=T(1);", "WrongType"),
            ("let x:U=4;", "ConstraintViolation"),
            ("let x:T|T=4;", "ConstraintViolation"),
            ("let x:T[0..1]=2;", "ConstraintViolation"),
            ("let x:int[0..3]=4;", "ConstraintViolation"),
        ] {
            let src = format!("type T is int[0..3]=>{policy};type U is T;fn main(){{{stmt}}}");
            assert_eq!(check(src.as_bytes()).unwrap_err().code, code, "{src}");
        }
    }
}

#[test]
fn exact_periods_negative_intervals_and_arbitrary_precision() {
    run(
        "type B is int[-8..-3]=>bounce;type T is int[0..10]=>bounce;
        type C is int[-8..-3]=>clamp;
        fn main(){let n:int=100000000000000000000000000000000000000000000000000;
            print(T(13),T(-3),T(23),T(n+13),T(-n-3),T(n),T(-n+10));
            print(B(-18),B(2),B(7),B(-13),B(-9),B(0),C(n),C(-n));}",
        "7 3 3 7 3 0 10\n-8 -8 -3 -3 -7 -6 -3 -8\n",
    );
}

#[test]
fn lower_one_correction_per_write_and_none_for_membership() {
    use kakoi_core::ir::{Inst, Op};
    for (name, op) in [
        ("wrap", Op::Wrap),
        ("clamp", Op::Clamp),
        ("bounce", Op::Bounce),
    ] {
        let src = format!(
            "type T is int[0..10]=>{name};fn main(){{
            let mut x:T=9;x=x+3-2;x+=1;print(x+10 in T,base(x+10),x);
        }}"
        );
        let program = check(src.as_bytes()).unwrap();
        let corrections: Vec<_> = program
            .0
            .iter()
            .filter_map(|s| match s.inst {
                Inst::Apply(kind @ (Op::Wrap | Op::Clamp | Op::Bounce), _) => Some((kind, s.span)),
                _ => None,
            })
            .collect();
        // Counting alone would allow a duplicate to mask a missed write.
        let writes = ["x:T", "x=", "x+="].map(|site| {
            let start = src.find(site).unwrap();
            (op, Span(start, start + 1))
        });
        assert_eq!(corrections, writes, "{src}");
    }
}

#[test]
fn checking_uses_corrected_values_for_constants_and_reachable_paths() {
    for (policy, overflow, underflow) in [("clamp", 10, 0), ("bounce", 7, 3)] {
        let decl = format!("type T is int[0..10]=>{policy};");
        // The candidate at the correction site is 13 or -3.
        for (body, stored, phase) in [
            ("let x:T=T(13);", overflow, 6),
            ("let x:T=T(9)+4;", overflow, 6),
            ("let x:T=-3;", underflow, 6),
            ("let mut x:T=1;x=-3;", underflow, 7),
            ("let mut x:T=T(9);x+=4;", overflow, 7),
            ("let mut x:T=1;if(x==1){x-=4;}", underflow, 7),
        ] {
            let src = format!("{decl}fn main(){{{body}print(1/(x-{stored}));}}");
            let error = check(src.as_bytes()).unwrap_err();
            assert_eq!(
                (error.code, error.phase, &src[error.span.0..error.span.1]),
                ("ZeroDivisor", phase, "/"),
                "{src}"
            );
        }
        // The branch that would divide by zero on the raw value is dead.
        run(
            &format!(
                "{decl}fn main(){{
            let mut x:T=9;x+=4;
            if(x==13){{print(1/(x-13));}}else{{print(x);}}
        }}"
            ),
            &format!("{overflow}\n"),
        );
    }
}

#[test]
fn directional_actions_dispatch_underflow_and_overflow_independently() {
    run(
        "type Score is int[1..100]{
            underflow=>respawn(50);
            overflow=>clamp;
        };
        fn main(){print(Score(-1),Score(101),Score(40));}",
        "50 100 40\n",
    );
    run(
        "type Score is int[1..100]{underflow=>respawn(50);overflow=>clamp;};
         fn normalize(raw:int)->Score{return Score(raw);}
         fn main(){print(normalize(-1),normalize(101),normalize(40));}",
        "50 100 40\n",
    );
    let source = "type T is int[0..10]{underflow=>respawn(5);overflow=>strict;};
        fn main(){print(T(11));}";
    assert_eq!(
        check(source.as_bytes()).unwrap_err().code,
        "ConstraintViolation"
    );
    run(
        "type T is int[0..10]{underflow=>0;overflow=>clamp;};
         fn normalize(raw:int[0..20])->T{return T(raw);}
         fn main(){print(normalize(20));}",
        "10\n",
    );
    run(
        "type T is int[0..10]{overflow=>value/2;};
         fn normalize(raw:int[0..20])->T{return T(raw);}
         fn main(){print(normalize(20));}",
        "10\n",
    );
    run(
        "type T is int[0..10]{overflow=>value/(value-5);};
         fn normalize(raw:int[5..20])->T{return T(raw);}
         fn main(){print(normalize(5));}",
        "5\n",
    );
    for source in [
        "type T is int[0..10]{overflow=>value/0;};
         fn normalize(raw:int[11..20])->T{return T(raw);}fn main(){}",
        "type T is int[0..10]{overflow=>value/2;};
         fn normalize(raw:int[20..30])->T{return T(raw);}fn main(){}",
    ] {
        assert_eq!(
            check(source.as_bytes()).unwrap_err().code,
            "InvalidCorrection"
        );
    }
    let source = "type T is int[0..10]{overflow=>clamp;};
        fn normalize(raw:int[-1..20])->T{return T(raw);}fn main(){}";
    assert_eq!(
        check(source.as_bytes()).unwrap_err().code,
        "MissingEvidence"
    );
}

#[test]
fn whole_resets_cover_gaps_and_predicates_but_directional_actions_do_not() {
    run(
        "type Even is int[0..10] where value%2==0=>respawn(4);
         type Sparse is int[0|2]=>respawn(2);
         fn even(raw:int)->Even{return Even(raw);}
         fn main(){print(Even(3),Even(12),Sparse(1),even(7));}",
        "4 4 2 4\n",
    );
    for source in [
        "type T is int[0|2]{underflow=>0;overflow=>2;};fn main(){let x:T=T(1);}",
        "type T is int[0..10] where value%2==0{underflow=>0;overflow=>10;};fn main(){let x:T=T(3);}",
    ] {
        assert_eq!(
            check(source.as_bytes()).unwrap_err().code,
            "ConstraintViolation"
        );
    }
}

#[test]
fn reset_constants_are_validated_even_when_the_policy_is_unused() {
    run(
        "type T is int[0..10]=>respawn(7);fn main(){print(T(11));}",
        "7\n",
    );
    run(
        "type Half is rational[0..1]=>respawn(2/4);
         type One is rational[0..1]=>respawn(1);
         fn main(){print(Half(rational(2)),One(-rational(1)));}",
        "1/2 1\n",
    );
    for source in [
        "type T is int[0..10]=>respawn(11);fn main(){}",
        "type T is int[0..10]=>respawn(false);fn main(){}",
        "type T is int[0..10]=>respawn(2/2);fn main(){}",
        "type T is int[0..10] where value%2==0=>respawn(3);fn main(){}",
    ] {
        let error = check(source.as_bytes()).unwrap_err();
        assert_eq!(error.code, "InvalidPolicy", "{source}: {error:?}");
    }
    assert_eq!(
        check(b"type T is int[0..10]=>respawn(5+0);fn main(){}")
            .unwrap_err()
            .code,
        "InvalidPolicy"
    );
}

#[test]
fn custom_actions_use_the_raw_candidate_once_and_validate_the_result() {
    run(
        "type Money is int[0..10000]{underflow=>0;overflow=>value/2;};
         fn main(){print(Money(-1),Money(15000));}",
        "0 7500\n",
    );
    let source = "type Money is int[0..10000]{overflow=>value/2;};
        fn main(){let mut saved:Money=10;saved=Money(30000);print(1/(saved-10));}";
    let errors = kakoi_core::check_all(source.as_bytes()).unwrap_err();
    assert_eq!(
        errors.iter().map(|error| error.code).collect::<Vec<_>>(),
        ["InvalidCorrection"]
    );

    let source = "type T is int[0..10]{overflow=>value/0;};fn main(){print(T(11));}";
    let error = check(source.as_bytes()).unwrap_err();
    assert_eq!(error.code, "InvalidCorrection");
    assert_eq!(&source[error.span.0..error.span.1], "11");
    assert_eq!(
        &source[error.related[0].span.0..error.related[0].span.1],
        "/"
    );
}

#[test]
fn custom_actions_resolve_pure_helpers_without_confusing_respawn_with_the_builtin() {
    run(
        "type T is int[0..1] { overflow => respawn(0) + 0; };
         fn respawn(i: int) -> int { return i; }
         fn main() { print(T(2)); }",
        "0\n",
    );
    run(
        "type T is int[0..1] { overflow => respawn(1); };
         fn respawn(i: int) -> int { return i - 1; }
         fn main() { print(T(2)); }",
        "1\n",
    );
    run(
        "type T is int[0..1] { overflow => fix(value); };
         fn fix(i: int) -> int { return i - i; }
         fn main() { let n: int = ?int[2..3]; print(T(n)); }",
        "0\n",
    );

    for (argument, code) in [("", "WrongArity"), ("true", "WrongType")] {
        let source = format!(
            "type T is int[0..1] {{ overflow => fix({argument}); }};
             fn fix(i: int) -> int {{ return 0; }}
             fn main() {{ print(T(2)); }}"
        );
        let errors = kakoi_core::check_all(source.as_bytes()).unwrap_err();
        assert_eq!(errors.len(), 1, "{source}: {errors:?}");
        assert_eq!(errors[0].code, code, "{source}");
    }

    let impure = "type T is int[0..1] { overflow => fix(value); };
        fn fix(i: int) -> int { print(i); return 0; }
        fn main() { print(T(2)); }";
    let impure_errors = kakoi_core::check_all(impure.as_bytes()).unwrap_err();
    assert_eq!(impure_errors.len(), 1, "{impure_errors:?}");
    assert_eq!(impure_errors[0].code, "InvalidEffect");

    let outside = "type T is int[0..1] { overflow => fix(value); };
        fn fix(i: int) -> int { return i; }
        fn main() { print(T(2)); }";
    assert_eq!(
        check(outside.as_bytes()).unwrap_err().code,
        "InvalidCorrection"
    );

    let large = "type T is int[0..1] { overflow => fix(value); };
        fn fix(i: int) -> int { return i - i; }
        fn main() { let n: int = ?int[2..258]; print(T(n)); }";
    assert_eq!(check(large.as_bytes()).unwrap_err().code, "ResourceLimit");

    for candidate in ["2", "?int[2..3]"] {
        let source = format!(
            "type T is int[0..1] {{ overflow => fix(value); }};
             fn fix(i: int) -> int {{ for (j in int[1..1]) {{ return 0; }} return 0; }}
             fn main() {{ print(T({candidate})); }}"
        );
        let errors = kakoi_core::check_all(source.as_bytes()).unwrap_err();
        assert_eq!(errors.len(), 1, "{source}: {errors:?}");
        assert_eq!(errors[0].code, "ResourceLimit", "{source}");
    }
}

#[test]
fn policy_failures_keep_source_order_and_duplicate_directions_are_rejected() {
    let source = "type T is int[0..10]=>respawn(5);fn main(){let x:T=T(1/0);}";
    let error = check(source.as_bytes()).unwrap_err();
    assert_eq!(error.code, "ZeroDivisor");
    assert_eq!(&source[error.span.0..error.span.1], "/");

    let source = "type T is int[0..10]{overflow=>10;overflow=>9;};fn main(){}";
    let error = check(source.as_bytes()).unwrap_err();
    assert_eq!(error.code, "InvalidPolicy");
    assert_eq!(&source[error.span.0..error.span.1], "overflow");

    let source = "type T is int[0..10]{overflow=>?int[0..10];};fn main(){}";
    assert_eq!(check(source.as_bytes()).unwrap_err().code, "InvalidEffect");

    let source = "type T is int[0..10] where value>=0{
        overflow=>?int[0..10];
    };fn main(){}";
    let errors = kakoi_core::check_all(source.as_bytes()).unwrap_err();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code, "InvalidEffect");
    assert!(errors[0].message.contains("boundary action"));
}
