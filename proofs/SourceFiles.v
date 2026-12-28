(* A successful check starts from the bytes of one file. Both the EBNF
   recognizer and the elaborator consume views of the same lexical stream. *)
From Coq Require Import List Bool Arith String ZArith.
Require Import Kakoi Domains Effects Paths Surface Forms FamilyCheck Runtime Actions
  Calls Language Refinements Elaboration Integration Scheduling Literals Lexing
  Recognition Grammar.
Import ListNotations.
Open Scope string_scope.
Open Scope nat_scope.

Definition readFile depth source :=
  match lex source with
  | Some ps =>
    if accepts draft depth (Link "program") (flat_map labels ps)
    then tokensOf ps None ps else None
  | None => None end.
Definition build depth source :=
  match readFile depth source with
  | Some (Ty :: Id t :: rest) =>
    match lex source with
    | Some ps => if t =? indexOf "main" ps then None
                 else compileTokens (Ty :: Id t :: rest)
    | None => None end
  | _ => None end.
Definition parsed source ts :=
  exists ps cs,
    lex source = Some ps /\ tokensOf ps None ps = Some ts /\
    decoded (bytes source) cs /\ Forall scalar cs /\
    derives draft (Link "program") (flat_map labels ps) [].
Lemma read_sound depth source ts : readFile depth source = Some ts -> parsed source ts.
Proof.
  unfold readFile. destruct (lex source) as [ps|] eqn:E; try discriminate.
  destruct (accepts _ _ _ _) eqn:G; try discriminate. intro T.
  destruct (valid_encoding source ps E) as [cs [D S]]. exists ps,cs.
  repeat split; auto. apply full_input. eauto.
Qed.
Lemma build_sound depth source p :
  build depth source = Some p ->
  exists ts, parsed source ts /\ compileTokens ts = Some p.
Proof.
  unfold build. destruct (readFile _ _) as [ts|] eqn:E; try discriminate.
  exists ts. split; [eapply read_sound; eauto|].
  destruct ts as [|a rest]; [discriminate|]. destruct a; try discriminate.
  destruct rest as [|b rest]; [discriminate|]. destruct b; try discriminate.
  destruct (lex source); [|discriminate]. destruct (_ =? _); [discriminate|auto].
Qed.

Theorem file_safety depth source p :
  build depth source = Some p ->
  (exists ts, parsed source ts /\ compileTokens ts = Some p) /\
  wellFormed [instrument p] /\
  forall w delays, let a := timed [instrument p] 0 w delays in
    invariant (compile [instrument p]) (cellType p) (pc a) /\
    pc a <> Stuck /\
    (forall v, pc a = Finished v ->
      exists z, content v = Int z /\
       Intervals.within (Source.low (decl p)) (Source.high (decl p)) z) /\
    extends w (shared a).
Proof.
  intro C. pose proof (build_sound depth source p C) as D.
  split; [exact D|]. destruct D as [ts [P E]].
  assert (T : wellFormed [instrument p]).
  { eapply checked_tokens_link. unfold translate. rewrite E. reflexivity. }
  split; [exact T|]. intros w delays a.
  destruct (@timed_safety _ 0 (instrument p) w delays T eq_refl eq_refl)
    as [I [N [F X]]]. split; [exact I|]. split; [exact N|]. split; [|exact X].
  intros v B. destruct (F v B) as [[z Z] H]. exists z. split; [exact Z|].
  rewrite Z in H. unfold destination,integerRange in H. inversion H as [A].
  rewrite andb_true_iff,!Z.leb_le in A. exact A.
Qed.

Definition readFamily depth source :=
  match readFile depth source with Some ts => loadFamily ts | None => None end.
Theorem family_file_safe depth source rs :
  readFamily depth source = Some rs ->
  familyOK rs = true /\
  forall test i z v, advance rs test i z = ok v -> uniqueResult rs test v.
Proof.
  unfold readFamily. destruct (readFile _ _) as [ts|]; [|discriminate]. intro E.
  split; [exact (loaded_checked ts E)|].
  intros. eapply transition_unique; eauto.
Qed.

Definition midnightSource :=
"type Hour is int[0..23] => wrap @writes(3);
fn main() {
  let mut h: Hour = 23;
  /* cross the boundary */ h += 1;
}".
Definition testFile source :=
  match build 100 source with
  | Some p =>
    let a := execute [instrument p] 0 blankWorld 25 in
    Some (answer a,balances (shared a) 0)
  | None => None end.
Example clock_file : testFile midnightSource = Some (Some (Int 0),2).
Proof. vm_compute. reflexivity. Qed.
Example contextual_variable :
  testFile "type T is int[0..5]=>wrap; fn main(){let mut overflow:T=5; overflow+=2;}" =
  Some (Some (Int 1),0).
Proof. vm_compute. reflexivity. Qed.
Example missing_semi :
  testFile "type T is int[0..5]=>wrap; fn main(){let mut x:T=5; x+=2}" = None.
Proof. vm_compute. reflexivity. Qed.
Example wrong_name :
  testFile "type T is int[0..5]=>wrap; fn main(){let mut x:T=5; X+=2;}" = None.
Proof. vm_compute. reflexivity. Qed.
Example split_operator :
  testFile "type T is int[0..5] =/* split */>wrap; fn main(){let mut x:T=5;}" = None.
Proof. vm_compute. reflexivity. Qed.
Example unclosed_comment :
  testFile "type T is int[0..5]; fn main(){let mut x:T=5;} /*" = None.
Proof. vm_compute. reflexivity. Qed.
Example keyword_is_reserved :
  testFile "type T is int[0..5]; fn main(){let mut family:T=5;}" = None.
Proof. vm_compute. reflexivity. Qed.
Definition petSource :=
"type Egg is int[0..9]{overflow=>evolve(Chicken);};
type Chicken is int[10..99]{underflow=>evolve(Egg); overflow=>evolve(Phoenix);};
type Phoenix is int[100..999]{underflow=>evolve(Chicken); overflow=>clamp;};
family Pet is Egg|Chicken|Phoenix;".
Example pet_file :
  match readFamily 100 petSource,lex petSource with
  | Some rs,Some ps =>
    match advance rs (fun _ => true) (indexOf "Phoenix" ps) 5 with
    | ok (Tagged t z) => Nat.eqb t (indexOf "Egg" ps) && Z.eqb z 5
    | _ => false end
  | _,_ => false end = true.
Proof. vm_compute. reflexivity. Qed.

Definition functionFile depth source b :=
  match readFile depth source with
  | Some ts => checkedFunction ts b
  | None => None end.
Theorem function_file_safe depth source b f :
  functionFile depth source b = Some f ->
  (exists ts, parsed source ts /\ checkedFunction ts b = Some f) /\
  forall fuel bank clock entropy,
    let r := Frontend.runChecked [f] (Forms.call f b) fuel bank clock entropy in
    r <> Some stuck /\
    (forall v s, r = Some (ok (v,s)) -> ints (raw v) /\ clock <= now s /\
                                          forall i, budget s i <= bank i).
Proof.
  unfold functionFile. destruct (readFile depth source) as [ts|] eqn:F; [|discriminate].
  intro C. split.
  - exists ts. split; [eapply read_sound; eauto|assumption].
  - intros. eapply function_tokens_safe; eauto.
Qed.
Example conditional_file :
  match functionFile 100
    "fn flag(b: bool) -> int { if (b) { return 1; } else { return 2; } }" false with
  | Some f =>
    match Frontend.runChecked [f] (Forms.call f false) 1 (fun _ => 0) 0 (fun _ => 0) with
    | Some (ok (v,_)) => Some (raw v)
    | _ => None end
  | None => None end = Some (Int 2).
Proof. vm_compute. reflexivity. Qed.
Example mismatched_returns :
  functionFile 100
    "fn flag(b: bool) -> int { if (b) { return 1; } else { return false; } }" true = None.
Proof. vm_compute. reflexivity. Qed.
