From Coq Require Import List String.
Require Import Recognition Grammar.
Import ListNotations.
Open Scope string_scope.

Definition labels (xs : list string) := map (fun label => [label]) xs.
Definition whole ts := accepts draft 100 (Link "program") (labels ts).
Definition clockHeader :=
  ["type";"ID";"is";"int";"[";"INT";"..";"INT";"]";"=>";"wrap";"@";"writes";"(";"INT";")";";"].
Definition clockMain :=
  ["fn";"ID";"(";")";"{";"let";"mut";"ID";":";"ID";"=";"INT";";";"ID";"+=";"INT";";";"}"].
Example clock_derivation :
  derives draft (Link "program") (labels (clockHeader ++ clockMain)) [].
Proof. apply full_input. exists 100%nat. vm_compute. reflexivity. Qed.
Example missing_terminator :
  whole ["fn";"ID";"(";")";"{";"return";"}"] = false.
Proof. vm_compute. reflexivity. Qed.
Example family_declaration :
  whole ["family";"ID";"is";"ID";"|";"ID";";"] = true.
Proof. vm_compute. reflexivity. Qed.
Example no_family_correction :
  whole ["family";"ID";"is";"ID";"|";"ID";"=>";"clamp";";"] = false.
Proof. vm_compute. reflexivity. Qed.
Example grouped_selector :
  accepts draft 100 (Link "expr") (labels ["(";"?";"ID";")";"[";"INT";"]"]) = true.
Proof. vm_compute. reflexivity. Qed.
Example double_constraint :
  accepts draft 100 (Link "expr") (labels ["?";"ID";"[";"INT";"]";"[";"INT";"]"]) = false.
Proof. vm_compute. reflexivity. Qed.
Example expression_result :
  accepts draft 100 (Link "expr") (labels ["odds";"{";"true";"}"]) = true.
Proof. vm_compute. reflexivity. Qed.
Example misplaced_inner_semicolon :
  accepts draft 100 (Link "expr") (labels ["odds";"{";"true";";";"}"]) = false.
Proof. vm_compute. reflexivity. Qed.
