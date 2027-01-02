From Coq Require Import List Bool String Ascii Arith ZArith Lia QArith.QArith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings Spans FamilyCheck ModuleCheck Rules.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.
Require Import Schema SourceTypes Values Aggregates Models Expressions Declarations Modules Attack ModuleTests.
Example test_anon_arith : Modules.typeCheck 120
  "fn main(){let mut x:int=2+3;x=8;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_array_mix : rejects
  "fn main(){let low:u8[0..3]=1;let high:u8[4..7]=5;let mut bytes:array<u8>=[low, high];bytes=[256];}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_empty_nested : Modules.typeCheck 120
  "fn main(){let grid:array<array<int>>=[[],[1]];}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_negative_index : rejects
  "fn main(){let a:array<int>=[1,2];print(a[-1]);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_open : Modules.typeCheck 120
  "type Pos is int[1..];fn main(){let a:Pos=2;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_one_sided : Modules.typeCheck 120
  "type P is int[1..];fn main(){print(1 in P);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_float_clamp : Modules.typeCheck 120
  "type Unit is float[0.0..1.0]=>clamp;fn main(){print(Unit(1.0/0.0));}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_rational_reset : Modules.typeCheck 120
  "type Offset is rational[-1..1]{underflow=>respawn(-1/3);overflow=>respawn(0);};fn main(){print(Offset(rational(-2)));}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_gap_policy : rejects
  "type OddScore is int[1..100 step 2]{overflow=>respawn(1);};fn main(){print(OddScore(98));}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_bool_policy : rejects
  "type B is bool[true]=>respawn(true);fn main(){let x:B=false;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_invalid_die : rejects
  "type Bad is string{underflow=>die;};fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_empty_set : Modules.typeCheck 120
  "type Empty is int[2..1];fn main(){print(Empty::size);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_inline_vector : Modules.typeCheck 120
  "fn main(){let a:array<int[1..3]>=[1];print(a[0]);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_raw_pred : Modules.typeCheck 120
  "fn positive(x:int)->bool{return x>0;}type T is int where positive(value);fn main(){let p:T=5;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_readonly_odds : rejects
  "fn main(){let mut t:int=1;let p:rational=odds{?int[1..6]==t};}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_readonly_odds_control : Modules.typeCheck 120
  "fn main(){let t:int=1;let p:rational=odds{?int[1..6]==t};}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_untyped_let : rejects
  "fn v(){}fn main(){let p:int=v();}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_bad_enum : rejects
  "type A is enum{a,b};fn main(){print(A.a<A.b);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_active_tag : Modules.typeCheck 120
  "type E is int[0..1]{overflow=>evolve(H);};type H is int[2..10];family F is E|H;fn main(){let x:F=E(1)+1;print(typeof(x));}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_int_gap : rejects
  "type T is int[1..10] where value%2==0;fn f(x:int[1..10])->T{return x;}fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_nominal_return : rejects
  "type T is int;fn bad(x:T)->int{return x;}fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_bound_int : Modules.typeCheck 120
  "type T is u8[250..300];fn main(){print(T::size);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_flow_index : rejects
  "fn main(){let a:array<int>=[1,2];let v:int=a[2];}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_empty_draw : rejects
  "type X is int[2..1];fn main(){let a:int=0?X;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_skip_move : Modules.typeCheck 120
  "type Ticket is bool @uses(1);fn main(){let t:Ticket=true;print(false&&t);print(t);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_family_typed : rejects
  "type T is int @uses(1);fn main(){let x:T=1;let y:int=base(x);print(x);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_no_recursive_check : rejects
  "fn loop(x:int)->bool{return loop(x);}type T is int where loop(value);fn main(){let x:T=1;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_odds_helper : Modules.typeCheck 120
  "fn good(x:int)->bool{return x>1;} fn main(){print(odds{let x:int=?int[1..2];good(x)});}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_requires_remaining : rejects
  "type T is int[0..1] @uses(1);fn main(){let a:T=1;print(a,a);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_dup_attr : rejects
  "type T is int @uses(1) @uses(2);fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_dup_conditions : rejects
  "type T is string[len:1,len:2];fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_open_upper : Modules.typeCheck 120
  "type Positive is int[1..];fn main(){let a:Positive=2;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_negative_count : rejects
  "type T is string[len:-1..2];fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_half_open_width : rejects
  "type T is int[0..8);fn main(){let v:T=8;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_gap_repair : Modules.typeCheck 120
  "type T is int[1..100 step 2]{overflow=>respawn(1);};fn main(){let v:T=100;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_under_reset : Modules.typeCheck 120
  "type T is rational[-1..1]{underflow=>respawn(-1/3);overflow=>respawn(0);};fn main(){print(T(rational(-2)));}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_strict_name : rejects
  "type A is int[0..2];type B is int[0..2];fn main(){let a:A=1;let b:B=a;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_immortal : Modules.typeCheck 120
  "type E is string @immortal; fn main(){let a:E=""A"";print(a);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_optional_braces : Modules.typeCheck 120
  "type T is int[1..4] where value>2;fn main(){print(T::size);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_array_membership : Modules.typeCheck 120
  "type T is array<int>[len:2];fn main(){let x:array<int>=[1,2];print(x in T);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_sorted_desc : rejects
  "type T is array<int>[sorted:desc];fn main(){let x:T=[3,1,2];}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_bool_reset_explicit : Modules.typeCheck 120
  "type T is bool[true]=>respawn(true);fn main(){let x:T=T(false);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_bool_reset_implicit : rejects
  "type T is bool[true]=>respawn(true);fn main(){let x:T=false;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example test_blank_program : rejects
  "type Width is u16;" = true.
Proof. vm_compute. reflexivity. Qed.
Example nested_predicate : trace
  "fn found(x:int)->bool{
     let target:int=x+1;
     for(i in int[1..6]){if(i==target){return true;}}
     return false;
   }
   type T is int[0..8] where found(value);
   fn main(){print(T::size);}" = Some (Some Unit,[[Int 6]]).
Proof. vm_compute. reflexivity. Qed.
Example shared_draw_argument : trace
  "fn same(x:int)->bool{let y:int=x;return x==y;}
   fn main(){print(odds{same(?int[1..3])});}" =
  Some (Some Unit,[[Ratio 1%Qc]]).
Proof. vm_compute. do 5 f_equal. apply Qc_is_canon. reflexivity. Qed.
Example independent_arguments : trace
  "fn eq(x:int,y:int)->bool{if(x<y){return false;}else if(x>y){return false;}else{return true;}}
   fn main(){print(odds{eq(?int[1..3],?int[1..3])});}" =
  Some (Some Unit,[[Ratio (Q2Qc (1#3))]]).
Proof. vm_compute. do 5 f_equal. apply Qc_is_canon. reflexivity. Qed.
Example helper_early_exit : trace
  "fn ok(x:int)->bool{for(i in int[1..99999999999999999999]){return i==x;}return false;}
   fn main(){print(odds{ok(?int[1..2])});}" = Some (Some Unit,[[Ratio (Q2Qc (1#2))]]).
Proof. vm_compute. reflexivity. Qed.
Example helper_transitive : trace
  "fn incr(x:int)->int{return x+1;}
   fn high(x:int)->bool{let x2:int=incr(x);return x2>1;}
   fn main(){print(odds{high(?int[0..2])});}" =
  Some (Some Unit,[[Ratio (Q2Qc (2#3))]]).
Proof. vm_compute. reflexivity. Qed.
Example hidden_draw : rejects
  "fn random(x:int)->bool{let y:int=?int[1..2];return y==x;}fn main(){print(odds{random(1)});}" = true.
Proof. vm_compute. reflexivity. Qed.
Example hidden_unused_failure : rejects
  "fn yes(x:int)->bool{return true;}fn main(){print(odds{yes(1/?int[0..1])});}" = true.
Proof. vm_compute. reflexivity. Qed.
Example hidden_effect : rejects
  "fn probe(x:int)->bool{if(x>0){print(x);}return true;}type T is int where probe(value);fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Definition runtimeFuse :=
  "type Fuse is int[0..1]{underflow=>die;} @writes(1);
   fn main(){let mut x:Fuse=0;x-=?int[0..1];print(?int[0..9]);}".
Example runtime_death : runSource runtimeFuse (fun i => if Nat.eqb i 0 then 1 else 7) 150 =
  Some (Some Unit,[[Int 7]]).
Proof. vm_compute. reflexivity. Qed.
Example runtime_store : runSource runtimeFuse (fun i => if Nat.eqb i 0 then 0 else 8) 150 =
  Some (Some Unit,[[Int 8]]).
Proof. vm_compute. reflexivity. Qed.
Example possible_death_blocks_read : rejects
  "type F is int[0..1]=>die;fn main(){let mut x:F=1;x=?int[0..2];print(x);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example possible_death_blocks_replacement : rejects
  "type F is int[0..1]=>die;fn main(){let mut x:F=1;x=?int[0..2];x=1;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example possible_death_charges_write : rejects
  "type F is int[0..1]=>die @writes(0);fn main(){let mut x:F=1;x=?int[0..2];}" = true.
Proof. vm_compute. reflexivity. Qed.
Example possible_death_strict_side : rejects
  "type F is int[0..1]{underflow=>die;};fn main(){let mut x:F=1;x=?int[-1..2];}" = true.
Proof. vm_compute. reflexivity. Qed.

(* Inspect the actual destination before the function returns. *)
Definition fuseState ticket :=
  let? m := checkedProgram (inputBudget runtimeFuse) runtimeFuse in
  let w := World (fun _ => 0) 0 0 (fun _ => ticket) [] in
  let a := execute m 0 w 13 in
  match pc a with
  | Run _ r _ _ => Some (phaseOf (shared a) (r 0),balances (shared a) 0)
  | _ => None end.
Example death_ledger : fuseState 1 = Some (Inaccessible,0).
Proof. vm_compute. reflexivity. Qed.
Example surviving_ledger : fuseState 0 = Some (Usable,0).
Proof. vm_compute. reflexivity. Qed.
Definition familyPrefix :=
  "type A is int[0..9]{overflow=>evolve(B);};
   type B is int[10..19]{underflow=>evolve(A);overflow=>clamp;};
   family F is A|B;".
Example delayed_route : trace (String.append familyPrefix
  "fn main(){let x:F=A(5);let y:F=x+30-29;print(base(y),typeof(y),typeof(x+30),base(x+30));}") =
  Some (Some Unit,[[Int 6;Str (asciiCodes "A");Str (asciiCodes "B");Int 35]]).
Proof. vm_compute. reflexivity. Qed.
Example family_order : trace (String.append familyPrefix
  "fn main(){let x:F=A(3);let y:F=19-x;let z:F=x*x;let q:F=12/x;print(base(y),base(z),base(q));}") =
  Some (Some Unit,[[Int 16;Int 9;Int 4]]).
Proof. vm_compute. reflexivity. Qed.
Example family_member_route : trace (String.append familyPrefix
  "fn main(){let x:F=A(5)+30;print(base(x),typeof(x));}") =
  Some (Some Unit,[[Int 19;Str (asciiCodes "B")]]).
Proof. vm_compute. reflexivity. Qed.
Example family_unequal : rejects (String.append familyPrefix
  "fn main(){let x:F=A(5);let y:F=B(12);print(x+y);}") = true.
Proof. vm_compute. reflexivity. Qed.
Example unrestricted_union : trace
  "type A is int[0..1] @uses(1);type B is int[1..2] @uses(2);type U is A|B;
   fn main(){let fresh:U=1;print(fresh,fresh);}" = Some (Some Unit,[[Int 1;Int 1]]).
Proof. vm_compute. reflexivity. Qed.
Example own_union_limit : rejects
  "type A is int[0..1] @uses(1);type U is A|A @uses(1);fn main(){let x:U=1;print(x,x);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example alias_inherits : rejects
  "type A is int[0..1] @uses(1);type U is A;fn main(){let x:U=1;print(x,x);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example record_order : trace
  "type R is struct{z:bool;a:int[0..1];};
   fn main(){print(R::size);for(x in R){print(x.a,x.z);}}" =
  Some (Some Unit,[[Int 4];[Int 0;Truth false];[Int 0;Truth true];[Int 1;Truth false];[Int 1;Truth true]]).
Proof. vm_compute. reflexivity. Qed.
Example empty_record : trace "type R is struct{};fn main(){print(R::size);}" =
  Some (Some Unit,[[Int 1]]).
Proof. vm_compute. reflexivity. Qed.
Example sign_sensitive : rejects
  "type Z is float[-0.0..0.0];type Neg is Z where 1.0/value<0.0;type Rest is Z \ Neg;fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example sign_insensitive : trace
  "type Z is float[-0.0..0.0];type Same is Z & float[0.0..1.0];fn main(){print(Same::size);}" =
  Some (Some Unit,[[Int 1]]).
Proof. vm_compute. reflexivity. Qed.
Example stepped_open : trace
  "type T is int[0..9 step 3);fn main(){print(T::size,T::max);}" =
  Some (Some Unit,[[Int 3;Int 6]]).
Proof. vm_compute. reflexivity. Qed.
Example erased_family : trace (String.append familyPrefix
  "type U is F | int[20];fn main(){print(U::size,U::max);}") =
  Some (Some Unit,[[Int 21;Int 20]]).
Proof. vm_compute. reflexivity. Qed.
