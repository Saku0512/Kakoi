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
                    "let a:{ty}={lo};let b:{ty}={ty}({hi});print(a,b,b+1,{ty}::size);"
                )),
                format!("{lo} {hi} {} {}\n", hi + 1, hi - lo + 1)
            );
            for outside in [lo - 1, hi + 1] {
                rejects(
                    &format!("let x:{ty}={ty}({outside});"),
                    "ConstraintViolation",
                );
                rejects(
                    &format!("let mut x:{ty}={ty}(0);x={outside};"),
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
    rejects("let x:i8=i8(1)/u32(0);", "ZeroDivisor");
}

#[test]
fn widths_survive_base_and_refinements_but_unnamed_arithmetic_widens() {
    let source =
        b"type Byte is u8[0..7];fn main(){let mut x:u8=base(Byte(3));x=255;print(x);x=256;}";
    assert_eq!(check(source).unwrap_err().code, "ConstraintViolation");
    assert_eq!(
        output("let mut x:int=u8(255)+u8(1);x+=1;print(x,256 in u8,-128 in i8);"),
        "257 false true\n"
    );
    rejects("let x:u8[0..300]=256;", "ConstraintViolation");
}

#[test]
fn closed_predicates_check_fixed_width_conversions_metadata_and_membership() {
    let source = b"type T is u16 where value in u8[2..6] && u8(value) <= u8::max && i8::min < 0 && u8::size == 256; fn main(){print(T(4));}";
    let mut output = vec![];
    check(source).unwrap().interpret(&mut output).unwrap();
    assert_eq!(output, b"4\n");
    for (predicate, code) in [
        ("value in u8", "ConstraintViolation"),
        ("u8(value) <= u8::max", "PredicateError"),
    ] {
        let source = format!("type T is u16 where {predicate};fn main(){{print(T(256));}}");
        assert_eq!(check(source.as_bytes()).unwrap_err().code, code);
    }
}

#[test]
fn predicate_effects_use_the_nearest_binding_and_reachable_width_ranks() {
    for (body, expected) in [
        (
            "if(true){let x:int=0-1;if(x<0){print(x);}}return true;",
            Some("InvalidEffect"),
        ),
        ("for(i in u8[256..300]){print(1);}return true;", None),
        (
            "for(i in u8[0..0]){return true;}print(1);return true;",
            None,
        ),
        (
            "for(i in i8[-130..-128]){print(1);}return true;",
            Some("InvalidEffect"),
        ),
    ] {
        let source = format!(
            "type T is u8 where ok(value);fn ok(x:u8)->bool{{{body}}}fn main(){{print(1 in T);}}"
        );
        match expected {
            Some(code) => assert_eq!(check(source.as_bytes()).unwrap_err().code, code),
            None => {
                let mut output = vec![];
                check(source.as_bytes())
                    .unwrap()
                    .interpret(&mut output)
                    .unwrap();
                assert_eq!(output, b"true\n");
            }
        }
    }
}
