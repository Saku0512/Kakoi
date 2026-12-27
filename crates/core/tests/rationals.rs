use kakoi_core::check;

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
            let a = rational(1)/rational(2);
            let b = third(-1);
            let n = rational(340282366920938463463374607431768211457);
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
