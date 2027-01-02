use kakoi_core::check_all;

#[test]
fn llvm_declares_forward_and_mutual_calls_with_restored_frames() {
    let src = "fn main(){print(even(4));}fn even(n:int)->bool{if(n==0){return true;}return odd(n-1);}fn odd(n:int)->bool{if(n==0){return false;}return even(n-1);}";
    let program = check_all(src.as_bytes()).unwrap();
    let llvm = kakoi_llvm::lower(&program).unwrap();
    assert!(llvm.contains("define internal void @kakoi_fn0()"));
    assert!(llvm.contains("define internal i1 @kakoi_fn1()"));
    assert!(llvm.contains("define internal i1 @kakoi_fn2()"));
    assert!(llvm.contains("call void @koi_v1_stage(i64"));
    assert!(llvm.contains("call void @koi_v1_call_enter()"));
    assert!(llvm.contains("call i64 @koi_v1_call_leave(i64"));
    assert!(llvm.contains("call i1 @kakoi_fn2()"));
    assert!(llvm.contains("call i1 @kakoi_fn1()"));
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
    assert!(llvm.contains("declare i64 @koi_v1_array_set_take(i64, i64, i64)"));
    assert!(llvm.contains("call i64 @koi_v1_array_set_take(i64"));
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
    assert!(llvm.contains("call i64 @kakoi_fn0()"));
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
    assert!(llvm.contains("call i1 @kakoi_fn"));
    assert!(llvm.contains("call i64 @koi_v1_field(i64"));
    assert!(llvm.matches("br i1").count() >= 3);
}

#[test]
fn native_scalar_function_uses_typed_abi_and_ssa_without_arena_transfers() {
    let src = "fn choose(a:float,b:float,c:bool)->float {
        let mut x:float=a;if(c){x=b;}return x;
    }fn main(){print(choose(1.0,2.0,?bool));}";
    let program = check_all(src.as_bytes()).unwrap();
    let llvm = kakoi_llvm::lower(&program).unwrap();
    let function = llvm
        .split("define internal double @kakoi_fn0(double %n")
        .nth(1)
        .unwrap()
        .split("define internal void @kakoi_fn1")
        .next()
        .unwrap();
    assert!(function.contains("phi double"));
    assert!(function.contains("call void @koi_v1_depth_leave()"));
    assert!(!function.contains("call void @koi_v1_stage("));
    assert!(!function.contains("call void @koi_v1_enter()"));
    assert!(!function.contains("call i64 @koi_v1_call_leave("));
    assert!(llvm.contains("call double @kakoi_fn0(double"));
}

#[test]
fn proven_integer_call_sites_select_native_integer_abi() {
    let src = "fn id(a:int)->int{return a;}fn main(){print(id(1),id(1000),id(-1000));}";
    let ir = check_all(src.as_bytes()).unwrap();
    let plan = kakoi_llvm::lowered_ir(&ir).unwrap();
    let llvm = kakoi_llvm::lower(&ir).unwrap();
    assert!(plan.contains("NativeParam Some(NativeInt"));
    assert!(plan.contains("NativeCall Some(NativeInt"));
    assert!(llvm.contains("define internal i16 @kakoi_fn0(i16 %n"));
    assert!(llvm.contains("call i16 @kakoi_fn0(i16"));
    assert!(llvm.contains("sext i8"));
    let function = llvm
        .split("define internal i16 @kakoi_fn0")
        .nth(1)
        .unwrap()
        .split("define internal void @kakoi_fn1")
        .next()
        .unwrap();
    assert!(!function.contains("call void @koi_v1_call_enter()"));
    assert!(!function.contains("call i64 @koi_v1_call_leave("));
}

#[test]
fn recursive_integer_calls_keep_exact_handle_abi() {
    let src =
        "fn count(n:int)->int{if(n==0){return 0;}return count(n-1);}fn main(){print(count(3));}";
    let ir = check_all(src.as_bytes()).unwrap();
    let llvm = kakoi_llvm::lower(&ir).unwrap();
    assert!(llvm.contains("define internal i64 @kakoi_fn0()"));
    assert!(llvm.contains("call i64 @kakoi_fn0()"));
    assert!(llvm.contains("call void @koi_v1_call_enter()"));
}

#[test]
fn an_unreachable_call_does_not_create_conflicting_integer_signatures() {
    let src = "fn id(n:int)->int{return n;}fn main(){if(false){print(id(1));}print(id(1000));}";
    let ir = check_all(src.as_bytes()).unwrap();
    let llvm = kakoi_llvm::lower(&ir).unwrap();
    assert!(llvm.contains("define internal i64 @kakoi_fn0(i16"));
    assert_eq!(llvm.matches("call i64 @kakoi_fn0(i16").count(), 2);
}
