use kakoi_core::check;

fn run(source: &str, expected: &str) {
    let program = check(source.as_bytes()).unwrap_or_else(|error| panic!("{source}: {error:?}"));
    program.verify_source(source).unwrap();
    let mut output = Vec::new();
    program.interpret(&mut output).unwrap();
    assert_eq!(output, expected.as_bytes(), "{source}");
}

#[test]
fn scalar_sets_metadata_and_iteration() {
    run(
        "type B is bool|bool;fn main(){print(B::size,B::min,B::max);for(b in B){print(b);}}",
        "2 false true\nfalse\ntrue\n",
    );
    run(
        "type Odd is int[0..5] where value in int[1..5 step 2];
         type More is Odd|int[3..6];
         fn main(){print(Odd::size,Odd::min,Odd::max,More::size);
           for(n in Odd){print(n);}for(n in More){print(n);}}",
        "3 1 5 5\n1\n3\n5\n1\n3\n4\n5\n6\n",
    );
    run(
        "type R is rational[1/2|3/2];fn main(){for(x in R){print(x);}}",
        "1/2\n3/2\n",
    );
    run(
        "type C is char['a'|'c'];fn main(){for(x in C){print(x);}}",
        "a\nc\n",
    );
    run(
        "type E is enum{Z,A};type Both is E|E;
         fn main(){print(Both::size);for(e in Both){print(e);}}",
        "2\nZ\nA\n",
    );
    run(
        "type Sparse is int[0..10000000 step 10000000];
         fn main(){print(Sparse::size);for(n in Sparse){print(n);}}",
        "2\n0\n10000000\n",
    );
    run("fn main(){print(char::size);}", "1112064\n");
    run(
        "fn first()->bool{for(b in bool){return b;}}
         fn main(){print(first());}",
        "false\n",
    );
}

#[test]
fn products_are_enumerated_in_specification_order() {
    run(
        "type S is string[len:0..1,chars:char['a'..'b']];
         fn main(){print(S::size);for(s in S){print(s);}}",
        "3\n\na\nb\n",
    );
    run(
        "type Bit is int[0..1];type A is array<Bit>[len:0..1];
         fn main(){print(A::size,A::min,A::max);for(a in A){print(a);}}",
        "3 [] [1]\n[]\n[0]\n[1]\n",
    );
    run(
        "type Impossible is int[2..1];type OnlyEmpty is array<Impossible>;
         fn main(){print(OnlyEmpty::size);for(a in OnlyEmpty){print(a);}}",
        "1\n[]\n",
    );
    run(
        "type Bit is int[0..1];type R is struct{x:Bit;y:bool;};
         fn main(){print(R::size);for(r in R){print(r.x,r.y);}}",
        "4\n0 false\n0 true\n1 false\n1 true\n",
    );
    run(
        "type Bit is int[0..1];type R is struct{z:bool;a:Bit;};
         fn main(){for(r in R){print(r.a,r.z);}}",
        "0 false\n0 true\n1 false\n1 true\n",
    );
}

#[test]
fn incompatible_and_unproved_domains_do_not_truncate() {
    for (source, code) in [
        ("fn main(){for(n in int){print(n);}}", "InvalidDomain"),
        (
            "type T is int where value>0;fn main(){print(T::size);}",
            "MissingEvidence",
        ),
        (
            "type E is int[2..1];fn main(){print(E::min);}",
            "InvalidDomain",
        ),
        (
            "type Lo is int[0];type Hi is int[1];
          type A is struct{x:Lo;};type B is struct{x:Hi;};
          type U is A|B;fn main(){}",
            "WrongType",
        ),
    ] {
        assert_eq!(check(source.as_bytes()).unwrap_err().code, code, "{source}");
    }
}

#[test]
fn set_algebra_keeps_outer_constraints_and_short_circuit_order() {
    run(
        "type Bit is int[0..1];type Empty is array<Bit>[len:0];
         type One is array<Bit>[len:1];type Either is Empty|One;
         type OnlyEmpty is Either\\One;type OnlyOne is Either&One;
         fn main(){print(Either::size,OnlyEmpty::size,OnlyOne::size);
         for(a in Either){print(a);}for(a in OnlyEmpty){print(a);}
         for(a in OnlyOne){print(a);}}",
        "3 1 2\n[]\n[0]\n[1]\n[]\n[0]\n[1]\n",
    );
    run(
        "type Bit is int[0..1];type Low is struct{x:Bit;} where value.x==0;
         type High is struct{x:Bit;} where value.x==1;type Either is Low|High;
         fn main(){print(Either::size);for(r in Either){print(r.x);}}",
        "2\n0\n1\n",
    );
    run(
        "type Good is int[0..1];type Hazard is int[0..1] where 1/value>0;
         type Either is Good|Hazard;fn main(){print(0 in Either,Either::size);}",
        "true 2\n",
    );
}

#[test]
fn float_zero_is_counted_once_and_sign_sensitive_operands_are_rejected() {
    run(
        "type Z is float[-0.0..0.0];type Same is Z&float[0.0..1.0];
         fn main(){print(Same::size,Same::min,Same::max);for(z in Same){print(1.0/z>0.0);}}",
        "1 0.0 0.0\ntrue\n",
    );
    run(
        "type Z is float[-0.0..0.0];type Pair is array<Z>[len:2];
         fn main(){print(Pair::size);for(p in Pair){print(1.0/p[0]>0.0,1.0/p[1]>0.0);}}",
        "1\ntrue true\n",
    );
    run(
        "type Z is float[-0.0..0.0];type Negative is Z where 1.0/value<0.0;
         fn main(){print(Negative::size);}",
        "1\n",
    );
    run(
        "type Empty is float[-0.0..0.0] where value!=value;
         fn main(){print(Empty::size,(0.0/0.0) in Empty);for(x in Empty){print(x);}}",
        "0 false\n",
    );
    let standalone = "type Z is float[-0.0..0.0];
        type Negative is Z where 1.0/value<0.0;
        fn main(){for(x in Negative){print(x);}}";
    assert_eq!(
        check(standalone.as_bytes()).unwrap_err().code,
        "InvalidDomain"
    );
    let bad = "type Z is float[-0.0..0.0];
        type Negative is Z where 1.0/value<0.0;
        type Bad is Negative|Z;fn main(){}";
    let error = check(bad.as_bytes()).unwrap_err();
    assert_eq!(error.code, "InvalidDomain", "{error:?}");
    let helper = "type Z is float[-0.0..0.0];
        type Negative is Z where negative(value);
        type Bad is Negative|Z;
        fn negative(x:Z)->bool{return 1.0/x<0.0;}
        fn main(){}";
    let error = check(helper.as_bytes()).unwrap_err();
    assert_eq!(error.code, "InvalidDomain", "{error:?}");
}

#[test]
fn finite_filter_propagates_the_first_required_predicate_failure() {
    let source = "type F is int[0..2] where 1/value>0;
        fn main(){print(F::size);}";
    let error = check(source.as_bytes()).unwrap_err();
    assert_eq!(error.code, "PredicateError", "{error:?}");
    let slash = source.find('/').unwrap();
    assert!(error.related[0].span.0 <= slash && slash < error.related[0].span.1);
    run(
        "type E is int[2..1] where 1/value>0;
         fn main(){print(E::size);for(x in E){print(x);}}",
        "0\n",
    );
}

#[test]
fn finite_outer_refinement_covers_unbounded_set_operands() {
    run(
        "type U is string|string;type R is U[len:0];
         fn main(){print(R::size);for(s in R){print(s);}}",
        "1\n\n",
    );
    run(
        "type U is array<int>|array<int>;type R is U[len:0];
         fn main(){print(R::size);for(a in R){print(a);}}",
        "1\n[]\n",
    );
}

#[test]
fn a_broader_outer_bound_does_not_add_predicate_candidates() {
    run(
        "type Base is int where 1/value>0;type A is Base[1];
         type U is A|A;type R is U[0..1];
         fn main(){print(R::size);for(x in R){print(x);}}",
        "1\n1\n",
    );
}

#[test]
fn zero_length_array_needs_no_element_cover() {
    run(
        "type Big is int[0..10000000];type A is array<Big>[len:0];
         fn main(){print(A::size);for(a in A){print(a);}}",
        "1\n[]\n",
    );
}

#[test]
fn unproved_filtered_iteration_is_not_an_invalid_domain() {
    for source in [
        "type A is int where value==0;type U is A|A;
         fn main(){for(x in U){print(x);}}",
        "type S is string[pattern:/a/];fn main(){for(x in S){print(x);}}",
        "type S is string[pattern:/a/];fn main(){print(S::size);}",
        "type U is string[pattern:/a/]|string[len:0];
         fn main(){print(U::size);}",
        "type U is string[pattern:/a/]|string[len:0];
         fn main(){for(s in U){print(s);}}",
        "type A is int where value==0;type R is array<A>[len:0..1];
         fn main(){for(x in R){print(x);}}",
    ] {
        let error = check(source.as_bytes()).unwrap_err();
        assert_eq!(error.code, "MissingEvidence", "{source}: {error:?}");
    }
}

#[test]
fn exact_unbounded_stride_algebra_can_prove_empty_results() {
    run(
        "type Even is int[0.. step 2];type Odd is int[1.. step 2];
         type FarOdd is int[1000000000001.. step 2];
         type Same is Even\\Even;type Disjoint is Even&Odd;
         type FarDisjoint is Even&FarOdd;
         type Prefix is Even&int[..5];
         type First is Even\\int[2..];
         type Outside is Even\\int[0..];
         fn main(){print(Same::size,Disjoint::size,FarDisjoint::size,
                         Prefix::size,First::size,Outside::size);
           for(x in Same){print(x);}for(x in Disjoint){print(x);}
           for(x in FarDisjoint){print(x);}
           for(x in Prefix){print(x);}for(x in First){print(x);}
           for(x in Outside){print(x);}}",
        "0 0 0 3 1 0\n0\n2\n4\n0\n",
    );
    let infinite = "type Even is int[0.. step 2];fn main(){print(Even::size);}";
    assert_eq!(
        check(infinite.as_bytes()).unwrap_err().code,
        "InvalidDomain"
    );
}

#[test]
fn infinite_union_does_not_enumerate_an_unneeded_large_operand() {
    for source in [
        "type U is string|string[len:0..1000000,chars:char['a'..'z']];
         fn main(){print(U::size);}",
        "type U is string[len:0..1000000,chars:char['a'..'z']]|string;
         fn main(){print(U::size);}",
        "type U is int[0.. step 2]|int[0..10000000 step 2];
         fn main(){print(U::size);}",
        "type U is int[0..10000000 step 2]|int[0.. step 2];
         fn main(){print(U::size);}",
        "type U is int[0..10000000 step 2|0.. step 2];
         fn main(){print(U::size);}",
        "type U is string|string[pattern:/a/];
         fn main(){print(U::size);}",
    ] {
        assert_eq!(
            check(source.as_bytes()).unwrap_err().code,
            "InvalidDomain",
            "{source}"
        );
    }
}
