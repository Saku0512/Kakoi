From Coq Require Import List Bool String Arith ZArith Lia.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings ModuleCheck SourceTypes Expressions Modules Attack SpecProgram.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.

Definition trace s := runSource s (fun _ => 0) 500.
Definition rejects s := match recognizeFile (inputBudget s) s with
 | Some _ => negb (Modules.checkFile s) | None => false end.

Example both_frontends : Modules.typeCheck 120 firstProgram = true /\
  Modules.typeCheck 120 attackSource = true.
Proof. vm_compute. auto. Qed.
Example precedence :
  trace "fn main(){print(10-3-2, 2+3*4, (2+3)*4, -7/3, -7%3,
          !false || false && false, 3<4 && 5!=4);}" =
  Some (Some Unit,[[Int 5;Int 14;Int 20;Int (-2);Int (-1);Truth true;Truth true]]).
Proof. vm_compute. reflexivity. Qed.
Example nested_calls :
  trace "fn main() {print(sub(sub(11,4),2));}
         fn sub(a:int,b:int)->int{return a-b;}" = Some (Some Unit,[[Int 5]]).
Proof. vm_compute. reflexivity. Qed.
Example mutual_recursion :
  trace "fn even(x:int)->bool { if(x==0){return true;} return odd(x-1); }
         fn main(){print(even(6),even(5));}
         fn odd(x:int)->bool {if(x==0){return false;} return even(x-1);}" =
  Some (Some Unit,[[Truth true;Truth false]]).
Proof. vm_compute. reflexivity. Qed.
Example shadows :
  trace "fn main(){let mut a:int=5; if(true){let a:int=a+2; if(a>6){let a:int=a*3;print(a);}
         print(a);} print(a); if(true){a+=4;} print(a);}" =
  Some (Some Unit,[[Int 21];[Int 7];[Int 5];[Int 9]]).
Proof. vm_compute. reflexivity. Qed.
Example loop_return :
  trace "fn first(n:int)->int{for(i in int[1..5]){if(i>=n){return i;}}return 0;}
         fn main(){print(first(3),first(6));}" =
  Some (Some Unit,[[Int 3;Int 0]]).
Proof. vm_compute. reflexivity. Qed.
Example skip_effects :
  trace "fn side()->bool{print(99);return true;}
         fn main(){print(false && side(),true || side());}" =
  Some (Some Unit,[[Truth false;Truth true]]).
Proof. vm_compute. reflexivity. Qed.
Example argument_order :
  trace "fn log(n:int)->int{print(n);return n;}
         fn show(a:int,b:int){print(a,b);}
         fn main(){show(log(2),log(3));}" =
  Some (Some Unit,[[Int 2];[Int 3];[Int 2;Int 3]]).
Proof. vm_compute. reflexivity. Qed.
Example pending_result :
  trace "type H is int[0..23]=>wrap;fn next(x:H)->H{return x+1;}
         fn main(){let mut h:H=23; print(base(h+1), next(h), h+1 in H, h+1==24);}" =
  Some (Some Unit,[[Int 24;Int 0;Truth false;Truth true]]).
Proof. vm_compute. reflexivity. Qed.
Example literal_text :
  trace "fn id(x:string)->string{return x;} fn main(){print(id(""A"")==""A"");}" =
  Some (Some Unit,[[Truth true]]).
Proof. vm_compute. reflexivity. Qed.

Example missing_result : rejects
  "fn bad(x:int)->int{if(x>0){return x;}}fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example mismatched_return : rejects
  "fn bad()->int{return false;}fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example shadowed_call : rejects
  "fn f()->int{return 1;}fn main(){let f:int=3;print(f());}" = true.
Proof. vm_compute. reflexivity. Qed.
Example param_redeclared : rejects
  "fn f(x:int){let mut x:int=4;}fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example outer_assignment : rejects
  "fn main(){let a:int=3;if(true){a=1;}}" = true.
Proof. vm_compute. reflexivity. Qed.
Example out_of_scope : rejects
  "fn main(){if(true){let a:int=1;}print(a);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example loop_leak : rejects
  "fn main(){for(i in int[1..2]){print(i);}print(i);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example write_parameter : rejects
  "fn f(x:int){x=3;}fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example wrong_arity : rejects
  "fn f(x:int){print(x);}fn main(){f(1,2);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example wrong_args : rejects
  "fn f(x:int){print(x);}fn main(){f(true);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example nominal_mismatch : rejects
  "type A is int[0..9];type B is int[0..9];fn f(x:A){}fn main(){let x:B=4;f(x);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example skipped_bad_expr : rejects
  "fn main(){print(false && (1/(2-2)==1));}" = true.
Proof. vm_compute. reflexivity. Qed.
Example skipped_wrong_type : rejects
  "fn main(){if(false){print(4+true);}}" = true.
Proof. vm_compute. reflexivity. Qed.
Example wrong_guard : rejects
  "fn main(){if(1){print(2);}}" = true.
Proof. vm_compute. reflexivity. Qed.
Example bad_main : rejects "fn main(x:int){print(x);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example duplicate_function : rejects "fn f(){}fn f(){}fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
