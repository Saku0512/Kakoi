(* Deadlines may expire while other arguments, calls or operands run.
   A schedule supplies any finite delay immediately before each step. *)
From Coq Require Import List Arith Lia ZArith.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration.
Import ListNotations.
Set Implicit Arguments.

Definition advanceTime n a :=
  match pc a with
  | Run _ _ _ _ => Machine (pc a) (elapse (shared a) n)
  | _ => a end.
Fixpoint scheduled P delays a :=
  match delays with
  | [] => a
  | n::more => scheduled P more (step P (advanceTime n a)) end.

Lemma clock_preserves P T n a : invariant P T (pc a) ->
  good P T (shared a) (advanceTime n a).
Proof.
  destruct a as [c w]. destruct c; intros V; split; cbn; try exact V; try apply time_extends; apply extends_refl.
Qed.
Theorem scheduled_preservation P T delays a :
  linked P -> invariant P T (pc a) ->
  good P T (shared a) (scheduled P delays a).
Proof.
  intros L. revert a. induction delays as [|n rest IH]; intros a V.
  - split; [exact V|apply extends_refl].
  - destruct (clock_preserves n a V) as [B X].
    destruct (preservation _ L B) as [C Y].
    destruct (IH _ C) as [D Z]. split; [exact D|].
    eapply extends_trans; [exact X|]. eapply extends_trans; eauto.
Qed.
Definition timed M main w delays :=
  scheduled (compile M) delays (initial (compile M) (address M main) w).
Theorem timed_safety M main f w delays :
  wellFormed M -> nth_error M (address M main) = Some f -> inputs f = [] ->
  let a := timed M main w delays in
  invariant (compile M) (output f) (pc a) /\
  pc a <> Stuck /\
  (forall v, pc a = Finished v -> output f (content v)) /\
  extends w (shared a).
Proof.
  intros T E N a. pose proof (module_links T) as L.
  assert (F : nth_error (compile M) (address M main) = Some (compileDef M f)).
  { unfold compile. rewrite nth_error_map,E. reflexivity. }
  assert (Q : parameters (compileDef M f) = []) by (cbn;now rewrite N).
  pose proof (@every_prefix _ _ _ w 0 L F Q) as [I _].
  change (invariant (compile M) (output f)
    (pc (initial (compile M) (address M main) w))) in I.
  destruct (scheduled_preservation delays _ L I) as [V X].
  change (invariant (compile M) (output f) (pc a)) in V.
  split; [exact V|]. split; [intro S; rewrite S in V; inversion V|].
  split.
  - intros v B. rewrite B in V. inversion V; assumption.
  - unfold initial in X. rewrite F in X. unfold a,timed,initial. rewrite F. exact X.
Qed.
Lemma stops_immediately P ds w e :
  scheduled P ds (Machine (Failed e) w) = Machine (Failed e) w.
Proof. induction ds; cbn; auto. Qed.
Lemma schedule_append P ds more a :
  scheduled P (ds ++ more) a = scheduled P more (scheduled P ds a).
Proof. revert a. induction ds; intros; cbn; auto. Qed.
Theorem first_failure P ds more a e :
  pc (scheduled P ds a) = Failed e ->
  scheduled P (ds ++ more) a = Machine (Failed e) (shared (scheduled P ds a)).
Proof.
  rewrite schedule_append. destruct (scheduled P ds a) as [c w]. cbn.
  intro E. subst. apply stops_immediately.
Qed.

(* The first print argument is paid for before the second one is
   evaluated. Reaching the deadline suppresses the whole line. *)
Definition delayed := Function 0 [] ints integers
  (Sequence (Print (More (Decorated [Req [] 8 Duration 3;ticket] (number 7))
                          (More (number 8) NoArgs))) (Result (number 0))).
Example before_limit :
  transcript (shared (timed [delayed] 0 blankWorld [0;0;0;2;0;0;0;0])) =
    [[Int 7;Int 8]].
Proof. reflexivity. Qed.
Example expiry_at_output :
  let a := timed [delayed] 0 blankWorld [0;0;0;3;0;0;5;8] in
  (pc a,instant (shared a),balances (shared a) 0,transcript (shared a)) =
    (Failed DeadlineReached,3,0,[]).
Proof. reflexivity. Qed.
