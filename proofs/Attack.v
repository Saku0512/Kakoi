(* Exact UTF-8 input from the Statements section. No manually built AST. *)
From Coq Require Import List Bool String Arith ZArith Lia.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings ModuleCheck SourceTypes Expressions Modules.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.

Definition attackSource :=
"type HP is int[0..100] => clamp;
type Damage is int[5..20];
type Critical is Damage[18..20];
type Miss is Damage[5];
type Normal is Damage \ (Critical | Miss);

fn attack(hp: HP) -> HP {
    let damage: Damage = ?Damage;
    if (damage in Critical) {
        return hp - base(damage) * 2;
    } else if (damage in Normal) {
        return hp - base(damage);
    } else {
        return hp;
    }
}

fn main() {
    let mut hp: HP = 100;
    for (turn in int[1..5]) {
        hp = attack(hp);
        print(turn, hp);
    }
}
".
Example attack_accepted : acceptsModule 120 attackSource = true.
Proof. vm_compute. reflexivity. Qed.
Theorem attack_safe : safeSource 120 attackSource.
Proof. apply checker_sound,attack_accepted. Qed.
Theorem attack_file_safe : Modules.fileSafe 120 attackSource.
Proof. apply Modules.typecheck_sound. vm_compute. reflexivity. Qed.
Definition runSource source entropy steps :=
  match checkedProgram (inputBudget source) source with
  | None => None
  | Some defs =>
    let w := World (fun _ => 0) 0 0 entropy [] in
    let a := execute defs 0 w steps in
    Some (answer a,transcript (shared a)) end.
Example critical_trace :
  runSource attackSource (fun _ => 15) 300 =
    Some (Some Unit,[[Int 1;Int 60];[Int 2;Int 20];[Int 3;Int 0];[Int 4;Int 0];[Int 5;Int 0]]).
Proof. vm_compute. reflexivity. Qed.

Example mixed_trace :
  (* Rolls 5, 6, 17, 18 and 20 exercise both membership tests. *)
  runSource attackSource (fun i => nth i [0;1;12;13;15] 0) 300 =
    Some (Some Unit,[[Int 1;Int 100];[Int 2;Int 94];[Int 3;Int 77];
                     [Int 4;Int 41];[Int 5;Int 1]]).
Proof. vm_compute. reflexivity. Qed.
Example all_miss :
  runSource attackSource (fun _ => 0) 300 =
    Some (Some Unit,[[Int 1;Int 100];[Int 2;Int 100];[Int 3;Int 100];
                     [Int 4;Int 100];[Int 5;Int 100]]).
Proof. vm_compute. reflexivity. Qed.
