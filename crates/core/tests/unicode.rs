use kakoi_core::{Span, check, scan};

fn run(src: &str, expected: &str) {
    let program = check(src.as_bytes()).unwrap_or_else(|e| panic!("{src}: {e:?}"));
    let mut output = vec![];
    program.interpret(&mut output).unwrap();
    assert_eq!(output, expected.as_bytes(), "{src}");
}
fn reject(src: &str, code: &str, token: &str) {
    let e = check(src.as_bytes()).unwrap_err();
    assert_eq!((e.code, &src[e.span.0..e.span.1]), (code, token), "{src}");
}
#[test]
fn character_tokens_keep_original_byte_spans() {
    for (bad, span) in [
        ("''", "''"),
        ("'猫a'", "'猫a'"),
        ("'é'", "'é'"),
        (r"'\q'", r"'\q"),
        (r"'\u{D800}'", r"'\u{D800}"),
        (r"'\u{110000}'", r"'\u{110000}"),
    ] {
        let prefix = "/*日本*/";
        let e = scan(format!("{prefix}{bad}").as_bytes()).unwrap_err();
        assert_eq!(
            (e.code, e.span),
            (
                "InvalidToken",
                Span(prefix.len(), prefix.len() + span.len())
            )
        );
    }
    run(
        r#"fn main(){print('\u{0}','\'','\"','\\','\n','\t','\r','🌙','\u{10ffff}');}"#,
        "\0 ' \" \\ \n \t \r 🌙 \u{10ffff}\n",
    );
}

#[test]
fn scalar_ranges_are_typed_and_refined() {
    run(
        r"type Edge is char['\u{d7ff}'..'\u{e000}'];type E is char['z'..'a'];
 type Letters is C['A'..'Z'|'猫'];type C is char['B'..'z'|'猫'];
 fn main(){let mut x:Letters='猫';print(x,'A' in Letters,'B' in Letters,'Z' in Letters,'a' in E);
 x='Z';print(base(x),x<'猫','\u{d7ff}' in Edge,'\u{e000}' in Edge,'\u{e001}' in Edge);}",
        "猫 false true true false\nZ true true true false\n",
    );
    for (s, code, at) in [
        (
            "type C is char[65];fn main(){}",
            "InvalidDeclaration",
            "[65]",
        ),
        (
            "type C is char['A'..2];fn main(){}",
            "InvalidDeclaration",
            "['A'..2]",
        ),
        (
            "type C is char['猫']=>clamp;fn main(){}",
            "InvalidPolicy",
            "clamp",
        ),
        ("fn main(){let c:char=65;}", "WrongType", "c"),
        (r#"fn main(){print('a'=="a");}"#, "InvalidOperation", "=="),
        ("fn main(){print('a' in string);}", "WrongType", "in"),
        (
            "type C is char;type D is C;fn main(){let x:D=C('a');}",
            "WrongType",
            "x",
        ),
        (
            "fn main(){let mut c:char['猫']='猫';c='犬';}",
            "ConstraintViolation",
            "c",
        ),
        ("fn main(){print('a'+1);}", "InvalidOperation", "+"),
    ] {
        reject(s, code, at);
    }
}
#[test]
fn utf8_conditions_compose_and_keep_refinements() {
    run(
        r#"type File is string[suffix:".koi",len:5..9];type Label is File[prefix:"海",bytes:7..10];
 fn main(){let mut f:Label="海.koi";if(f in File){f="海a.koi";}
 print(f,"a.koi" in Label,"海.koi" in Label,"海.koi" in Label[len:6]);
 print("é" in string[len:2,bytes:3],"é" in string[prefix:"e"],"a\u{0}b" in string[suffix:"\u{0}b",bytes:3]);
 print("" in string[prefix:"",suffix:"",bytes:0],"A" in string[prefix:"a"]);}"#,
        "海a.koi false true false\ntrue false true\ntrue false\n",
    );
    for (rule, key) in [
        (r#"prefix:"a""#, "prefix"),
        (r#"suffix:".koi""#, "suffix"),
        ("len:2", "len"),
        ("bytes:2", "bytes"),
        ("len:2,bytes:2", "bytes"),
    ] {
        let src = format!(r#"fn main(){{let s:string[{rule}]="海";}}"#);
        let e = check(src.as_bytes()).unwrap_err();
        assert_eq!(e.code, "ConstraintViolation");
        assert!(e.evidence.unwrap().expected.contains(key), "{src}");
    }
    reject(
        r#"type T is string[len:1,len:2];fn main(){}"#,
        "InvalidDeclaration",
        "len",
    );
    reject(
        "type T is string[bytes:-1..2];fn main(){}",
        "InvalidDeclaration",
        "[bytes:-1..2]",
    );
}

#[test]
fn text_checks_use_declaration_order_between_layers_and_ascii_order_within() {
    for (src, key) in [
        (
            r#"type S is string[len:2];fn main(){let v:S[bytes:1]="猫";}"#,
            "len",
        ),
        (
            r#"type S is string[suffix:"a",prefix:"b"];fn main(){let v:S="x";}"#,
            "prefix",
        ),
        (
            r#"type S is string[prefix:"a"];type T is S[prefix:"ab"];fn main(){let v:T="ax";}"#,
            "prefix",
        ),
    ] {
        let e = check(src.as_bytes()).unwrap_err();
        assert_eq!(e.code, "ConstraintViolation");
        assert!(e.evidence.unwrap().expected.contains(key));
    }
    for key in ["bytes", "len"] {
        let src = format!("type S is string[{key}:'a'..'z'];fn main(){{}}");
        assert_eq!(
            check(src.as_bytes()).unwrap_err().code,
            "InvalidDeclaration"
        );
    }
    run(
        r#"type S is string[bytes:2..1];fn main(){print("" in S,"猫" in S);}"#,
        "false false\n",
    );
}

#[test]
fn char_membership_uses_dense_ranks_and_preserves_the_candidate() {
    use kakoi_core::ir::{Op, Value};
    for (c, rank) in [
        ('\0', 0),
        ('\u{d7ff}', 0xd7ff),
        ('\u{e000}', 0xd800),
        ('\u{10ffff}', 0x10f7ff),
    ] {
        assert_eq!(
            Op::ScalarRank.eval(&[&Value::Char(c)]),
            Ok(Value::Int(rank.into()))
        );
    }
    run(
        "type A is char;type B is char['猫'];fn main(){let x:A=A('猫');let y:B=base(x);print(x in B,x,y,base(x)==base(y));}",
        "true 猫 猫 true\n",
    );
    for policy in ["clamp", "wrap", "bounce"] {
        let src = format!("type C is char['a'..'z']=>{policy};fn main(){{}}");
        reject(&src, "InvalidPolicy", policy);
    }
}

#[test]
fn invalid_ranges_are_not_feature_gaps() {
    for (ty, at) in [
        ("char['a'..'z' step 2]", "step"),
        ("C['あ'..'ん' step 1]", "step"),
        ("C('あ'..'ん' step 1]", "step"),
        ("C[bytes:..2]", "[bytes:..2]"),
        ("C[1..]", "[1..]"),
        ("C[..1]", "[..1]"),
        ("C[1|'a'..]", "[1|'a'..]"),
        ("C['a'..'z'|..1]", "['a'..'z'|..1]"),
        ("string[bytes:-1..]", "[bytes:-1..]"),
        ("string[bytes:..-1]", "[bytes:..-1]"),
        ("string[bytes:..'a']", "[bytes:..'a']"),
        ("string[bytes:0..8 step 0]", "step"),
        ("string[len:..4 step 2]", "step"),
        ("string[len:1..,bytes:-1..4]", "[len:1..,bytes:-1..4]"),
        ("string[len:1..,len:2]", "len"),
    ] {
        let src = format!("type T is {ty};type C is char;fn main(){{}}");
        let e = check(src.as_bytes()).unwrap_err();
        let pos = src.rfind(at).unwrap();
        assert_eq!(
            (e.code, e.phase, e.span),
            ("InvalidDeclaration", 4, Span(pos, pos + at.len())),
            "{src}"
        );
    }
    for ty in ["string[bytes:..4]", "string[len:1..4 step 2]"] {
        let src = format!("type T is {ty};fn main(){{}}");
        assert_eq!(
            check(src.as_bytes()).unwrap_err().code,
            "UnsupportedCore",
            "{src}"
        );
    }
    run(
        "fn main(){print('a' in char('a'..'c'],'b' in char('a'..'c'],
            'z' in char[..'z'),'猫' in char['猫'..]);}",
        "false true false true\n",
    );
    reject(
        "type T is char['a'..'z' step 2];fn main(){let x:int=;}",
        "SyntaxError",
        ";",
    );
}

#[test]
fn string_chars_uses_unicode_character_domains() {
    run(
        r#"type Name is string[chars:Allowed];
        type Allowed is (char['a'..'z'] | char['猫'|'🌙']) \ char['q'];
        fn valid(s:string)->bool{return s in Name;}
        fn main(){print(valid(""),valid("猫🌙"),valid("abc"),valid("q"),valid("é"),valid("é"));}"#,
        "true true true false false false\n",
    );
    run(
        r#"type NotA is char \ char['a'];type S is string[chars:NotA];
        fn guarded(s:string){if(s in S){let value:S=s;print(value);}}
        fn main(){print("" in S,"🌙" in S,"a" in S);guarded("猫");}"#,
        "true true false\n猫\n",
    );
    let e = check("type C is string[chars:char['a'..'z']];fn main(){let x:C=\"a猫\";}".as_bytes())
        .unwrap_err();
    assert_eq!(e.code, "ConstraintViolation");
    assert!(e.evidence.unwrap().expected.contains("chars"));
    reject(
        "type C is string[chars:int];fn main(){}",
        "WrongType",
        "int",
    );
    reject(
        "type C is string[chars:char[3]];fn main(){}",
        "InvalidDeclaration",
        "[3]",
    );
    run(
        r#"type Alphabet is (char['a'..'z'] & char['m'..'z']) | char['\u{10ffff}'];
        fn main(){print("m" in string[chars:Alphabet],"a" in string[chars:Alphabet],"\u{10ffff}" in string[chars:Alphabet]);}"#,
        "true false true\n",
    );
}

#[test]
fn unicode_escape_diagnostic_includes_the_first_invalid_scalar() {
    for (literal, marked) in [
        (r"'\u{}'", r"'\u{}"),
        (r"'\u{日}'", r"'\u{日"),
        (r"'\u{12345678}'", r"'\u{1234567"),
        (r#""\u{41X}""#, r#""\u{41X"#),
    ] {
        let prefix = "/*猫*/";
        let e = scan(format!("{prefix}{literal}").as_bytes()).unwrap_err();
        assert_eq!(
            (e.code, e.span),
            (
                "InvalidToken",
                Span(prefix.len(), prefix.len() + marked.len())
            ),
            "{literal}"
        );
    }
}
