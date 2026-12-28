use kakoi_core::{Span, check, ir::*, scan};

fn expect(src: &str, expected: &str) {
    let ir = check(src.as_bytes()).unwrap();
    let mut output = vec![];
    ir.interpret(&mut output).unwrap();
    assert_eq!(output, expected.as_bytes())
}
fn rejects(src: &str, code: &str, where_: &str) {
    let err = check(src.as_bytes()).unwrap_err();
    assert_eq!(err.code, code, "{src}: {err:?}");
    assert_eq!(&src[err.span.0..err.span.1], where_, "{src}");
}

#[test]
fn clock() {
    expect(include_str!("../../../examples/clock.koi"), "Saku 0\n")
}
#[test]
fn lossless_scanning() {
    let s = "/*中*/fn main() {\r\n// :) \r\nprint(\"あ\");\n}";
    let toks = scan(s.as_bytes()).unwrap();
    assert_eq!(toks.iter().map(|t| t.raw).collect::<String>(), s);
    for t in toks {
        assert_eq!(t.raw, &s[t.span.0..t.span.1]);
    }
    assert_eq!(check(b"fn main(){\xff}").unwrap_err().span, Span(10, 11));
    assert_eq!(check(b"\xe3\x81").unwrap_err().span, Span(0, 2));
}
#[test]
fn invalid_tokens() {
    for src in [
        r#"fn main(){print("\u{d800}");}"#,
        r#"fn main(){print("\u{1234567}");}"#,
        r#"fn main(){print("\u{}");}"#,
        r#"fn main(){print("\x41");}"#,
        "/*no end",
        "fn main(){print(\"a\nb\");}",
        "fn main(){\r}",
        "fn main(){😀}",
    ] {
        assert_eq!(
            check(src.as_bytes()).unwrap_err().code,
            "InvalidToken",
            "{src}"
        )
    }
}
#[test]
fn strict_spans() {
    let s = "fn main(){/*日*/ let mut h:int[0..23]=23; h += 1;}";
    let start = s.rfind("h +=").unwrap();
    assert_eq!(
        check(s.as_bytes()).unwrap_err().span,
        Span(start, start + 1)
    );
    rejects(
        "fn main(){let hour:int[0..23]=24;}",
        "ConstraintViolation",
        "hour",
    );
    rejects(
        "type H is int[0..23];fn main(){let a:H=H(20+4);}",
        "ConstraintViolation",
        "20+4",
    );
    rejects(
        "type H is int[0..23];fn main(){let h:H=H(23);print(h+1);}",
        "ConstraintViolation",
        "h+1",
    );
    rejects(
        "fn main(){let a:string[len:1]=\"é\";}",
        "ConstraintViolation",
        "a",
    );
}
#[test]
fn nominal_writes() {
    let types = "type H is int[0..23]=>wrap;type N is H;fn main(){let h:H=H(23);";
    for (body, code, at) in [
        ("let n:N=h+0;}", "WrongType", "n"),
        ("let n:N=N(h);}", "WrongType", "h"),
        ("let n:int=h;}", "WrongType", "n"),
        ("let n:N=24;}", "ConstraintViolation", "n"),
        ("let n:H[0..11]=25;}", "ConstraintViolation", "n"),
        ("let v:N=N(3)+h;}", "WrongType", "+"),
        ("print(h==N(3));}", "WrongType", "=="),
    ] {
        rejects(&format!("{types}{body}"), code, at)
    }
    expect(
        &format!("{types}let n:N=N(base(h));let w:H=h+1;print(n,w,h+1==24,base(h+1),h+1);}}"),
        "23 0 true 24 0\n",
    );
}
#[test]
fn ranges_and_forward_references() {
    expect(
        "type A is B[-3..4]=>wrap; fn main()->void{let mut a:A=5;print(a);a-=1;print(a);a=14;print(a);} type B is int[-1..6];",
        "-1\n4\n2\n",
    );
    expect(
        "type T is int[-1]=>wrap;fn main(){print(T(99),T(-100));}",
        "-1 -1\n",
    );
    rejects(
        "type T is int[1..0]=>wrap;fn main(){}",
        "InvalidPolicy",
        "wrap",
    );
    rejects("type T is int=>wrap;fn main(){}", "InvalidPolicy", "wrap");
    rejects(
        "type T is string[len:1..4]=>wrap;fn main(){}",
        "InvalidPolicy",
        "wrap",
    );
    rejects(
        "type A is B;type B is A;fn main(){}",
        "DependencyCycle",
        "A",
    );
    rejects("type T is Unknown;fn main(){}", "UnknownType", "Unknown");
}
#[test]
fn expressions() {
    expect(
        "fn main(){let value:int=2; let mut clamp:int=3;clamp+=value*4;print(10-3-1,clamp,-7/3,-7%3,7%-3, --8, !false, true>false);print();}",
        "6 11 -2 -1 1 8 true true\n\n",
    );
    expect(
        r#"fn main(){let s:string[len:2]="あ\u{1f600}";print(s,"\"\\\'\n\r\t", "猫" > "a");}"#,
        "あ😀 \"\\'\n\r\t true\n",
    );
    rejects("fn main(){print(1<2<3);}", "SyntaxError", "<");
    rejects("fn main(){print(3/(1-1));}", "ZeroDivisor", "/");
    rejects("fn main(){let mut a:int=0;print(3%a);}", "ZeroDivisor", "%");
    rejects("fn main(){print(true+1);}", "InvalidOperation", "+");
    rejects("fn main(){let a:int=1; a=2;}", "NotMutable", "a");
    rejects("fn main(){let a:int=a;}", "UnknownName", "a");
    rejects("fn main(){let mut a:int;}", "SyntaxError", ";");
    rejects(
        "fn main(){let a:int=1;let mut a:int=2;}",
        "DuplicateBinding",
        "a",
    );
    rejects(
        "fn main(){let print:int=0;print(1);}",
        "InvalidOperation",
        "print",
    );
    rejects("fn main(){print(1,);}", "SyntaxError", ")");
    rejects("fn main(){let x:int = int(1,2);}", "WrongArity", "int");
    rejects("fn main(){print(1)}", "SyntaxError", "}");
    rejects("fn main(){};", "SyntaxError", ";");
    rejects("fn main(){}fn main(){}", "DuplicateBinding", "main");
    rejects("type A is int;", "InvalidEntry", "");
}

#[test]
fn bindings_require_declared_types_and_use_let_mut() {
    expect(
        "type Percentage is int[0..100]=>clamp;fn main(){
            let initial:Percentage=120;
            let mut current:Percentage=initial;
            current=-5;
            print(initial,current);
        }",
        "100 0\n",
    );
    for source in [
        "fn main(){let inferred=1;}",
        "fn main(){let mut inferred=1;}",
    ] {
        rejects(source, "MissingType", "=");
    }
    let constructor = "type Count is int;fn main(){let value=Count(1);}";
    let error = check(constructor.as_bytes()).unwrap_err();
    assert_eq!(error.code, "MissingType");
    assert_eq!(&constructor[error.span.0..error.span.1], "=");
    assert!(error.message.contains("constructor-style declarations"));
    rejects("fn main(){var legacy:int=3;}", "ObsoleteSyntax", "var");
}
#[test]
fn resource_limits() {
    for expr in [
        "(".repeat(200) + "1",
        "2+".repeat(200) + "2",
        "int(".repeat(200) + "1",
    ] {
        let src = format!("fn main(){{print({expr});}}");
        assert_eq!(check(src.as_bytes()).unwrap_err().code, "ResourceLimit")
    }
    let body = "x=x*x;".repeat(22);
    assert_eq!(
        check(format!("fn main(){{let mut x:int=2;{body}}}").as_bytes())
            .unwrap_err()
            .code,
        "ResourceLimit"
    )
}
#[test]
fn verifier_rejects_malformed_ir() {
    let step = |ty, inst| Step {
        span: Span(0, 1),
        ty,
        inst,
    };
    let int = Some(Type::Int);
    let one = || step(int, Inst::Const(Value::Int(1.into())));
    let bad = |steps| assert!(Program(steps).verify().is_err());
    bad(vec![step(int, Inst::Apply(Op::Add, vec![0, 1]))]);
    bad(vec![
        one(),
        step(Some(Type::Bool), Inst::Apply(Op::Not, vec![0])),
    ]);
    bad(vec![one(), step(int, Inst::Apply(Op::Add, vec![0]))]);
    bad(vec![step(int, Inst::Const(Value::Bool(true)))]);
    bad(vec![
        step(None, Inst::Print(vec![])),
        step(None, Inst::Print(vec![0])),
    ]);
    bad(vec![
        one(),
        step(int, Inst::Const(Value::Int(0.into()))),
        step(int, Inst::Apply(Op::Wrap, vec![0, 0, 1])),
    ]);
}
