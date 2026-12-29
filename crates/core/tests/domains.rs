use kakoi_core::integer_set::{IntegerSet, RankError};
use kakoi_core::{BigInt, check, check_all};

fn run(src: &str, want: &str) {
    let program = check(src.as_bytes()).unwrap_or_else(|e| panic!("{src}: {e:?}"));
    program.verify_source(src).unwrap();
    let mut bytes = vec![];
    program.interpret(&mut bytes).unwrap();
    assert_eq!(bytes, want.as_bytes(), "{src}");
}

#[test]
fn examples_forward_lookup_and_precedence() {
    run(
        r"type Either is A|B;type Both is A&B;type OnlyA is A\B;
        type A is int[1..10];type B is int[5..15];
        type P is A|B\A;type Q is (A|B)\A;type R is A\B&int[3..8];
        type S is A\(B&int[3..8]); type U is int[9|1..3|2..4|6|5|8..7];
        fn main(){let Either:int=0;print(Either::size,Both::min,OnlyA::max,Either);
        print(P::size,Q::size,R::size,S::size,U::size,7 in U);}",
        "15 5 4 0\n15 5 2 6 7 false\n",
    );
}

#[test]
fn metadata_and_scalar_membership() {
    run(
        r#"type W is int[0..3]=>wrap;type X is int[1..4];type E is X\X;
        type G is int[-999999999999999999999999..0|999999999999999999999999];
        type Text is string[len:2];type N is int\int[1..3];type Z is N&int[-1..4];
        fn main(){let mut x:int=4;let a:X=X(4);let n:int=G::size;
          print(G::min,G::max,n,E::size,Z::size);
          print(x in W,x,W(x),a in W,W(3)+1 in W,true in bool);
          print(1 in E,"海🌙" in Text,"海" in string[len:2],3 in N,4 in N);
          if(x in int[-1..2]|int[4]) {print(x, x in (W|X) && x in X);}
        }"#,
        "-999999999999999999999999 999999999999999999999999 1000000000000000000000001 0 3\nfalse 4 0 false false true\nfalse true false false true\n4 true\n",
    );
}

#[test]
fn rejects_wrong_identities_holes_and_ineligible_queries() {
    for (src, code, at) in [
        (
            "type T is int[1..9]\\int[3..6];fn main(){let x:T=5;}",
            "ConstraintViolation",
            "x",
        ),
        (
            "type W is int[0..1]=>wrap;type A is W|int[4];fn main(){let x:A=2;}",
            "ConstraintViolation",
            "x",
        ),
        (
            "type W is int[0..1]=>wrap;fn main(){let x:W|W=2;}",
            "ConstraintViolation",
            "x",
        ),
        (
            "type T is int[1|4]=>wrap;fn main(){}",
            "InvalidPolicy",
            "wrap",
        ),
        (
            "type T is int[3..1];fn main(){print(T::min);}",
            "InvalidDomain",
            "min",
        ),
        (
            "type T is int[1];fn main(){let x:int=T::max;}",
            "WrongType",
            "x",
        ),
        (
            "type T is int[1];fn main(){let x:T|T=T::min;}",
            "WrongType",
            "x",
        ),
        (
            "type T is int[1];fn main(){let x:bool=T::size;}",
            "WrongType",
            "x",
        ),
        ("fn main(){print(int::size);}", "InvalidDomain", "size"),
        ("fn main(){print(1 in Missing);}", "UnknownType", "Missing"),
        ("fn main(){print(false&&1 in bool);}", "WrongType", "in"),
        ("fn main(){print(int::other);}", "SyntaxError", "other"),
        ("type Mix is int[1]|bool;fn main(){}", "WrongType", "|"),
    ] {
        let e = check(src.as_bytes()).unwrap_err();
        assert_eq!(
            (e.code, &src[e.span.0..e.span.1]),
            (code, at),
            "{src}: {e:?}"
        );
    }
}

#[test]
fn graph_cycles_and_independent_diagnostics() {
    let src =
        "type A is B|C;type B is int[0]|A;type C is A&B;type D is A;fn main(){print(D::size);}";
    let e = check_all(src.as_bytes()).unwrap_err();
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].code, "DependencyCycle");
    assert_eq!(e[0].span.0, 5);
    assert_eq!(e[0].related.len(), 2);
    let src = "type T is X|Y;fn main(){print(bad in Missing);}";
    let e = check_all(src.as_bytes()).unwrap_err();
    assert_eq!(
        e.iter().map(|d| d.code).collect::<Vec<_>>(),
        ["UnknownType", "UnknownType", "UnknownName", "UnknownType"]
    );
}

#[test]
fn exhaustive_small_sets_and_ranks() {
    let make = |bits: u8| {
        IntegerSet::from_intervals(
            (-3i32..4)
                .filter(|i| bits & (1 << (i + 3)) != 0)
                .map(|i| (i.into(), i.into()))
                .collect(),
        )
    };
    let sets: Vec<_> = (0..128).map(make).collect();
    for (bits, a) in sets.iter().enumerate() {
        let values: Vec<BigInt> = (-3i32..4)
            .filter(|i| bits & (1 << (i + 3)) != 0)
            .map(Into::into)
            .collect();
        assert_eq!(a.cardinality(), Some(values.len().into()));
        assert_eq!(a.minimum(), values.first());
        assert_eq!(a.maximum().as_ref(), values.last());
        for i in -4..=4 {
            assert_eq!(a.contains(&i.into()), values.contains(&i.into()));
        }
        for (i, n) in values.iter().enumerate() {
            assert_eq!(a.select(&i.into()).as_ref(), Ok(n));
        }
        for rank in [(-1).into(), values.len().into()] {
            assert_eq!(a.select(&rank), Err(RankError::OutOfRange));
        }
        for (mask, b) in sets.iter().enumerate() {
            assert_eq!(a.union(b), sets[bits | mask]);
            assert_eq!(a.intersection(b), sets[bits & mask]);
            assert_eq!(a.difference(b), sets[bits & !mask]);
            assert_eq!(
                IntegerSet::all().difference(a).intersection(b),
                sets[mask & !bits]
            );
        }
    }
}

#[test]
fn huge_gap_and_overlapping_ranges() {
    let n = BigInt::from(1) << 200usize;
    let set = IntegerSet::from_intervals(vec![
        (n.clone(), &n + 1),
        (0.into(), (-1).into()),
        (-&n, (-4).into()),
        ((-6).into(), (-1).into()),
        (0.into(), 0.into()),
    ]);
    assert_eq!(set.cardinality(), Some(&n + 3));
    assert_eq!(set.select(&n), Ok(0.into()));
    assert_eq!(set.select(&(&n + 1)), Ok(n.clone()));
    assert_eq!(set.select(&(&n + 2)), Ok(&n + 1));
    assert_eq!(set.select(&(&n + 3)), Err(RankError::OutOfRange));
    assert_eq!(
        IntegerSet::all().select(&0.into()),
        Err(RankError::Infinite)
    );
}

#[test]
fn observation_uses_one_raw_candidate_even_for_disjoint_targets() {
    use kakoi_core::ir::{Inst, Op};
    let source = r#"type W is int[0..3]=>wrap;fn main(){
        let mut n:int=3;print(W(n)+1 in int[0|2|4],n);
        if(false && 1/(n-3) in int[0..9]){print(1);}
    }"#;
    run(source, "true 3\n");
    let ir = check(source.as_bytes()).unwrap();
    for op in [Op::Add, Op::Wrap, Op::Div] {
        assert_eq!(
            ir.0.iter()
                .filter(|s| matches!(s.inst, Inst::Apply(o,_) if o==op))
                .count(),
            1
        );
    }
    let e = check(b"fn main(){print(false && 1/0 in int[0..9]);}").unwrap_err();
    assert_eq!((e.code, e.phase), ("ZeroDivisor", 6));
}

#[test]
fn grouped_names_refinements_and_declared_destinations() {
    run(
        r#"type W is int[0..2]=>wrap;type X is int[-2..4|7];
        type R is X[-1..1|4..7];type S is (W|int[3])=>wrap;
        fn main(){let n:(W)=3;let k:R=7;let p:S=4;
        let mut x:int[0|2]=0;if(n==0){x=2;}print(n,k,p,x,R::size);}"#,
        "0 7 0 2 5\n",
    );
    for body in [
        "let bad:W[0..1]=3;",
        "let mut bad:int[0|2]=0;if(true){bad=1;}",
        "let bad:int[4..3]=3;",
    ] {
        let src = format!("type W is int[0..2]=>wrap;fn main(){{{body}}}");
        assert_eq!(
            check(src.as_bytes()).unwrap_err().code,
            "ConstraintViolation",
            "{src}"
        );
    }
}

#[test]
fn deep_declarations_and_budget_exhaustion_are_iterative() {
    use std::fmt::Write;
    let mut chain = String::new();
    for i in 0..4096 {
        write!(chain, "type T{i} is T{}|int[0];", i + 1).unwrap();
    }
    chain.push_str("type T4096 is int[1];fn main(){print(T0::size);}");
    run(&chain, "2\n");
    let mut body = String::from("type Big is int[");
    for i in 0..1024 {
        write!(body, "{}|", i * 2).unwrap();
    }
    body.push_str("2048];fn main(){");
    body.push_str(&"print(Big::size);".repeat(512));
    body.push('}');
    let errors = check_all(body.as_bytes()).unwrap_err();
    assert!(
        errors
            .iter()
            .all(|d| d.code == "ResourceLimit" && d.phase == 0)
    );
}

#[test]
fn domain_limits_stop_once_and_preserve_established_resolution_errors() {
    let points = (0..1024)
        .map(|n| (2 * n).to_string())
        .collect::<Vec<_>>()
        .join("|");
    let decl = format!("type Big is int[{points}];");
    // Each size query visits 2,048 boundaries and costs 2,049 units.
    let reads = "print(Big::size);".repeat(511);
    for (before, code, token) in [
        ("", "ResourceLimit", "size"),
        ("print(absent);", "UnknownName", "absent"),
    ] {
        let prefix = format!("{decl}fn main(){{{before}{reads}");
        let src = format!("{prefix}print(Big::size,Big::size,later);print(1/0);}}");
        let errors = check_all(src.as_bytes()).unwrap_err();
        assert_eq!(errors.len(), 1, "{errors:?}");
        let at = if before.is_empty() {
            prefix.len() + "print(Big::".len()
        } else {
            src.find(token).unwrap()
        };
        assert_eq!((errors[0].code, errors[0].span.0), (code, at));
    }
}

#[test]
fn domain_gaps_do_not_hide_independent_failures() {
    for (s, code, token) in [
        (
            "fn main(){if(true){print(lost);}else{print(true in bool|bool);}}",
            "UnknownName",
            "lost",
        ),
        (
            "fn main(){if(false){print(true in bool|bool);}else{print(1/0);}}",
            "ZeroDivisor",
            "/",
        ),
        (
            "fn main(x:int){print(true in bool|bool);}",
            "InvalidEntry",
            "main",
        ),
        (
            "fn main(){print(missing in int[1..3 step 2]);}",
            "UnknownName",
            "missing",
        ),
        (
            "fn main(){print(1 in char|Missing);}",
            "UnknownType",
            "Missing",
        ),
        (
            "fn main(){print(Unknown::size,bool::size);}",
            "UnknownType",
            "Unknown",
        ),
        (
            "type S is bool|bool;fn main(){print(lost);}",
            "UnknownName",
            "lost",
        ),
    ] {
        let e = check_all(s.as_bytes()).unwrap_err();
        assert_eq!(e.len(), 1, "{s}: {e:?}");
        assert_eq!(
            (e[0].code, &s[e[0].span.0..e[0].span.1]),
            (code, token),
            "{s}"
        );
    }
    for src in [
        "fn main(){print(true in bool|bool);}",
        "fn main(){print(bool::size);}",
    ] {
        assert_eq!(
            check(src.as_bytes()).unwrap_err().code,
            "UnsupportedCore",
            "{src}"
        );
    }
}

#[test]
fn void_is_a_primitive_but_never_a_metadata_receiver() {
    for member in ["min", "max", "size"] {
        let src = format!("fn main(){{print(void::{member});}}");
        let e = check(src.as_bytes()).unwrap_err();
        assert_eq!(
            (e.code, e.phase, &src[e.span.0..e.span.1]),
            ("InvalidDeclaration", 4, "void")
        );
    }
    for src in ["fn main(){print(void);}", "fn main(){print(void::oops);}"] {
        assert_eq!(check(src.as_bytes()).unwrap_err().code, "SyntaxError");
    }
}

#[test]
fn incompatible_alternatives_are_invalid_even_in_empty_sets() {
    for (s, token) in [
        ("type T is int[1|true];fn main(){}", "[1|true]"),
        ("type T is int[1..0]&int[0..2.5];fn main(){}", "[0..2.5]"),
        ("type T is int[1]|N[1/2];type N is int;fn main(){}", "[1/2]"),
        (
            r#"type T is int;fn main(){print(0 in T[0|"a"]);}"#,
            r#"[0|"a"]"#,
        ),
        ("fn main(){if(false){let n:int['a'..'b']=1;}}", "['a'..'b']"),
        ("fn main(){print(1 in int[1..false|0]);}", "[1..false|0]"),
    ] {
        let e = check(s.as_bytes()).unwrap_err();
        assert_eq!(
            (e.code, e.phase, &s[e.span.0..e.span.1]),
            ("InvalidDeclaration", 4, token),
            "{s}"
        );
    }
    for src in [
        "type B is bool[true];fn main(){}",
        r#"type S is string["ok"];fn main(){}"#,
    ] {
        assert_eq!(
            check(src.as_bytes()).unwrap_err().code,
            "UnsupportedCore",
            "{src}"
        );
    }
}

#[test]
fn open_unbounded_and_strided_integer_membership_is_exact() {
    run(
        "type Step is int[-3..3 step 2];
        type Mixed is int[0..10 step 3]&int(2..8];
        fn main(){
          print(0 in int(0..2],1 in int(0..2],2 in int(0..2]);
          print(0 in int[0..2),1 in int[0..2),2 in int[0..2));
          print(-4 in int[..-3],-3 in int[..-3],4 in int[4..],3 in int[4..]);
          print(-3 in Step,-2 in Step,-1 in Step,1 in Step,3 in Step,4 in Step);
          print(3 in Mixed,6 in Mixed,8 in Mixed,9 in Mixed);
        }",
        "false true true\ntrue true false\ntrue true true false\ntrue false true true true false\ntrue true false false\n",
    );
}

#[test]
fn open_and_strided_writes_reject_gaps_and_excluded_endpoints() {
    for source in [
        "fn main(){let x:int(0..2]=0;}",
        "fn main(){let x:int[0..2)=2;}",
        "fn main(){let x:int[0..6 step 2]=3;}",
    ] {
        assert_eq!(
            check(source.as_bytes()).unwrap_err().code,
            "ConstraintViolation"
        );
    }
    for source in [
        "type T is int[0..4 step 0];fn main(){}",
        "type T is int[0..4 step -2];fn main(){}",
        "type T is int(0..4 step 2];fn main(){}",
    ] {
        assert_eq!(
            check(source.as_bytes()).unwrap_err().code,
            "InvalidDeclaration"
        );
    }
}

#[test]
fn closed_predicate_membership_respects_integer_stride() {
    let source = "type Even is int[0..10] where value in u8[0..10 step 2];
        fn main(){let x:Even=3;print(x);}";
    assert_eq!(
        check(source.as_bytes()).unwrap_err().code,
        "ConstraintViolation"
    );
    run(
        "type Even is int[0..10] where value in u8[0..10 step 2];
         fn main(){let x:Even=4;print(x);}",
        "4\n",
    );
}

#[test]
fn open_float_constraints_require_dynamic_evidence() {
    let source = "fn take(x:float(0.0..1.0]){print(x);}fn pass(x:float){take(x);}\
                  fn main(){pass(0.0);}";
    assert_eq!(
        check(source.as_bytes()).unwrap_err().code,
        "MissingEvidence"
    );

    run(
        "fn take(x:float(0.0..1.0]){print(x);}\
         fn pass(x:float){if(x in float(0.0..1.0]){take(x);}}\
         fn main(){pass(0.0);pass(0.5);}",
        "0.5\n",
    );
    run(
        "fn take(x:float(0.0..1.0]){print(x);}\
         fn pass(x:float(0.0..1.0]){take(x);}\
         fn main(){pass(0.5);}",
        "0.5\n",
    );
}

#[test]
fn declaration_limits_respect_source_order_across_forward_dependencies() {
    let big = (0..1030)
        .map(|n| format!("int[{}]", 2 * n))
        .collect::<Vec<_>>()
        .join("|");
    for (before, code) in [
        ("type Bad is Missing;", "UnknownType"),
        ("type Cycle is Cycle;", "DependencyCycle"),
        ("type First is Huge;type Bad is Missing;", "ResourceLimit"),
        ("type First is Huge;type Cycle is Cycle;", "ResourceLimit"),
        ("", "ResourceLimit"),
    ] {
        let src = format!("{before}type Huge is {big};fn main(){{print(later);}}");
        let e = check_all(src.as_bytes()).unwrap_err();
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].code, code, "{before}: {e:?}");
    }
}
