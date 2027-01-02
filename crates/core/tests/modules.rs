use kakoi_core::{check_all, validate_declarations};

#[test]
fn visibility_words_are_contextual_in_single_file_mode() {
    let source = b"pub type Count is int; pub fn keep(value: Count) -> Count { return value; } fn main() { let pub: int = 1; print(pub); }";
    assert!(check_all(source).is_ok());
    assert!(
        validate_declarations(b"pub type Pair is struct { pub left: int; right: int; };").is_ok()
    );
}

#[test]
fn test_functions_are_checked_but_excluded_from_production_execution() {
    let source = br#"
fn add(left: int, right: int) -> int { return left + right; }
test fn addition_works() {
    assert(add(2, 2) == 4);
    assert_eq(add(2, 3), 5, "addition must be exact");
    print("test output");
}
fn main() { print("main output"); }
"#;
    let program = check_all(source).unwrap();
    let mut output = Vec::new();
    program.interpret(&mut output).unwrap();
    assert_eq!(output, b"main output\n");
}

#[test]
fn test_only_actions_and_test_functions_cannot_be_called_from_production_code() {
    for source in [
        b"fn main() { assert(true); }".as_slice(),
        b"test fn helper() {} fn main() { helper(); }".as_slice(),
    ] {
        let errors = check_all(source).unwrap_err();
        assert_eq!(errors[0].code, "InvalidOperation", "{errors:?}");
    }
}

#[test]
fn test_signatures_assertion_arity_and_types_are_checked() {
    for source in [
        b"test fn wrong(value: int) {}".as_slice(),
        b"test fn wrong() -> int { return 1; }".as_slice(),
        b"test fn main() {}".as_slice(),
        b"test fn wrong() { assert(1); }".as_slice(),
        b"test fn wrong() { assert_eq(1, true); }".as_slice(),
        b"test fn wrong() { assert_eq(1, 1, 2); }".as_slice(),
    ] {
        assert!(validate_declarations(source).is_err(), "{source:?}");
    }
}
