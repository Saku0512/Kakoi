use kakoi_core::check_all;

#[test]
fn llvm_declares_forward_and_mutual_calls_with_restored_frames() {
    let src = "fn main(){print(even(4));}fn even(n:int)->bool{if(n==0){return true;}return odd(n-1);}fn odd(n:int)->bool{if(n==0){return false;}return even(n-1);}";
    let program = check_all(src.as_bytes()).unwrap();
    let llvm = kakoi_llvm::lower(&program).unwrap();
    assert!(llvm.contains("define internal i64 @kakoi_fn0()"));
    assert!(llvm.contains("define internal i64 @kakoi_fn1()"));
    assert!(llvm.contains("define internal i64 @kakoi_fn2()"));
    assert!(llvm.contains("call void @koi_v1_stage(i64"));
    assert!(llvm.contains("call void @koi_v1_call_enter()"));
    assert!(llvm.contains("call i64 @koi_v1_call_leave(i64"));
    assert!(llvm.contains("call i64 @kakoi_fn2()"));
    assert!(llvm.contains("call i64 @kakoi_fn1()"));
    assert!(llvm.contains("define i32 @main()"));
}

#[test]
fn llvm_owns_nested_record_fields_across_calls_and_returns() {
    let src = "type Inner is struct {text:string;};type Outer is struct {inner:Inner;};
        fn copy(p:Outer)->Outer{return {inner:{text:p.inner.text}};}
        fn main(){let r:Outer={inner:{text:\"海\"}};print(copy(r).inner.text);}";
    let program = check_all(src.as_bytes()).unwrap();
    program.verify_source(src).unwrap();
    let llvm = kakoi_llvm::lower(&program).unwrap();
    assert!(llvm.contains("declare i64 @koi_v1_record(i64, i64)"));
    assert!(llvm.contains("declare i64 @koi_v1_field(i64, i64)"));
    assert!(llvm.contains("call void @koi_v1_stage(i64"));
    assert!(llvm.contains("call i64 @koi_v1_call_leave(i64"));
}

#[test]
fn llvm_lowers_atomic_nested_updates() {
    let src = "type Cell is struct{value:int;};
        fn update(cells:array<Cell>,i:int[0..1])->array<Cell>{
            let mut result:array<Cell>=cells;result[i].value+=5;return result;
        }
        fn main(){let cells:array<Cell>=update([{value:1},{value:2}],1);print(cells[0].value,cells[1].value);}";
    let program = check_all(src.as_bytes()).unwrap();
    program.verify_source(src).unwrap();
    let llvm = kakoi_llvm::lower(&program).unwrap();
    assert!(llvm.contains("declare i64 @koi_v1_array_set(i64, i64, i64)"));
    assert!(llvm.contains("call i64 @koi_v1_array_set(i64"));
}

#[test]
fn llvm_lowers_enum_variants_through_calls_and_records() {
    let src = "type Coin is enum {Heads,Tails};type Box is struct {coin:Coin;};
        fn identity(value:Coin)->Coin{return value;}
        fn main(){let value:Coin=identity(Coin.Heads);let box:Box={coin:value};print(box.coin);}";
    let program = check_all(src.as_bytes()).unwrap();
    program.verify_source(src).unwrap();
    let llvm = kakoi_llvm::lower(&program).unwrap();
    assert!(llvm.contains("declare i64 @koi_v1_enum(i64, ptr, i64)"));
    assert!(llvm.contains("call i64 @koi_v1_enum(i64"));
    assert!(llvm.contains("call i64 @koi_v1_record(i64"));
    assert!(llvm.contains("call i64 @kakoi_fn1()"));
}

#[test]
fn llvm_lowers_dynamic_string_character_membership() {
    let src = "type S is string[chars:char['猫'|'🌙']];fn accepts(s:string)->bool{return s in S;}fn main(){print(accepts(\"猫🌙\"));}";
    let program = check_all(src.as_bytes()).unwrap();
    program.verify_source(src).unwrap();
    let llvm = kakoi_llvm::lower(&program).unwrap();
    assert!(llvm.contains("declare i64 @koi_v1_chars_in(i64, i64)"));
    assert!(llvm.contains("call i64 @koi_v1_chars_in(i64"));
}

#[test]
fn llvm_lowers_pattern_membership_with_ordered_checks() {
    let src = "type S is string[bytes:1,pattern:/a+/];fn accepts(s:string)->bool{return s in S;}fn main(){print(accepts(\"a\"));}";
    let program = check_all(src.as_bytes()).unwrap();
    program.verify_source(src).unwrap();
    let llvm = kakoi_llvm::lower(&program).unwrap();
    assert!(llvm.contains("declare i64 @koi_v1_pattern_matches(i64, i64)"));
    assert!(llvm.contains("call i64 @koi_v1_pattern_matches(i64"));
    assert!(llvm.contains("br i1"));
}

#[test]
fn llvm_lowers_dynamic_scalar_and_record_predicates() {
    let src = "type Period is struct{start:int;end:int;} where ordered(value.start,value.end);
        type Positive is int where value>0;
        fn ordered(start:int,end:int)->bool{return start<end;}
        fn valid(raw:struct{start:int;end:int;})->bool{return raw in Period;}
        fn main(){let raw:struct{start:int;end:int;}={start:1,end:4};if(raw in Period){let period:Period=raw;
            print(valid(raw),period.start,2 in Positive);}}";
    let program = check_all(src.as_bytes()).unwrap();
    program.verify_source(src).unwrap();
    let llvm = kakoi_llvm::lower(&program).unwrap();
    assert!(llvm.contains("call i64 @kakoi_fn1()"));
    assert!(llvm.contains("call i64 @koi_v1_field(i64"));
    assert!(llvm.matches("br i1").count() >= 3);
}
