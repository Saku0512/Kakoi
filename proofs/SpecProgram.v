(* Copied from "Source and execution", including the comment and final LF.
   The audit checks byte equality with the fenced block in the specification. *)
From Coq Require Import List Bool String ZArith.
Require Import Kakoi Domains Effects Runtime Actions Calls Language Integration
  Scheduling Scanning Escapes Bindings.
Import ListNotations.
Open Scope string_scope.
Open Scope nat_scope.
Open Scope list_scope.

Definition firstProgram :=
"type Hour is int[0..23] => wrap;
type Name is string[len: 1..16];

fn main() {
    let name: Name = ""Saku"";
    let mut hour: Hour = 23;
    hour += 1;
    print(name, hour);  // Saku 0
}
".

Example first_accepted : typeCheck 120 firstProgram = true.
Proof. vm_compute. reflexivity. Qed.

(* This theorem has no premises about parsing, typing or the initial state. *)
Theorem first_safe : fileSafe 120 firstProgram.
Proof. apply typecheck_sound, first_accepted. Qed.

(* The transcript stores values, before formatting or writing to a device. *)
Example first_output : runFile firstProgram =
  Some (Some Unit, [[Str [83;97;107;117]; Int 0]]).
Proof. vm_compute. reflexivity. Qed.

(* Split the delay list before reducing the parsed program. This keeps
   the schedule argument symbolic and independent of the source. *)
Lemma eighteen (P : list nat -> Prop) :
  (forall t0 t1 t2 t3 t4 t5 t6 t7 t8 t9 t10 t11 t12 t13 t14 t15 t16 t17, P
    [t0;t1;t2;t3;t4;t5;t6;t7;t8;t9;t10;t11;t12;t13;t14;t15;t16;t17]) ->
  forall ds, List.length ds = 18 -> P ds.
Proof.
  intros H ds L. do 18 (destruct ds as [|? ds]; [discriminate L|]).
  destruct ds; [apply H|discriminate L].
Qed.

Theorem first_terminates w ds : List.length ds = 18 ->
  match loadSource 120 firstProgram with
  | Some f => let a := timed [f] 0 w ds in
    answer a = Some Unit /\
    transcript (shared a) = transcript w ++ [[Str [83;97;107;117]; Int 0]]
  | None => False end.
Proof.
  revert ds. apply eighteen. intros. vm_compute. split;reflexivity.
Qed.

Example repeated_updates : runFile
  "type H is int[0..23]=>wrap; fn main(){let mut h:H=23; h+=1; print(h); h-=49; print(h);}"
  = Some (Some Unit,[[Int 0];[Int 23]]).
Proof. vm_compute. reflexivity. Qed.
Example signed_bounds : runFile
  "type C is int[-2..2]=>wrap; fn main(){let mut i:C=3; i+= -1; print(i); i=9; print(i);}"
  = Some (Some Unit,[[Int 2];[Int (-1)]]).
Proof. vm_compute. reflexivity. Qed.
Example different_policies : runFile
  "type C is int[1..5]=>clamp;type B is int[1..5]=>bounce;
   fn main(){let mut c:C=4;let mut b:B=4;c+=3;b+=3;print(c,b);}"
  = Some (Some Unit,[[Int 5;Int 3]]).
Proof. vm_compute. reflexivity. Qed.
Example exact_facts : runFile
  "type H is int[0..23];fn main(){let mut h:H=0;h=21;h+=2;h-=1;print(h);}"
  = Some (Some Unit,[[Int 22]]).
Proof. vm_compute. reflexivity. Qed.
Example unicode_length : typeCheck 120
  "type One is string[len:1];fn main(){let name:One=""ハ"";}" = true.
Proof. vm_compute. reflexivity. Qed.

(* Require successful grammar recognition so a scanner failure cannot
   make a negative type test pass. *)
Definition rejectedAfterParsing source :=
  syntaxOK source && negb (typeCheck 120 source).
Example two_scalars : rejectedAfterParsing
  "type One is string[len:1];fn main(){let name:One=""e\u{301}"";}" = true.
Proof. vm_compute. reflexivity. Qed.
Example too_short : rejectedAfterParsing
  "type N is string[len:1..16];fn main(){let name:N="""";}" = true.
Proof. vm_compute. reflexivity. Qed.
Example too_long : rejectedAfterParsing
  "type N is string[len:1..16];fn main(){let name:N=""12345678901234567"";}" = true.
Proof. vm_compute. reflexivity. Qed.
Example strict_overflow : rejectedAfterParsing
  "type H is int[0..23];fn main(){let mut h:H=22;h+=1;h+=1;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example strict_underflow : rejectedAfterParsing
  "type H is int[0..23]=>strict;fn main(){let mut h:H=0;h-=1;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example immutable_offset : rejectedAfterParsing
  "type H is int[0..23]=>wrap;fn main(){let h:H=23;h+=1;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example invalid_base : rejectedAfterParsing
  "type H is int[0..23]=>wrap;fn main(){let mut h:H=""23"";}" = true.
Proof. vm_compute. reflexivity. Qed.
Example non_numeric : rejectedAfterParsing
  "fn main(){let mut name:string=""abc"";name+=1;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example invalid_interval : rejectedAfterParsing
  "type H is int[23..0]=>wrap;fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example offset_before_init : rejectedAfterParsing
  "fn main(){x+=1;let mut x:int=0;}" = true.
Proof. vm_compute. reflexivity. Qed.
