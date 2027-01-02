use kakoi_core::{check_all, validate_declarations};

#[test]
fn visibility_words_are_contextual_in_single_file_mode() {
    let source = b"pub type Count is int; pub fn keep(value: Count) -> Count { return value; } fn main() { let pub: int = 1; print(pub); }";
    assert!(check_all(source).is_ok());
    assert!(
        validate_declarations(b"pub type Pair is struct { pub left: int; right: int; };").is_ok()
    );
}
