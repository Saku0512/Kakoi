use kakoi_core::check;

#[test]
fn keep_finite_conversion_and_arithmetic_images() {
    let program = check(b"
        fn convert(x:int[0|2])->rational[0|2]{return rational(x);}
        fn twice(x:rational[1/2|1])->rational[1|2]{return x*rational(2);}
        fn neg(x:rational[1/3|1])->rational[-1|-1/3]{return -x;}
        fn divide(x:rational[0|2])->rational[1/2]{return rational(1)/x;}
        fn integer(x:int[1..3])->bool{return rational(x) in rational[1/2|3/2];}
        fn main(){print(convert(2),twice(rational(1)/rational(2)),neg(rational(1)),divide(rational(2)),integer(2));}
    ").unwrap();
    let mut output = Vec::new();
    program.interpret(&mut output).unwrap();
    assert_eq!(output, b"2 1 -1 1/2 false\n");
}

#[test]
fn rational_comparisons_narrow_both_branches_and_check_known_divisors() {
    for guard in ["x==rational(0)", "rational(0)==x"] {
        let source = format!(
            "fn div(x:rational)->rational{{if({guard}){{return rational(1)/x;}}return x;}}fn main(){{}}"
        );
        assert_eq!(check(source.as_bytes()).unwrap_err().code, "ZeroDivisor");
    }
    let program = check(
        b"
        fn bounded(x:rational[0..1])->int{if(x<=rational(2)){return 1;}}
        fn lower(x:rational)->rational[..0){if(rational(0)<=x){return -rational(1);}return x;}
        fn main(){print(bounded(rational(1)),lower(-rational(2)));}
    ",
    )
    .unwrap();
    let mut output = Vec::new();
    program.interpret(&mut output).unwrap();
    assert_eq!(output, b"1 -2\n");
}

#[test]
fn exact_values_and_contextual_endpoints() {
    let source = b"
        type Unit is rational[0..1];
        type Half is Unit[0..2/4];
        type Choices is rational[-2/4 | 0 | 1/2 | 2/4];
        type Positive is rational where value > rational(0);
        fn third(n:int)->rational { return rational(n)/rational(3); }
        fn inside(x:rational)->bool { return x in Half; }
        fn main() {
            let a: rational = rational(1)/rational(2);
            let b: rational = third(-1);
            let n: rational = rational(340282366920938463463374607431768211457);
            print(a, b, a+b, b-a, a*b, a/b, -b, n*n/n, 1/2);
            print(Positive(a), Choices::size, Half::max, inside(a), b in Unit, a in Choices, a in rational(1/2..2/3], a in rational[..1/2));
            print(rational(0)/rational(-9), a+a, a+a==rational(1), b< -a, b >= -a);
        }";
    let program = check(source).unwrap();
    let mut output = vec![];
    program.interpret(&mut output).unwrap();
    assert_eq!(output, b"1/2 -1/3 1/6 -5/6 -1/6 -3/2 1/3 340282366920938463463374607431768211457 0\n1/2 3 1/2 true false true false false\n0 1 true false true\n");
}

#[test]
fn reject_invalid_conversions_constraints_and_zero_divisors() {
    for (source, code) in [
        ("fn main(){let x:rational=1;}", "WrongType"),
        ("fn main(){print(rational(true));}", "WrongType"),
        (
            "type N is int;fn main(){print(rational(N(3)));}",
            "WrongType",
        ),
        ("type R is rational;fn main(){print(R(3));}", "WrongType"),
        ("fn main(){print(int(rational(2)));}", "WrongType"),
        ("fn main(){print(rational(3)+2);}", "InvalidOperation"),
        (
            "fn main(){print(rational(3)%rational(2));}",
            "InvalidOperation",
        ),
        ("fn main(){print(rational(1)/rational(0));}", "ZeroDivisor"),
        (
            "fn f(x:rational)->rational{return x/(rational(1)-rational(1));}fn main(){}",
            "ZeroDivisor",
        ),
        (
            "type N is rational[0..1/0];fn main(){}",
            "InvalidDeclaration",
        ),
        (
            "type N is rational[2/0..0];fn main(){}",
            "InvalidDeclaration",
        ),
        ("type N is int[2/2];fn main(){}", "InvalidDeclaration"),
        ("type N is rational[0.5];fn main(){}", "InvalidDeclaration"),
        (
            "type N is rational[0..1 step 1];fn main(){}",
            "InvalidDeclaration",
        ),
        (
            "type N is rational[1/3..2/3];fn main(){print(N(rational(0)));}",
            "ConstraintViolation",
        ),
    ] {
        assert_eq!(check(source.as_bytes()).unwrap_err().code, code, "{source}");
    }
}
