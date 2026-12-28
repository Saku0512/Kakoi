From Coq Require Import List Bool String Ascii Arith ZArith Lia QArith.QArith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings Spans FamilyCheck ModuleCheck Rules.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.
Require Import Schema SourceTypes Values Aggregates Models Expressions Declarations Modules Attack ModuleTests.
Require Import Formatting Correspondence.
Open Scope nat_scope.
Definition stdout s :=
  let? M := checkedProgram (inputBudget s) s in
  let a := Language.execute M 0 (World (fun _ => 0) 0 0 (fun i => i) []) 700 in
  match pc a with Finished _ => Some (bytesOut (shared a)) | _ => None end.
Definition linesOf lines := Some (flat_map (fun s => asciiCodes s ++ [10]) lines).
Example utf8_line : stdout
  "fn main(){print();print(0,-3,true,false,""日本語"");}" =
  linesOf ["";"0 -3 true false 日本語"].
Proof. vm_compute. reflexivity. Qed.
Example float_line : stdout
  "fn main(){print(-0.0,1.0/0.0,0.0/0.0,0.1+0.2);}" =
  linesOf ["-0.0 Infinity NaN 0.30000000000000004"].
Proof. vm_compute. reflexivity. Qed.
Example enum_record_line : stdout
  "type Status is enum{ok,failed};fn main(){print(Status.failed,{z:1,a:[2,3]});}" =
  linesOf ["failed {a: [2, 3], z: 1}"].
Proof. vm_compute. reflexivity. Qed.
Example raw_membership : stdout
  "type H is int[0..23]=>wrap;type R is struct{hour:H;};fn main(){let h:H=23;let stored:array<H>=[h+1];print([h+1] in array<H>,{hour:h+1} in R,[H(24)] in array<H>,stored in array<H>,([]) in array<H>);}" =
  linesOf ["false false true true true"].
Proof. vm_compute. reflexivity. Qed.
Example nested_candidate : stdout
  "type H is int[0..23]=>wrap;fn main(){let h:H=23;let a:array<array<H>>=([([h+1])]);print(([[h+1]]) in array<array<H>>,a);}" =
  linesOf ["false [[0]]"].
Proof. vm_compute. reflexivity. Qed.
Example stored_membership : stdout
  "type H is int[0..23]=>wrap;fn main(){let a:array<int>=[24];print(a in array<H>);}" =
  linesOf ["false"].
Proof. vm_compute. reflexivity. Qed.
Example layout_by_name : stdout
  "type R is struct{z:int;a:int;};fn main(){let v:struct{a:int;z:int;}={a:1,z:2};let w:R=v;print(w);}" =
  linesOf ["{a: 1, z: 2}"].
Proof. vm_compute. reflexivity. Qed.
Example evaluation_order : stdout
  "type R is struct{a:int;z:int;};fn main(){let x:R={z:?int[0..1],a:?int[0..1]};print(x.a,x.z);}" =
  linesOf ["1 0"].
Proof. vm_compute. reflexivity. Qed.
Example shortlex : stdout
  "type W is string[""aa""|""b""];fn main(){for(x in W){print(x);}print(W::min);}" =
  linesOf ["b";"aa";"aa"].
Proof. vm_compute. reflexivity. Qed.
Example boolean_truth : stdout
  "type Yes is bool[true]=>respawn(true);fn main(){let y:Yes=true;print(!y);}" =
  linesOf ["false"].
Proof. vm_compute. reflexivity. Qed.
Example exact_odds : stdout
  "fn main(){print(odds{let x:int=?int[1..6];x>=5});}" =
  linesOf ["1/3"].
Proof. vm_compute. reflexivity. Qed.
Example sibling_fields : stdout
  "type T is int @uses(1);type E is struct{a:T;b:T;};fn main(){let e:E={a:1,b:2};print(e.a,e.b);}" =
  linesOf ["1 2"].
Proof. vm_compute. reflexivity. Qed.
Example whole_record_move : stdout
  "type T is int @uses(1);type E is struct{a:T;b:T;};fn main(){let e:E={a:1,b:2};let f:E=e;print(f.a,f.b);}" =
  linesOf ["1 2"].
Proof. vm_compute. reflexivity. Qed.
Example nested_index : stdout
  "type T is int @uses(1);fn main(){let xs:array<array<T>>=[[1,2],[3,4]];print(xs[0][0],xs[0][1],xs[1][1]);}" =
  linesOf ["1 2 4"].
Proof. vm_compute. reflexivity. Qed.
Example discarded_owner : stdout
  "type T is int @uses(0);fn discard(x:T){}fn main(){let t:T=1;discard(t);print(2);}" =
  linesOf ["2"].
Proof. vm_compute. reflexivity. Qed.
Example projection_exhausted : rejects
  "type T is int @uses(1);type E is struct{a:T;b:T;};fn main(){let e:E={a:1,b:2};let t:int=e.a;print(t);}" =
  true.
Proof. vm_compute. reflexivity. Qed.
Example moved_record : rejects
  "type T is int @uses(1);type E is struct{a:T;b:T;};fn main(){let e:E={a:1,b:2};let f:E=e;print(e.a);}" =
  true.
Proof. vm_compute. reflexivity. Qed.
Example zero_temporary : rejects
  "type T is int @uses(0);fn main(){print([T(1)]);}" =
  true.
Proof. vm_compute. reflexivity. Qed.
