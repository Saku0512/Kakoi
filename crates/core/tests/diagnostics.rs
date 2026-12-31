use kakoi_core::{Kind, PatternAtom, PatternPart, Repetition, Span, check, scan};
use std::io::{self, Write};

fn reject(src: &str, code: &str, token: &str) {
    reject_at(src, code, token, src.rfind(token).unwrap());
}

fn reject_at(src: &str, code: &str, token: &str, start: usize) {
    let err = check(src.as_bytes()).unwrap_err();
    assert_eq!(
        (err.code, err.span),
        (code, Span(start, start + token.len())),
        "{src}: {err:?}"
    );
}

#[test]
fn pattern_position_and_escaping() {
    for literal in [
        r"/^[A-Z]{3}-[0-9]{4}$/",
        r"/a\/b/",
        r"/a\\/",
        r"/\\\//",
        r"/[^a-z]+/",
        r"/(a|b)*海?/",
        r"/\u{1f41a}{2,}/",
    ] {
        let src = format!("/*海*/ type T is string[/*note*/pattern : {literal}];fn main(){{}}");
        let tokens = scan(src.as_bytes()).unwrap();
        assert_eq!(tokens.iter().map(|t| t.raw).collect::<String>(), src);
        assert!(
            tokens
                .iter()
                .any(|t| t.raw == literal && &src[t.span.0..t.span.1] == literal)
        );
        check(src.as_bytes()).unwrap();
    }
    check(br#"type T is string[len: 2, pattern: /a\/b/];fn main(){}"#).unwrap();
}

#[test]
fn pattern_tokens_preserve_structure_without_expanding_counts() {
    let src = r"type T is string[pattern:/^(海|[^a-z\]]){0002,999999999999999999999}$/];";
    let tokens = scan(src.as_bytes()).unwrap();
    let pattern = tokens
        .iter()
        .find_map(|t| match &t.kind {
            Kind::Pattern(p) => Some(p),
            _ => None,
        })
        .unwrap();
    assert!(pattern.anchored_start && pattern.anchored_end);
    assert_eq!(
        pattern.source.as_ref(),
        r"^(海|[^a-z\]]){0002,999999999999999999999}$"
    );
    assert_eq!(
        pattern.parts,
        vec![
            PatternPart::GroupStart,
            PatternPart::Atom(PatternAtom::Literal('海')),
            PatternPart::Alternative,
            PatternPart::Atom(PatternAtom::Class {
                negated: true,
                ranges: vec![('a', 'z'), (']', ']')]
            }),
            PatternPart::GroupEnd,
            PatternPart::Repeat(Repetition {
                min: "2".into(),
                max: Some("999999999999999999999".into())
            }),
        ]
    );
}

#[test]
fn oversized_pattern_reports_incomplete_check() {
    let src = format!("type T is string[pattern:/{} /];", "a".repeat(1_048_577));
    assert_eq!(scan(src.as_bytes()).unwrap_err().code, "ResourceLimit");
}

#[test]
fn malformed_patterns_are_input_errors() {
    for literal in [
        r"//",
        r"/*a/",
        r"/a\/",
        r"/[z-a]/",
        r"/\x/",
        r"/a{3,2}/",
        r"/(a|)/",
        r"/(|a)/",
        r"/()/",
        r"/[]/",
        r"/[a-]/",
        r"/a{}/",
        r"/a{,2}/",
        r"/a|/",
        r"/a**/",
        r"/[a/",
        r"/\u{D800}/",
    ] {
        let src = format!("type T is string[pattern: {literal}\r\n]; fn main(){{}}");
        reject(&src, "InvalidToken", literal);
    }
    reject("type T is string[pattern: /あ\\", "InvalidToken", "/あ\\");
    reject(
        "type T is string[pattern: /a\\\nb/];",
        "InvalidToken",
        "/a\\",
    );
}

#[test]
fn pattern_remains_contextual() {
    let src =
        "fn main(){let pattern: /* note */ int=12; print(pattern/ /* divisor */ 3); // end\n}";
    let mut out = vec![];
    check(src.as_bytes()).unwrap().interpret(&mut out).unwrap();
    assert_eq!(out, b"4\n");
    reject(
        "fn main(a:int,pattern: // note\nint) {}",
        "InvalidEntry",
        "main",
    );
    check(b"fn main(){print({a:1,pattern: /* note */ 2});}").unwrap();
}

#[test]
fn syntax_depends_on_position() {
    for (src, bad) in [
        ("fn main(){ let x: int[bad] = 1; }", "bad"),
        ("fn main(){let x:int[len: nope]=1;}", "nope"),
        ("type X is string[len:1, unknown:2]; fn main(){}", "unknown"),
        ("type X is int & ; fn main(){}", ";"),
        ("fn main(){let x:int = 1 & 2;}", "&"),
        ("fn main(){let x:int = 1 | 2;}", "|"),
        (r"fn main(){let x:int = 1 \ 2;}", r"\"),
        ("fn main(){let if:int = 1;}", "if"),
        ("fn main(){let x:int=1 if(true){}}", "if"),
        ("fn main(){let x:int=1 && ;}", ";"),
        ("fn main(){let x:int = 1 @ 2;}", "@"),
        ("fn main(){let x:bool = true && false & true;}", "&"),
        ("fn main(){let x:float = 1.0 & 2;}", "&"),
        ("fn main(){let x:float = 1.;}", ";"),
        ("fn main(){let x:X = X::bogus;}", "bogus"),
        ("type T is string[len:1/2];fn main(){}", "]"),
        ("type T is int[..];fn main(){}", "]"),
        ("type T is string[pattern: 42];fn main(){}", "42"),
    ] {
        reject(src, "SyntaxError", bad)
    }
    for src in [
        "type T is int[1..5] & int[3..7];fn main(){}",
        "type T is int[1] | int[2];fn main(){}",
        r"type T is int[1..2] \ int[1];fn main(){}",
        "type T is int[2];fn main(){let x:bool=2 in T;}",
    ] {
        check(src.as_bytes()).unwrap();
    }
    reject("fn main(){let x:bool=2 in T;}", "UnknownType", "T");
    for (src, at) in [("type T is string[lex:\"abc\"..];fn main(){}", "lex")] {
        reject(src, "UnsupportedCore", at)
    }
}

#[test]
fn main_signature_syntax_before_entry_rules() {
    for (src, token) in [
        ("fn main( { }", "{"),
        ("fn main(x:int) {", ""),
        ("fn main() -> int {let x:int=;}", ";"),
        ("fn main() {} fn main( { }", "{"),
        ("fn main(", ""),
        ("fn main(x", ""),
        ("fn main(x int){}", "int"),
        ("fn main(x:){} ", ")"),
        ("fn main(x:int,){}", ")"),
        ("fn main(x:int {}", "{"),
        ("fn main() ->", ""),
        ("fn main() -> {}", "{"),
        ("fn main()->int & {}", "{"),
        ("fn main()->int", ""),
        ("fn main() -> void -> int {}", "->"),
    ] {
        reject(src, "SyntaxError", token)
    }
    for src in [
        "fn main(x:int){}",
        "fn main(x: string[len:2], y:bool)->void {}",
        "fn main()->int{}",
        "fn main()->int{return 1;}",
        "fn main()->i32{}",
        "fn main(x:array<int>){}",
        "fn main()->Unknown{}",
        "fn main(x:int[0..2] & int[2..5]){}",
    ] {
        reject(src, "InvalidEntry", "main")
    }
    for src in [
        "fn main(){}",
        "fn main() -> void {}",
        "fn main(/*ok*/)-> /*ok*/ void {}",
    ] {
        check(src.as_bytes()).unwrap();
    }
}

struct BrokenWriter {
    fail_write: bool,
}
impl Write for BrokenWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.fail_write {
            Err(io::Error::other("write failed"))
        } else {
            Ok(buf.len())
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::other("flush failed"))
    }
}

#[test]
fn interpreter_propagates_both_output_errors() {
    let ir = check(b"fn main(){print(1);}").unwrap();
    for (fail_write, expected) in [(true, "write failed"), (false, "flush failed")] {
        let error = ir.interpret(BrokenWriter { fail_write }).unwrap_err();
        assert_eq!(
            kakoi_core::output_failure(error),
            (5, format!("Kakoi output error: {expected}"))
        );
    }
}

#[test]
fn nested_constraints_respect_the_type_budget() {
    std::thread::Builder::new()
        .name("nested-type-budget".into())
        .stack_size(4 * 1024 * 1024)
        .spawn(|| {
            let src = format!(
                "type T is {}string{};fn main(){{}}",
                "string[chars:".repeat(100),
                "]".repeat(100)
            );
            assert_eq!(check(src.as_bytes()).unwrap_err().code, "ResourceLimit");
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn signatures_require_a_complete_parameter_list_and_result() {
    for sig in [
        "fn main(x: int, y: string[len: 2]) -> void",
        "fn helper(x: array<array<int>>) -> bool",
        "fn main() -> struct { value: int; }",
    ] {
        // Cut at token boundaries. A prefix within a word can become
        // another token (for example, the reserved word "in" in "int").
        for t in scan(sig.as_bytes()).unwrap() {
            reject(&sig[..t.span.1], "SyntaxError", "");
        }
    }
    let fragment = "fn helper(a:int) -> bool {return true;}";
    assert!(kakoi_core::validate_declarations(fragment.as_bytes()).is_ok());
    reject(fragment, "InvalidEntry", "");
}

#[test]
fn scan_past_unsupported_constructs_before_classifying() {
    for (src, bad) in [
        ("type T is string[pattern:/abc/]", ""),
        ("fn main(){ let t: int & int = ; }", ";"),
        ("fn main(){ let t: array<int> = [1 & 2]; }", "&"),
        ("fn main(){ let t: array<int> = [1,]; }", "]"),
        ("fn main(){ let t: struct{x:int;} = { x:1 & 2 }; }", "&"),
        ("fn main(){ let t: int = i8; }", ";"),
        ("fn main(){ print(?int[bad]); }", "bad"),
        ("fn main(){ print(?); }", ")"),
        ("fn main(){ print(2?T.x); }", "."),
        ("fn main(){ print(?T[1][0]); }", "["),
        ("fn main(){ let t: int = 1; if (t & 1) {} }", "&"),
        ("fn main(){ for (x in int[bad]) {} }", "bad"),
        ("fn helper() {", ""),
        ("fn main(x:int){ if(true) {", ""),
        ("fn main() -> int { let a: string[pattern:/x/] = ; }", ";"),
        ("fn main(x:int){} fn main( {", "{"),
        ("fn main(){return;} type Broken is int[bad];", "bad"),
    ] {
        reject(src, "SyntaxError", bad)
    }
}

#[test]
fn validate_disabled_syntax_and_contextual_policies() {
    for (src, bad) in [
        ("type T is int {};", "}"),
        ("type T is int => respawn();", ")"),
        ("type T is int { overflow => ; };", ";"),
        ("type T is int { lower => wrap; };", "lower"),
        ("type T is int where { true; };", ";"),
        ("type T is int @foo;", "foo"),
        ("type T is int @writes(bad);", "bad"),
        ("type T is int @expires(12 h);", "h"),
        ("family A is B;", ";"),
        ("fn main(){let a:int=odds{true;};}", ";"),
        ("fn main(){let a:int=typeof(;}", ";"),
    ] {
        reject_at(src, "SyntaxError", bad, src.find(bad).unwrap())
    }
    reject(
        "fn main(){if(false){let x:int=odds{true};}}",
        "WrongType",
        "x",
    );
}

#[test]
fn well_formed_features_still_stop_before_lowering() {
    for src in ["type T is int[1..3] {overflow=>random;};"] {
        assert_eq!(
            check(src.as_bytes()).unwrap_err().code,
            "UnsupportedCore",
            "{src}"
        )
    }
    assert!(check(b"type T is int[1];fn main(){print(?T,2?int[1..3]);}").is_ok());
    assert!(check(b"type T is int[1..3] => random;fn main(){}").is_ok());
    assert!(check(b"type T is int=>respawn(1);fn main(){print(T(2));}").is_ok());
    assert_eq!(
        check(b"type T is int where value>0{underflow=>1;overflow=>wrap;};fn main(){}")
            .unwrap_err()
            .code,
        "InvalidPolicy"
    );
    assert!(check(b"fn main(){let p:struct{left:int;right:int;}={left:1,right:2};}").is_ok());
    assert!(check(b"fn helper(x:int)->int{return x;}fn main(){}").is_ok());
    for src in ["type T is int @expires(10s) @writes(2);"] {
        assert_eq!(
            check(src.as_bytes()).unwrap_err().code,
            "UnsupportedExtension",
            "{src}"
        )
    }
    assert_eq!(
        check(b"family Living is A | B | C;").unwrap_err().code,
        "UnknownType"
    );
    assert_eq!(
        check(b"fn main(){print(typeof(a));}").unwrap_err().code,
        "UnknownName"
    );
    assert!(check(b"fn main(){print(odds{let x:int=?int[1..3];x==1});}").is_ok());
}

#[test]
fn nested_syntax_failures_are_not_masked_by_outer_constructs() {
    for outer in [
        "fn main(){print(EXPR);}",
        "fn main(x:int){if(EXPR) {}}",
        "fn helper(){for(x in int[0..1]) { return EXPR; }}",
        "type T is int where { EXPR };",
        "type T is int { underflow => EXPR; };",
        "family A is B | C where (EXPR);",
    ] {
        for inner in [
            "[1, BAD]",
            "{a:1,b:BAD}",
            "i8(BAD)",
            "typeof(BAD)",
            "odds{let x: int=BAD; true}",
            "(?T)[BAD]",
            "true && (BAD)",
        ] {
            let src = outer.replace("EXPR", inner).replace("BAD", "1 & 2");
            reject(&src, "SyntaxError", "&");
        }
    }
}

#[test]
fn type_and_expression_syntax_have_distinct_boundaries() {
    reject(
        "type T is int[1];fn main(){print((?T)[0]);}",
        "InvalidOperation",
        "[",
    );
    check(b"fn main(){let x:array<array<int>>=[[1]];}").unwrap();
    check(b"type P is string[chars:char['A'..'Z'], pattern:/^[A-Z]+$/];fn main(){}").unwrap();
    for src in [
        "type T is int {underflow => respawn(-1);overflow => wrap;};fn main(){}",
        "type T is int {underflow => (respawn(x));};fn main(){}",
    ] {
        assert_eq!(
            check(src.as_bytes()).unwrap_err().code,
            "InvalidPolicy",
            "{src}"
        );
    }
    assert_eq!(
        check(b"type T is int {overflow => evolve(x)+1;};")
            .unwrap_err()
            .code,
        "InvalidEntry"
    );
    for (src, token) in [
        ("type T is int @expires(10/*gap*/min);", "min"),
        ("fn main(){print(2 /*gap*/ ?T);}", "?"),
        ("fn main(){print(?int[0..3].x);}", "."),
    ] {
        reject(src, "SyntaxError", token);
    }
    assert_eq!(
        check(b"type T is int[0..1]{overflow=>respawn(x);};fn main(){}")
            .unwrap_err()
            .code,
        "InvalidPolicy"
    );
}

#[test]
fn block_nesting_and_long_else_if_chains() {
    let deep = format!("fn main(){{{}{} }}", "if(true){".repeat(90), "}".repeat(90));
    assert_eq!(check(deep.as_bytes()).unwrap_err().code, "ResourceLimit");
    let chain = format!(
        "fn main(){{if(true){{}}{}}}",
        "else if(false){}".repeat(1024)
    );
    check(chain.as_bytes())
        .unwrap()
        .verify_source(&chain)
        .unwrap();
}
