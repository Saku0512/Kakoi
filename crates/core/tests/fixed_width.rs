use kakoi_core::check;

fn output(body: &str) -> String {
    let source = format!("fn main(){{{body}}}");
    let program = check(source.as_bytes()).unwrap_or_else(|e| panic!("{source}: {e:?}"));
    program.verify_source(&source).unwrap();
    let mut bytes = vec![];
    program.interpret(&mut bytes).unwrap();
    String::from_utf8(bytes).unwrap()
}

fn rejects(body: &str, code: &str) {
    let source = format!("fn main(){{{body}}}");
    assert_eq!(check(source.as_bytes()).unwrap_err().code, code, "{source}");
}

#[test]
fn fixed_width_domains_check_mathematical_values_before_storing() {
    for bits in [8, 16, 32, 64] {
        let half = 1i128 << (bits - 1);
        for (prefix, lo, hi) in [("i", -half, half - 1), ("u", 0, 2 * half - 1)] {
            let ty = format!("{prefix}{bits}");
            assert_eq!(
                output(&format!(
                    "let a:{ty}={lo};let b={ty}({hi});print(a,b,b+1,{ty}::size);"
                )),
                format!("{lo} {hi} {} {}\n", hi + 1, hi - lo + 1)
            );
            for outside in [lo - 1, hi + 1] {
                rejects(&format!("let x={ty}({outside});"), "ConstraintViolation");
                rejects(
                    &format!("var x={ty}(0);x={outside};"),
                    "ConstraintViolation",
                );
            }
        }
    }
    assert_eq!(
        output("print(i64(-9223372036854775808)/-1);"),
        "9223372036854775808\n"
    );
    rejects("let x:i8=i8(-128)/-1;", "ConstraintViolation");
    rejects("let x=i8(1)/u32(0);", "ZeroDivisor");
}

#[test]
fn widths_survive_base_and_refinements_but_unnamed_arithmetic_widens() {
    let source = b"type Byte is u8[0..7];fn main(){var x=base(Byte(3));x=255;print(x);x=256;}";
    assert_eq!(check(source).unwrap_err().code, "ConstraintViolation");
    assert_eq!(
        output("var x=u8(255)+u8(1);x+=1;print(x,256 in u8,-128 in i8);"),
        "257 false true\n"
    );
    rejects("let x:u8[0..300]=256;", "ConstraintViolation");
}
