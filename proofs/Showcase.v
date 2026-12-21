(* The attack example in the specification as a resolved syntax tree.
   Local 0 is hp. Local 1 is damage. main has function ID 0. *)
From Coq Require Import List Arith Bool ZArith Lia.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Refinements Integration.
Import ListNotations.
Open Scope nat_scope.

Definition hp := boundedInt 0 100.
Definition damage := boundedInt 5 20.
Definition crit := integerRange 18 20.
Definition miss := integerRange 5 5.
Definition normal := Sets.diff (integerRange 5 20) (Sets.union crit miss).
Definition table := Decls (fun i => if i =? 0 then hp else damage)
                          (fun i => i =? 0).
Definition attackTable := Decls (declared table) (fun _ => false).
Definition die := map (fun n => Int (Z.of_nat n)) (seq 5 16).
Definition heal v := match v with
  | Int n => Some (Int (Intervals.clamp 0 100 n)) | _ => None end.
Definition hit (factor : Z) :=
  Result (Apply (Finalize (integerRange 0 100) (Some heal))
    (Combine (NumOp Sub) (ReadVar 0)
      (Combine (NumOp Mul) (ReadVar 1) (number factor)))).
Definition attack := Function 1 [hp] hp attackTable
  (Sequence (Put 1 (Draw die))
    (MemberGuard 1 crit (hit 2) (MemberGuard 1 normal (hit 1) (Result (ReadVar 0))))).
Definition turns := map (fun n => Int (Z.of_nat n)) (seq 1 5).
Definition turn v := Sequence
  (Put 0 (CallNamed 1 (More (ReadVar 0) NoArgs)))
  (Print (More (Literal v) (More (ReadVar 0) NoArgs))).
Definition main := Function 0 [] void table
  (Sequence (Put 0 (number 100))
    (Sequence (foreach turns turn) (Result (Literal Unit)))).
Definition game := [main;attack].

Lemma dice_valid : Forall damage die.
Proof.
  unfold die. apply Forall_forall. intros x X.
  apply in_map_iff in X as [n [<- N]]. apply in_seq in N. apply in_range. lia.
Qed.
Lemma turns_valid : Forall ints turns.
Proof.
  apply Forall_forall. intros x X. apply in_map_iff in X as [n [<- _]]. eexists; reflexivity.
Qed.
Lemma read_bounded M K i a b : holdsAt K i (boundedInt a b) ->
  typed M K (ReadVar i) ints K.
Proof.
  intro T. eapply Relax; [apply Lookup; exact T|intros v [V _]; exact V|auto].
Qed.
Lemma hit_checked K factor : holdsAt K 0 hp -> holdsAt K 1 damage ->
  flow game attackTable hp K (hit factor) None.
Proof.
  intros H D. eapply Exit. eapply Prefix with (A:=ints).
  - eapply Infix with (A:=ints) (B:=ints).
    + eapply read_bounded; exact H.
    + eapply Infix with (A:=ints) (B:=ints).
      * eapply read_bounded; exact D.
      * apply literal_int.
      * apply IntArith.
    + apply IntArith.
  - apply Correction. intros x y [n ->] _ E. inversion E. eexists; reflexivity.
Qed.
Lemma keep_guard K i A x t b :
  holdsAt K i A -> holdsAt (guarded K x t b) i A.
Proof. intros H m [W _]. auto. Qed.
Lemma attack_checked :
  flow game attackTable hp (entry [hp]) (implementation attack) None.
Proof.
  assert (H : holdsAt (entry [hp]) 0 hp) by (apply argument_bound;reflexivity).
  eapply Chain with (J:=put (entry [hp]) 1 damage).
  - eapply Assign.
    + apply Sampled; [discriminate|apply dice_valid].
    + intros m [vs [V ->]]. inversion V; subst. inversion H4; subst.
      split; [discriminate|left; reflexivity].
    + cbn; tauto.
  - assert (U : holdsAt (put (entry [hp]) 1 damage) 0 hp)
      by (apply retained_binding; auto).
    assert (V : holdsAt (put (entry [hp]) 1 damage) 1 damage) by apply just_bound.
    eapply Refine; [exact V| |].
    + apply hit_checked; apply keep_guard; assumption.
    + eapply Refine; [apply keep_guard; exact V| |].
      * apply hit_checked; do 2 apply keep_guard; assumption.
      * eapply Exit. apply Lookup. do 2 apply keep_guard. exact U.
Qed.

Definition running : context := fun m => exists p, m 0 = Occupied p /\ fits hp p.
Lemma current_hp : holdsAt running 0 hp.
Proof. intros m R. exact R. Qed.
Lemma turn_checked v : ints v -> flow game table void running (turn v) (Some running).
Proof.
  intro V. eapply Chain with (J:=put running 0 hp).
  - eapply Assign with (J:=running).
    + eapply Named with (i:=1) (f:=attack); [reflexivity|reflexivity|].
      econstructor; [apply Lookup; exact current_hp|constructor].
    + intros m [p [P _]]. split; [congruence|right; reflexivity].
    + cbn; tauto.
  - eapply Join with (J:=put running 0 hp).
    + eapply Output with (ts:=[ints;hp]). econstructor; [apply Value; exact V|].
      econstructor; [apply Lookup,just_bound|constructor].
    + exact (@just_bound running 0 hp).
Qed.
Lemma main_checked :
  flow game table void (entry []) (implementation main) None.
Proof.
  eapply Chain with (J:=running).
  - eapply Join with (J:=put (entry []) 0 hp); [|exact (@just_bound (entry []) 0 hp)].
    eapply Assign; [apply Value; apply in_range; lia| |cbn;tauto].
    intros m [vs [V ->]]. inversion V; subst. split; [discriminate|left;reflexivity].
  - eapply Chain with (J:=running).
    + eapply finite_loop; [apply turns_valid|apply turn_checked].
    + eapply Exit. apply Value. reflexivity.
Qed.
Theorem game_checked : wellFormed game.
Proof.
  split.
  - cbn [game main attack names name map]. repeat constructor; cbn; intuition discriminate.
  - intros f [<-|[<-|[]]]; split.
    + intros [|i] A E. all: discriminate.
    + exact main_checked.
    + intros [|[|i]] A E; inversion E; subst; auto.
    + exact attack_checked.
Qed.
Theorem all_rolls_safe w n :
  let a := execute game 0 w n in pc a <> Stuck /\
  (forall v, pc a = Finished v -> content v = Unit) /\ extends w (shared a).
Proof. exact (@source_safety game 0 w n main game_checked eq_refl eq_refl). Qed.
Example five_critical_hits :
  let w := World (fun _ => 0) 0 0 (fun _ => 15) [] in
  let a := execute game 0 w 180 in
  (answer a, transcript (shared a)) =
    (Some Unit, [[Int 1;Int 60];[Int 2;Int 20];[Int 3;Int 0];[Int 4;Int 0];[Int 5;Int 0]]).
Proof. vm_compute. reflexivity. Qed.
