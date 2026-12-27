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
    for decl in ["int[0..10]{overflow=>clamp;}"] {
        let src = format!("type T is {decl};fn main(){{}}");
        assert_eq!(
            check(src.as_bytes()).unwrap_err().code,
            "UnsupportedCore",
            "{src}"
        );
    }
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
            var x:C=90; x=x+20-20;print(x); x+=20; x-=20;print(x);
            var y=B(13);print(y); y+=16;print(y); y=-3; y=y*5;print(y);
            let clamp:N=-12; let bounce=N(0);print(clamp,bounce,N(-6),W(-1),W(11));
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
        fn main(){let n=100000000000000000000000000000000000000000000000000;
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
            var x:T=9;x=x+3-2;x+=1;print(x+10 in T,base(x+10),x);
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
            ("let x=T(13);", overflow, 6),
            ("let x=T(9)+4;", overflow, 6),
            ("let x:T=-3;", underflow, 6),
            ("var x:T=1;x=-3;", underflow, 7),
            ("var x=T(9);x+=4;", overflow, 7),
            ("var x:T=1;if(x==1){x-=4;}", underflow, 7),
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
            var x:T=9;x+=4;
            if(x==13){{print(1/(x-13));}}else{{print(x);}}
        }}"
            ),
            &format!("{overflow}\n"),
        );
    }
}
