use kakoi_core::{Span, check, scan};
use std::io::{self, Write};

fn reject(src: &str, code: &str, token: &str) {
    let start = src.rfind(token).unwrap();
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
        let src = format!("/*海*/ type T=string[/*note*/pattern : {literal}];fn main(){{}}");
        let tokens = scan(src.as_bytes()).unwrap();
        assert_eq!(tokens.iter().map(|t| t.raw).collect::<String>(), src);
        assert!(
            tokens
                .iter()
                .any(|t| t.raw == literal && &src[t.span.0..t.span.1] == literal)
        );
        reject(&src, "UnsupportedCore", "pattern");
    }
    reject(
        r#"type T=string[len: 2, pattern: /a\/b/];fn main(){}"#,
        "UnsupportedCore",
        "pattern",
    );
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
        r"/a**/",
        r"/[a/",
        r"/\u{D800}/",
    ] {
        let src = format!("type T=string[pattern: {literal}\r\n]; fn main(){{}}");
        reject(&src, "InvalidToken", literal);
    }
    reject("type T=string[pattern: /あ\\", "InvalidToken", "/あ\\");
    reject("type T=string[pattern: /a\\\nb/];", "InvalidToken", "/a\\");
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
    reject(
        "fn main(){print({a:1,pattern: /* note */ 2});}",
        "UnsupportedCore",
        "{",
    );
}

#[test]
fn syntax_depends_on_position() {
    for (src, bad) in [
        ("fn main(){ let x: int[bad] = 1; }", "bad"),
        ("fn main(){let x:int[len: nope]=1;}", "nope"),
        ("type X = string[len:1, unknown:2]; fn main(){}", "unknown"),
        ("type X = int & ; fn main(){}", ";"),
        ("fn main(){let x = 1 & 2;}", "&"),
        ("fn main(){let x = 1 | 2;}", "|"),
        (r"fn main(){let x = 1 \ 2;}", r"\"),
        ("fn main(){let if = 1;}", "if"),
        ("fn main(){let x=1 if(true){}}", "if"),
        ("fn main(){let x=1 && ;}", ";"),
        ("fn main(){let x = 1 @ 2;}", "@"),
        ("fn main(){let x = true && false & true;}", "&"),
        ("fn main(){let x = 1.0 & 2;}", "&"),
        ("fn main(){let x = 1.;}", ";"),
        ("fn main(){let x = X::bogus;}", "bogus"),
        ("type T=string[len:1/2];fn main(){}", "]"),
        ("type T=int[..];fn main(){}", "]"),
        ("type T=string[pattern: 42];fn main(){}", "42"),
    ] {
        reject(src, "SyntaxError", bad)
    }
    for (src, at) in [
        ("type T=int[1..5] & int[3..7];fn main(){}", "&"),
        ("type T=int[1] | int[2];fn main(){}", "|"),
        (r"type T=int[1..2] \ int[1];fn main(){}", r"\"),
        ("fn main(){let x=true && false;}", "&&"),
        ("fn main(){let x=2 in T;}", "in"),
        ("type C=char['a'..];fn main(){}", "char"),
        ("type T=string[lex:\"abc\"..];fn main(){}", "lex"),
        ("fn main(){let a:array<int>= [1];}", "array"),
    ] {
        reject(src, "UnsupportedCore", at)
    }
}

#[test]
fn main_signature_syntax_before_entry_rules() {
    for (src, token) in [
        ("fn main( { }", "{"),
        ("fn main(x:int) {", ""),
        ("fn main() -> int {let x=;}", ";"),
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
    let src = format!(
        "type T={}string{};fn main(){{}}",
        "string[chars:".repeat(100),
        "]".repeat(100)
    );
    assert_eq!(check(src.as_bytes()).unwrap_err().code, "ResourceLimit");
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
    reject(
        "fn helper(a:int) -> bool {return true;}",
        "UnsupportedCore",
        "helper",
    );
}
