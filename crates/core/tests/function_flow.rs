use kakoi_core::{
    Span, check_all,
    ir::{Edge, Inst, Program, Step, Type, Value},
    validate_declarations,
};

#[test]
fn open_guards_cannot_hide_a_strict_write() {
    for body in [
        r#"fn f(s:string)->string[len:1,prefix:"a"]{if(s in string[len:1] || s in string[prefix:"a"]){return s;}return "a";}"#,
        r#"fn f(s:string,t:string){let mut v:string=s;if(v=="a"){v=t;let x:string[len:1]=v;}}"#,
        r#"fn id(s:string)->string{return s;}fn f(s:string){if(id(s)=="a"){let x:string[len:1]=s;}}"#,
        "fn f(c:char['a'..'c'])->char['b']{if(c in char['a']){return 'b';}return c;}",
        "type D is int[0..10]=>clamp;fn f(n:int)->int[0]{if(n in int[0..10]){return 0;}let d:D=n;return base(d);}",
        r#"fn f(s:string,t:string){let mut v:string=s;if(v in string[len:1]){v=t;let x:string[len:1]=v;}}"#,
        "fn f(n:int)->int[0]{if(n>0){return n;}return 0;}",
        "fn f(n:int){if(n>0){}else{let x:int[1]=n;}}",
        "fn f(n:int){if(n+1>0){let mut x:int[1]=1;x=n;}}",
        "fn f(n:int){for(i in int[1]){if(i<n){f2(n);}}}fn f2(x:int[0]){}",
        "fn f(n:int,x:int[0]){if(n>0){f(n-1,n);}}",
        "fn f(n:int){if(n>0 && test(n)){return;}}fn test(x:int[0])->bool{return true;}",
        "fn f(n:int){if(id(n)>0){let x:int[0]=n;}}fn id(n:int)->int{return n;}",
        "fn f(s:string,n:int){if(s==\"海\"){let x:int[0]=n;}}",
        "fn f(c:char,n:int){if(c in char['a']){let x:int[0]=n;}}",
        "fn f(s:string)->string[len:1]{if(s in string[len:2]){return s;}return \"a\";}",
        "fn f(s:string,t:string)->string[len:1]{if(s in string[len:1]){return t;}return \"a\";}",
        "fn f(n:int){if(id(n) in int[0]){let x:int[0]=n;}}fn id(x:int)->int{return x;}",
    ] {
        let source = format!("{body}fn main(){{}}");
        let errors = validate_declarations(body.as_bytes()).unwrap_err();
        assert_eq!(errors, check_all(source.as_bytes()).unwrap_err(), "{body}");
        assert_eq!(errors.len(), 1, "{body}: {errors:?}");
        assert_eq!(errors[0].code, "MissingEvidence", "{body}");
        assert_eq!(errors[0].phase, 7, "{body}");
    }
}

#[test]
fn combined_and_surviving_guards_prove_strict_returns() {
    for body in [
        r#"fn f(s:string)->string[len:1,prefix:"a"]{if(s in string[len:1] && s in string[prefix:"a"]){return s;}return "a";}"#,
        r#"fn f(s:string[len:1])->string[len:1,prefix:"a"]{if(s in string[prefix:"a"]){return s;}return "a";}"#,
        r#"fn f(s:string)->string[len:1]{if(s=="海"){return s;}return "a";}"#,
        r#"fn f(s:string)->string[bytes:3]{if("海"!=s){return "猫";}return s;}"#,
        r#"fn f(s:string[len:2])->int{if(s!="a"){return 1;}}"#,
        "fn f(c:char['a'..'b'])->char['b']{if(c in char['a']){return 'b';}return c;}",
        "fn f(c:char)->char['d']{if(c in char['a'..'d'] && c in char['d'..'z']){return c;}return 'd';}",
        r"fn f(c:char['\u{d7ff}'..'\u{e000}'])->char['\u{e000}']{if('\u{d7ff}'<c){return c;}return '\u{e000}';}",
        "fn f(c:char)->char['a']{if('a'!=c){return 'a';}return c;}",
        "type D is int[0..10]=>clamp;fn f(n:int)->int[0|10]{if(n in int[1..9]){return 0;}let d:D=n;return base(d);}",
        "type D is int[0..10]=>clamp;fn f(n:int)->int[0|10]{if(n in int[0..10]){return 0;}let d:D=n;return base(d);}",
        "fn f(n:int[1..0])->int[1..0]{return n;}",
        "fn f()->int[1..0]{return f();}",
    ] {
        check_body(body);
    }
    let bad = b"fn f(n:int[1..0])->int[1..0]{return missing;}";
    let errors = validate_declarations(bad).unwrap_err();
    assert_eq!(errors[0].code, "UnknownName");
}

#[test]
fn negative_text_guards_and_intersections_follow_the_value() {
    for body in [
        r#"fn f(s:string)->int{if(s in string[len:1]){return 1;}if(!(s in string[len:1])){return 2;}}"#,
        r#"fn f(s:string)->int{if(s=="海"){return 1;}if("海"!=s){return 2;}}"#,
        r#"fn f(s:string)->int{if(s in string[len:1]){return 1;}if(s!="海"){return 2;}}"#,
        r#"fn f(s:string)->string{if(s in string[prefix:"",suffix:""]){return s;}}"#,
        r#"fn f(s:string)->string[len:2]{if(s in string[len:1..2] && s in string[len:2..3]){return s;}return "ab";}"#,
        r#"fn f(s:string[bytes:1..2])->string[bytes:2]{if(s in string[bytes:2..3]){return s;}return "ab";}"#,
        r#"fn f(s:string[len:1])->int{if(!(s in string[len:2])){return 1;}}"#,
        r#"fn f(s:string[prefix:"a"])->int{if(!(s in string[prefix:"b"])){return 1;}}"#,
    ] {
        check_body(body);
    }
    for body in [
        r#"fn f(s:string,t:string)->int{let mut v:string=s;if(v=="a"){return 1;}v=t;if(v!="a"){return 2;}}"#,
        r#"fn f(s:string)->int{if(s=="a"){return 1;}if(s!="ab"){return 2;}}"#,
        r#"fn f(s:string)->int{if(s in string[len:1]){return 1;}if(!(s in string[len:1..2])){return 2;}}"#,
        r#"fn f(s:string[len:1])->int{if(!(s in string[bytes:3])){return 1;}}"#,
    ] {
        let errors = validate_declarations(body.as_bytes()).unwrap_err();
        assert_eq!(errors[0].code, "MissingReturn", "{body}");
    }
}

#[test]
fn guards_survive_only_on_the_corresponding_edges() {
    for body in [
        "fn f(s:string)->string{if(s in string){return s;}}",
        "fn f(c:char)->char{if(c in char){return c;}}",
        "fn f(s:string[len:1])->string{if(s in string[len:1..2]){return s;}}",
        r#"fn f(s:string)->string[len:1]{if(s in string[len:1] && s in string[prefix:"a"]){return s;}return "a";}"#,
        "fn f(n:int)->int[0]{if(0==n){return n;}return 0;}",
        "fn f(n:int)->int[0]{if(n!=0){return 0;}return n;}",
        "fn f(n:int)->int[0..9]{if(!(n in int[0..9])){return 0;}return n;}",
        "fn f(n:int){if(n in int[0..9] && test(n)){return;}}fn test(x:int[0..9])->bool{return true;}",
        "fn f(n:int)->int{let mut x:int=n;for(i in int[1..2]){x+=i;}return x;}",
        "type D is int[0..9]=>wrap;fn f(n:int)->int[0..9]{let d:D=n;return base(d);}",
        r"type N is int \ int[0];fn f(n:N)->int{if(base(n)!=0){return 1;}}",
        "fn f(s:string)->string[len:1]{if(s in string[len:1]){return s;}return \"a\";}",
        "fn f(c:char)->char['a']{if(c in char['a']){return c;}return 'a';}",
        "fn f(n:int)->int{if(n>0){return g(n);}return 0;}fn g(n:int)->int{return f(n);}",
    ] {
        check_body(body);
    }
}

fn check_body(body: &str) {
    validate_declarations(body.as_bytes()).unwrap_or_else(|e| panic!("{body}: {e:?}"));
    let source = format!("{body}fn main(){{}}");
    let program = check_all(source.as_bytes()).unwrap_or_else(|e| panic!("{body}: {e:?}"));
    program.verify_source(&source).unwrap();
}

#[test]
fn failing_calls_and_independent_diagnostics_keep_their_sites() {
    let source = "/* 海 */ fn f(n:int)->int{return f(lost);f();}fn main(){}";
    let errors = check_all(source.as_bytes()).unwrap_err();
    assert_eq!(
        errors,
        validate_declarations(source.as_bytes()).unwrap_err()
    );
    let lost = source.find("lost").unwrap();
    let call = source.find("f()").unwrap();
    let actual = errors.iter().map(|e| (e.code, e.span)).collect::<Vec<_>>();
    assert_eq!(
        actual,
        [
            ("UnknownName", Span(lost, lost + 4)),
            ("WrongArity", Span(call, call + 1)),
        ]
    );
}

#[test]
fn nested_returns_keep_their_spans_and_a_single_call_site() {
    let source = "fn main(){print(f(7));}fn f(n:int)->int[0..9]{
        for(i in int[1..100000000000000000000]){for(j in int[1]){
            if(n in int[0..9]){return n;}else{return 0;}
        }}}";
    let program = check_all(source.as_bytes()).unwrap();
    program.verify_source(source).unwrap();
    let mut calls = 0;
    let mut returns = vec![];
    for step in &program.0 {
        match step.inst {
            Inst::Call { .. } => {
                assert_eq!(step.ty, Some(Type::Int));
                calls += 1;
            }
            Inst::Return(Some(_)) => returns.push(step.span.0),
            _ => {}
        }
    }
    returns.sort_unstable();
    assert_eq!(calls, 1);
    let first = source.find("return").unwrap();
    let last = source.rfind("return").unwrap();
    assert_eq!(returns, [first, last]);
    let mut output = vec![];
    program.interpret(&mut output).unwrap();
    assert_eq!(output, b"7\n");
}

fn forward_call() -> Program {
    let step = |inst, ty| Step {
        span: Span(0, 1),
        ty,
        inst,
    };
    let function = |name: &str, parameters, result| {
        step(
            Inst::Function {
                name: name.into(),
                parameters,
                result,
            },
            None,
        )
    };
    let int = Some(Type::Int);
    Program(vec![
        function("main", vec![], None),
        step(Inst::Block, None),
        step(Inst::Const(Value::Int(1.into())), int),
        step(
            Inst::Call {
                function: 1,
                args: vec![2],
            },
            int,
        ),
        step(Inst::Return(None), None),
        function("id", vec![Type::Int], int),
        step(Inst::Block, None),
        step(Inst::Param, int),
        step(Inst::Return(Some(7)), None),
    ])
}

#[test]
fn reject_malformed_kir_before_execution() {
    forward_call().verify().unwrap();
    for case in 0..8 {
        let mut program = forward_call();
        let steps = &mut program.0;
        match case {
            0 => steps[3].ty = Some(Type::Bool),
            1 => steps[7].ty = Some(Type::Bool),
            2 => steps[8].inst = Inst::Return(Some(2)),
            3 => steps[8].inst = Inst::Return(None),
            4 => {
                steps.pop();
            }
            5 => {
                steps[4].inst = Inst::Jump(Edge {
                    target: 6,
                    args: vec![2],
                });
            }
            6 | 7 => {
                let Inst::Call { function, args } = &mut steps[3].inst else {
                    unreachable!()
                };
                if case == 6 {
                    *function = usize::MAX;
                } else {
                    args.clear();
                }
            }
            _ => unreachable!(),
        }
        assert!(program.verify().is_err(), "case {case}");
    }
}
