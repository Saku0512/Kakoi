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
