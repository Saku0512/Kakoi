use kakoi_core::{Binary64, check};

#[test]
fn checker_observes_the_rounded_value_and_signed_zero() {
    let declarations = "type One is float where value == 1.0;
        type NegativeZero is float where value == 0.0 && 1.0/value < 0.0;
        type NotANumber is float where value != value;";
    for (domain, input, accepted) in [
        (
            "One",
            "1.00000000000000011102230246251565404236316680908203125",
            true,
        ),
        (
            "One",
            "1.00000000000000011102230246251565404236316680908203126",
            false,
        ),
        ("NegativeZero", "-0.0/2.0", true),
        ("NegativeZero", "0.0/2.0", false),
        ("NotANumber", "0.0/0.0", true),
        ("NotANumber", "1.0/0.0", false),
    ] {
        let src = format!("{declarations}fn main(){{let x:{domain}={input};print(x);}}");
        let result = check(src.as_bytes());
        if accepted {
            result.unwrap().verify_source(&src).unwrap();
        } else {
            assert_eq!(result.unwrap_err().code, "ConstraintViolation");
        }
    }
}

#[test]
fn nan_is_canonical_and_both_zero_representations_survive() {
    let nan = Binary64::new(f64::NAN);
    assert_eq!(Binary64::new(f64::from_bits(0xfff8_0000_0000_1234)), nan);
    assert_ne!(Binary64::new(0.0), Binary64::new(-0.0));
}

#[test]
fn float_constructor_in_closed_predicate() {
    for (input, valid) in [("1.0", true), ("1.5", false)] {
        let source =
            format!("type P is float where value == float(1.0); fn main(){{print(P({input}));}}");
        let result = check(source.as_bytes());
        if valid {
            assert!(result.is_ok(), "{result:?}");
        } else {
            assert_eq!(result.unwrap_err().code, "ConstraintViolation");
        }
    }
}

#[test]
fn partial_equality_does_not_extend_to_fields() {
    let bad = "type Point is struct {x:float;};fn main(){let p:Point={x:0.0};print(p==p);}";
    assert_eq!(check(bad.as_bytes()).unwrap_err().code, "InvalidOperation");

    let good = "type Ordered is float where value==value;
        type Point is struct {x:Ordered;};fn main(){
        let a:Point={x:-0.0};let b:Point={x:0.0};print(a==b,a!=b);
    }";
    let mut output = Vec::new();
    check(good.as_bytes())
        .unwrap()
        .interpret(&mut output)
        .unwrap();
    assert_eq!(output, b"true false\n");
}

#[test]
fn float_ranges_apply_open_endpoints_and_exclude_nan() {
    let source = "type Unit is float[0.0..1.0];
        fn test(x:float){
            print(x in float(0.0..1.0],x in float[0.0..1.0),x in Unit);
        }
        fn main(){test(0.0);test(0.5);test(1.0);test(0.0/0.0);
            print(-1.0/0.0 in float[..0.0],1.0/0.0 in float[0.0..]);
        }";
    let mut output = Vec::new();
    check(source.as_bytes())
        .unwrap()
        .interpret(&mut output)
        .unwrap();
    assert_eq!(
        output,
        b"false true true\ntrue true true\ntrue false true\nfalse false false\ntrue true\n"
    );
    for source in [
        "fn main(){let x:float(0.0..1.0]=0.0;}",
        "fn main(){let x:float[0.0..1.0)=1.0;}",
        "fn main(){let x:float[-1.0..1.0]=0.0/0.0;}",
    ] {
        assert_eq!(
            check(source.as_bytes()).unwrap_err().code,
            "ConstraintViolation"
        );
    }
}
