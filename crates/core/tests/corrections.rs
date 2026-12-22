use kakoi_core::check;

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
            let src = format!("type T={domain}=>{policy};fn main(){{}}");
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
                "type T=(A|int[1..2])=>{policy};type A=int[0|3];type S=T[2]=>{policy};
            fn main(){{print(T(1),S(9),S(-2));}}"
            ),
            "1 2 2\n",
        );
    }
}

#[test]
fn correct_at_each_write_and_leave_intermediate_arithmetic_raw() {
    run(
        r"type C=int[0..100]=>clamp;type B=int[0..10]=>bounce;
        type N=int[-9..-4]=>clamp;type W=int[0..10]=>wrap;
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
            let src = format!("type T=int[0..3]=>{policy};type U=T;fn main(){{{stmt}}}");
            assert_eq!(check(src.as_bytes()).unwrap_err().code, code, "{src}");
        }
    }
}

#[test]
fn exact_periods_negative_intervals_and_arbitrary_precision() {
    run(
        "type B=int[-8..-3]=>bounce;type T=int[0..10]=>bounce;
        type C=int[-8..-3]=>clamp;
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
            "type T=int[0..10]=>{name};fn main(){{
            var x:T=9;x=x+3-2;x+=1;print(x+10 in T,base(x+10),x);
        }}"
        );
        let program = check(src.as_bytes()).unwrap();
        assert_eq!(
            program
                .0
                .iter()
                .filter(|s| matches!(s.inst, Inst::Apply(o,_) if o==op))
                .count(),
            3,
            "{src}"
        );
    }
}
